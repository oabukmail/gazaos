//! Multi-threaded Rust Gaza AI Daemon — continuous multilingual conversation, 10s configurable silence timeout, /proc observer & popups.

use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, SystemTime};

use crate::brain::GazaAIBrain;
use crate::config::GazaAIConfig;
use crate::memory::{now_unix_sec, MemoryStore};
use crate::os_controller::{ActionResult, OSController, PendingAction};
use crate::proactive::ProactiveEngine;
use crate::voice::{normalize_speech, HotwordDetector, InteractionMode, SpeechEngine};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConversationState {
    Idle,
    Active,
}

fn tracked_app_name(comm: &str) -> Option<&'static str> {
    match comm {
        "firefox" | "firefox-bin" | "firefox-esr" => Some("firefox"),
        "code" => Some("vs code"),
        "ptyxis" => Some("terminal"),
        "nautilus" => Some("files"),
        "vlc" => Some("vlc"),
        "gimp" => Some("gimp"),
        "soffice.bin" => Some("libreoffice"),
        "gnome-text-edit" => Some("text editor"),
        "gnome-software" => Some("software"),
        _ => None,
    }
}

fn is_end_conversation_phrase(transcript: &str) -> bool {
    let norm = normalize_speech(transcript);
    matches!(
        norm.as_str(),
        "goodbye"
            | "bye"
            | "bye gaza"
            | "go to sleep"
            | "stop listening"
            | "thats all"
            | "that is all"
            | "end conversation"
            | "مع السلامه"
            | "توقف عن الاستماع"
            | "كفي"
            | "au revoir"
            | "adios"
            | "tschuss"
    )
}

pub struct GazaAIDaemon {
    pub config_dir: Option<PathBuf>,
    pub config: GazaAIConfig,
    pub memory: MemoryStore,
    pub detector: HotwordDetector,
    pub speech: SpeechEngine,
    pub brain: GazaAIBrain,
    pub controller: OSController,
    pub pending_action: Option<PendingAction>,
    pub conversation_state: ConversationState,
    pub last_activity_ts: Option<f64>,
    pub conversation_history: Vec<(String, String)>,
    last_cfg_mtime: Option<SystemTime>,
}

impl GazaAIDaemon {
    pub fn new(config_dir: Option<PathBuf>, db_path: Option<PathBuf>, dry_run: bool) -> Self {
        let cfg = GazaAIConfig::load(config_dir.as_deref());
        let mem = MemoryStore::new(db_path);
        let det = HotwordDetector::new(cfg.clone());
        let speech = SpeechEngine::new(cfg.clone());
        let brain = GazaAIBrain::new(cfg.clone(), Some(mem.clone()));
        let ctrl = OSController::new(cfg.clone(), Some(mem.clone()), config_dir.clone(), dry_run);
        Self {
            config_dir,
            config: cfg,
            memory: mem,
            detector: det,
            speech,
            brain,
            controller: ctrl,
            pending_action: None,
            conversation_state: ConversationState::Idle,
            last_activity_ts: None,
            conversation_history: Vec::new(),
            last_cfg_mtime: None,
        }
    }

    pub fn reload_config_if_changed(&mut self) {
        let path = GazaAIConfig::config_path(self.config_dir.as_deref());
        let Ok(meta) = fs::metadata(&path) else { return };
        let Ok(mtime) = meta.modified() else { return };
        if self.last_cfg_mtime == Some(mtime) {
            return;
        }
        self.last_cfg_mtime = Some(mtime);
        let cfg = GazaAIConfig::load(self.config_dir.as_deref());
        self.config = cfg.clone();
        self.detector.reload(cfg.clone());
        self.speech.config = cfg.clone();
        self.brain.config = cfg.clone();
        self.controller.config = cfg;
    }

    /// Check whether continuous conversation has timed out due to silence >= conversation_silence_timeout_seconds.
    pub fn expire_if_silent(&mut self, now_sec: f64) -> bool {
        if self.conversation_state != ConversationState::Active {
            return false;
        }
        let timeout = self.config.conversation_silence_timeout_seconds as f64;
        if let Some(last) = self.last_activity_ts {
            if (now_sec - last) >= timeout {
                self.end_conversation();
                return true;
            }
        }
        false
    }

    pub fn end_conversation(&mut self) {
        self.conversation_state = ConversationState::Idle;
        self.last_activity_ts = None;
        self.conversation_history.clear();
        self.pending_action = None;
    }

    fn record_turn(&mut self, user_text: &str, assistant_reply: &str) {
        let max_turns = self.config.conversation_history_turns.max(1);
        self.conversation_history
            .push((user_text.to_string(), assistant_reply.to_string()));
        if self.conversation_history.len() > max_turns {
            let excess = self.conversation_history.len() - max_turns;
            self.conversation_history.drain(0..excess);
        }
        self.memory
            .record_conversation_turn(user_text, assistant_reply);
    }

    pub fn handle_utterance(&mut self, command_text: &str, confirmed: bool) -> ActionResult {
        self.reload_config_if_changed();
        let low = normalize_speech(command_text);

        if let Some(pending) = self.pending_action.take() {
            if matches!(
                low.as_str(),
                "yes" | "confirm" | "do it" | "proceed" | "ok" | "okay" | "نعم" | "تاكيد" | "موافق"
            ) {
                let res = self.controller.execute(&pending.action, &pending.params, true);
                self.record_turn(command_text, &res.message);
                return res;
            }
            if matches!(low.as_str(), "no" | "cancel" | "stop" | "abort" | "لا" | "الغاء") {
                let res = ActionResult {
                    ok: true,
                    message: "Cancelled.".into(),
                    action: "cancel".into(),
                    needs_confirmation: false,
                    pending_action: None,
                };
                self.record_turn(command_text, &res.message);
                return res;
            }
        }

        // Route complex/visual/multi-step tasks (e.g. "search for chrome and install it", "open blender and create a model")
        // into the autonomous live-vision human computer-use agent when an LLM is configured.
        if !self.controller.dry_run
            && self.config.computer_use_enabled
            && crate::agent::is_fast_direct_intent(command_text).is_none()
            && self.brain.has_configured_llm()
        {
            let mut exec = crate::agent::AgentExecutor::new(
                self.config.clone(),
                self.memory.clone(),
                false,
            );
            let run = exec.run_autonomous_loop(command_text, &mut |step_msg| {
                println!("[Gaza AI Agent] {step_msg}");
            });
            self.conversation_history
                .push((command_text.to_string(), run.message.clone()));
            return ActionResult {
                ok: run.ok,
                message: run.message,
                action: run.action,
                needs_confirmation: false,
                pending_action: None,
            };
        }

        let intent = self
            .brain
            .parse_with_history(command_text, &self.conversation_history);
        let res = self.controller.execute(&intent.action, &intent.params, confirmed);
        if res.needs_confirmation {
            self.pending_action = res.pending_action.clone();
        }
        // Keep daemon's own config immediately in sync after voice config updates (hotword/timeout/language/provider)
        if matches!(
            intent.action.as_str(),
            "change_hotword" | "set_silence_timeout" | "set_language" | "set_provider"
        ) {
            self.config = self.controller.config.clone();
            self.detector.reload(self.config.clone());
            self.speech.config = self.config.clone();
            self.brain.config = self.config.clone();
        }
        self.record_turn(command_text, &res.message);
        res
    }

    /// Core continuous-conversation state machine step.
    /// - When Idle: requires the wake hotword (default "hey gaza" / Arabic aliases / user custom phrase).
    /// - Once awakened: stays Active without requiring the hotword until silent for
    ///   `conversation_silence_timeout_seconds` (default 10s, user-configurable) or user says goodbye.
    pub fn process_audio_chunk(&mut self, transcript: &str, now_sec: f64) -> Option<ActionResult> {
        self.reload_config_if_changed();
        self.expire_if_silent(now_sec);

        let trimmed = transcript.trim();
        if trimmed.is_empty() {
            return None;
        }

        let hw_match = self.detector.detect(trimmed);

        match self.conversation_state {
            ConversationState::Idle => {
                if !hw_match.matched {
                    return None;
                }
                if self.config.continuous_conversation {
                    self.conversation_state = ConversationState::Active;
                    self.last_activity_ts = Some(now_sec);
                    self.conversation_history.clear();
                }

                if hw_match.remainder_command.is_empty() {
                    let wake_res = ActionResult {
                        ok: true,
                        message: "Yes, I'm listening.".into(),
                        action: "wake".into(),
                        needs_confirmation: false,
                        pending_action: None,
                    };
                    return Some(wake_res);
                }

                let res = self.handle_utterance(&hw_match.remainder_command, false);
                if self.config.continuous_conversation {
                    self.last_activity_ts = Some(now_sec);
                }
                Some(res)
            }
            ConversationState::Active => {
                let effective_cmd = if hw_match.matched {
                    if hw_match.remainder_command.is_empty() {
                        self.last_activity_ts = Some(now_sec);
                        return Some(ActionResult {
                            ok: true,
                            message: "I'm still listening.".into(),
                            action: "wake".into(),
                            needs_confirmation: false,
                            pending_action: None,
                        });
                    }
                    hw_match.remainder_command
                } else {
                    trimmed.to_string()
                };

                if self.pending_action.is_none() && is_end_conversation_phrase(&effective_cmd) {
                    self.end_conversation();
                    return Some(ActionResult {
                        ok: true,
                        message: format!(
                            "Ending conversation. Say '{}' whenever you need me.",
                            self.config.hotword
                        ),
                        action: "end_conversation".into(),
                        needs_confirmation: false,
                        pending_action: None,
                    });
                }

                self.last_activity_ts = Some(now_sec);
                let res = self.handle_utterance(&effective_cmd, false);
                if !self.config.continuous_conversation {
                    self.end_conversation();
                }
                Some(res)
            }
        }
    }

    /// Execute an utterance with strict modality matching:
    /// - `InteractionMode::Speech`: speaks the reply aloud (Speech-to-Speech).
    /// - `InteractionMode::Text`: silent text reply ONLY (Text-to-Text).
    pub fn handle_utterance_for_mode(
        &mut self,
        command_text: &str,
        confirmed: bool,
        mode: InteractionMode,
    ) -> ActionResult {
        let res = self.handle_utterance(command_text, confirmed);
        self.speech.speak_for_mode(&res.message, mode);
        res
    }

    pub fn process_transcript(&mut self, transcript: &str) -> Option<ActionResult> {
        let res = self.process_audio_chunk(transcript, now_unix_sec());
        if let Some(ref r) = res {
            self.speech.speak_for_mode(&r.message, InteractionMode::Speech);
            if self.conversation_state == ConversationState::Active {
                self.last_activity_ts = Some(now_unix_sec());
            }
        }
        res
    }

    pub fn run_forever(&mut self) {
        let stop = Arc::new(AtomicBool::new(false));
        let stop_obs = Arc::clone(&stop);
        let obs_cfg_dir = self.config_dir.clone();
        let obs_db = self.memory.db_path.clone();

        // Dedicated OS behavior observer & proactive popup thread
        thread::spawn(move || {
            let mut seen_apps: HashSet<String> = HashSet::new();
            let mut last_synth = 0.0_f64;
            while !stop_obs.load(Ordering::Relaxed) {
                let cfg = GazaAIConfig::load(obs_cfg_dir.as_deref());
                let mem = MemoryStore::new(Some(obs_db.clone()));
                let running: HashSet<String> = detect_running_apps().into_iter().collect();
                let mut recent_app: Option<String> = None;

                if cfg.learning_enabled {
                    for app in running.difference(&seen_apps) {
                        mem.record_event("action:open_app", app, r#"{"source":"observer"}"#);
                        recent_app = Some(app.clone());
                    }
                    let now = now_unix_sec();
                    if (now - last_synth) > 600.0 {
                        mem.synthesize_knowledge(cfg.min_habit_occurrences);
                        last_synth = now;
                    }
                }
                if cfg.recall_enabled && !cfg.privacy_shield_active {
                    let _ = crate::features::capture_recall_snapshot(&cfg, &mem);
                }
                seen_apps = running.clone();

                if cfg.suggestions_enabled {
                    let engine = ProactiveEngine::new(cfg.clone(), mem);
                    let active_vec: Vec<String> = running.into_iter().collect();
                    let suggestions = engine.generate_suggestions(
                        None,
                        None,
                        None,
                        &active_vec,
                        recent_app.as_deref(),
                        read_battery_pct(),
                        read_current_theme().as_deref(),
                    );
                    if let Some(top) = suggestions.first() {
                        engine.present_popup(top);
                    }
                }

                thread::sleep(Duration::from_secs(cfg.suggestion_check_interval_sec.max(15)));
            }
        });

        while !stop.load(Ordering::Relaxed) {
            self.reload_config_if_changed();
            if !self.config.voice_enabled {
                thread::sleep(Duration::from_secs(2));
                continue;
            }
            let transcript = if self.conversation_state == ConversationState::Active {
                // In active Speech-to-Speech conversation, capture full sentences using VAD silence-end detection
                self.speech.listen_utterance_vad(2, 12, || false)
            } else {
                self.speech.listen_once(Some(self.config.listen_chunk_seconds))
            };
            let now = now_unix_sec();
            if let Some(res) = self.process_audio_chunk(&transcript, now) {
                // Strict Speech-to-Speech: spoken input always responds in speech (blocking so mic hears no echo!)
                self.speech.speak_for_mode(&res.message, InteractionMode::Speech);
                // Start counting the silence timeout AFTER Gaza AI finishes speaking
                if self.conversation_state == ConversationState::Active {
                    self.last_activity_ts = Some(now_unix_sec());
                }
            } else {
                thread::sleep(Duration::from_millis(200));
            }
        }
    }
}

pub fn detect_running_apps() -> Vec<String> {
    let mut found = HashSet::new();
    let Ok(rd) = fs::read_dir("/proc") else {
        return Vec::new();
    };
    for entry in rd.flatten() {
        let name = entry.file_name();
        let s = name.to_string_lossy();
        if !s.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        if let Ok(comm) = fs::read_to_string(entry.path().join("comm")) {
            if let Some(app) = tracked_app_name(comm.trim()) {
                found.insert(app.to_string());
            }
        }
    }
    let mut list: Vec<String> = found.into_iter().collect();
    list.sort();
    list
}

fn read_battery_pct() -> Option<u32> {
    let rd = fs::read_dir("/sys/class/power_supply").ok()?;
    for entry in rd.flatten() {
        if entry.file_name().to_string_lossy().starts_with("BAT") {
            if let Ok(cap) = fs::read_to_string(entry.path().join("capacity")) {
                if let Ok(v) = cap.trim().parse::<u32>() {
                    return Some(v);
                }
            }
        }
    }
    None
}

fn read_current_theme() -> Option<String> {
    let out = Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "color-scheme"])
        .output()
        .ok()?;
    let txt = String::from_utf8_lossy(&out.stdout).to_lowercase();
    if txt.contains("dark") {
        Some("dark".into())
    } else {
        Some("light".into())
    }
}

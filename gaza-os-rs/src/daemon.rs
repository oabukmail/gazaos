//! Multi-threaded Rust Gaza AI Daemon — continuous hotword listener, /proc behavior observer & popups.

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
use crate::voice::{HotwordDetector, SpeechEngine};

fn tracked_app_name(comm: &str) -> Option<&'static str> {
    match comm {
        "firefox" => Some("firefox"),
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

pub struct GazaAIDaemon {
    pub config_dir: Option<PathBuf>,
    pub config: GazaAIConfig,
    pub memory: MemoryStore,
    pub detector: HotwordDetector,
    pub speech: SpeechEngine,
    pub brain: GazaAIBrain,
    pub controller: OSController,
    pub pending_action: Option<PendingAction>,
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

    pub fn handle_utterance(&mut self, command_text: &str, confirmed: bool) -> ActionResult {
        self.reload_config_if_changed();
        let low = command_text.trim().to_lowercase();

        if let Some(pending) = self.pending_action.take() {
            if matches!(low.as_str(), "yes" | "confirm" | "do it" | "proceed" | "ok" | "okay") {
                return self.controller.execute(&pending.action, &pending.params, true);
            }
            if matches!(low.as_str(), "no" | "cancel" | "stop" | "abort") {
                return ActionResult {
                    ok: true,
                    message: "Cancelled.".into(),
                    action: "cancel".into(),
                    needs_confirmation: false,
                    pending_action: None,
                };
            }
        }

        let intent = self.brain.parse(command_text);
        let res = self.controller.execute(&intent.action, &intent.params, confirmed);
        if res.needs_confirmation {
            self.pending_action = res.pending_action.clone();
        }
        res
    }

    pub fn process_transcript(&mut self, transcript: &str) -> Option<ActionResult> {
        self.reload_config_if_changed();
        let m = self.detector.detect(transcript);
        if !m.matched {
            return None;
        }
        let cmd = if m.remainder_command.is_empty() {
            self.speech.speak("Yes?");
            let heard = self.speech.listen_once(Some(self.config.command_timeout_seconds));
            if heard.is_empty() {
                return Some(ActionResult {
                    ok: false,
                    message: "I didn't catch a command.".into(),
                    action: "timeout".into(),
                    needs_confirmation: false,
                    pending_action: None,
                });
            }
            heard
        } else {
            m.remainder_command
        };
        let res = self.handle_utterance(&cmd, false);
        self.speech.speak(&res.message);
        Some(res)
    }

    pub fn run_forever(&mut self) {
        let stop = Arc::new(AtomicBool::new(false));
        let stop_obs = Arc::clone(&stop);
        let obs_cfg_dir = self.config_dir.clone();
        let obs_db = self.memory.db_path.clone();

        // Dedicated OS behavior observer & proactive popup thread (no GIL!)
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
            let transcript = self.speech.listen_once(Some(self.config.listen_chunk_seconds));
            if !transcript.is_empty() {
                self.process_transcript(&transcript);
            } else {
                thread::sleep(Duration::from_millis(300));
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

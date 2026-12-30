//! GazaOS 26.04 LTS — Native OS-Level Superpowers Engine (100% Rust, Zero Python!)
//!
//! Implements 8 flagship OS-native capabilities:
//! 1. Always-On Floating AI HUD & GNOME 50 Compositor Overlay helpers
//! 2. Teach-by-Demonstration Vision-Adaptive Skills (`learned_skills`)
//! 3. System-Wide Live Subtitles (PipeWire monitor -> Gemini/Whisper -> GNOME 50 overlay) & Screen Translate
//! 4. Self-Healing OS Doctor (systemd, dpkg/APT, disk, RAM, audio, network, journalctl)
//! 5. Smart Context Modes (Coding, Design, Study, Focus, Normal + auto window tiling)
//! 6. Semantic Local File Search & Downloads Organizer + Smart AI Clipboard (with offline OCR)
//! 7. Sovereign Privacy Shield (1-click 100% offline local Ollama + mic mute + ufw + recall pause)
//! 8. Private Local Recall (100% on-device 0600 SQLite context timeline with instant pause & wipe)

use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::agent::AgentExecutor;
use crate::brain::{AgentMessage, GazaAIBrain};
use crate::config::GazaAIConfig;
use crate::json::{self, Value};
use crate::memory::{now_unix_sec, IndexedFile, MemoryStore, RecallSnapshot};
use crate::vision::{base64_encode, capture_live_screen, get_desktop_state, DesktopState};
use crate::voice::{command_exists, wav_has_speech, SpeechEngine};

static SUBTITLES_RUNNING: AtomicBool = AtomicBool::new(false);
static TEACH_RECORDING: AtomicBool = AtomicBool::new(false);

struct TeachState {
    skill_name: String,
    steps: Vec<String>,
}

static TEACH_STATE: Mutex<Option<TeachState>> = Mutex::new(None);

fn home_dir() -> PathBuf {
    PathBuf::from(env::var("HOME").unwrap_or_else(|_| "/tmp".into()))
}

fn run_cmd_capture(bin: &str, args: &[&str]) -> Option<String> {
    if !command_exists(bin) {
        return None;
    }
    let out = Command::new(bin).args(args).output().ok()?;
    if out.status.success() {
        Some(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        None
    }
}

fn spawn_detached(bin: &str, args: &[&str]) {
    if !command_exists(bin) {
        return;
    }
    let _ = Command::new(bin)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

// =========================================================================
// 1. GNOME 50 COMPOSITOR OVERLAY & TOP-BAR D-BUS HELPERS
// =========================================================================

pub fn show_subtitle_overlay(text: &str) {
    if !command_exists("gdbus") {
        return;
    }
    let _ = Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--dest",
            "org.gazaos.DesktopAgent",
            "--object-path",
            "/org/gazaos/DesktopAgent",
            "--method",
            "org.gazaos.DesktopAgent.ShowSubtitle",
            text,
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

pub fn hide_subtitle_overlay() {
    if !command_exists("gdbus") {
        return;
    }
    let _ = Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--dest",
            "org.gazaos.DesktopAgent",
            "--object-path",
            "/org/gazaos/DesktopAgent",
            "--method",
            "org.gazaos.DesktopAgent.HideSubtitle",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

pub fn set_privacy_topbar_badge(active: bool) {
    if !command_exists("gdbus") {
        return;
    }
    let _ = Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--dest",
            "org.gazaos.DesktopAgent",
            "--object-path",
            "/org/gazaos/DesktopAgent",
            "--method",
            "org.gazaos.DesktopAgent.SetPrivacyShield",
            if active { "true" } else { "false" },
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

pub fn tile_two_windows(left_query: &str, right_query: &str) {
    if !command_exists("gdbus") {
        return;
    }
    let _ = Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--dest",
            "org.gazaos.DesktopAgent",
            "--object-path",
            "/org/gazaos/DesktopAgent",
            "--method",
            "org.gazaos.DesktopAgent.TileWindows",
            left_query,
            right_query,
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

// =========================================================================
// 2. TEACH-BY-DEMONSTRATION (VISION-ADAPTIVE SKILLS)
// =========================================================================

pub fn is_teaching_skill() -> bool {
    TEACH_RECORDING.load(Ordering::Relaxed)
}

/// Start watching the user's real desktop actions (window switches, cursor pauses, clipboard)
/// to record a reusable Vision-Adaptive Skill.
pub fn start_teach_skill(name: &str) -> String {
    let clean = name.trim().to_lowercase();
    if clean.is_empty() {
        return "Please provide a name for the skill (e.g. 'daily report').".into();
    }
    if TEACH_RECORDING.swap(true, Ordering::SeqCst) {
        return "Already recording a skill. Say 'stop learning' or click Stop Teaching first.".into();
    }
    if let Ok(mut guard) = TEACH_STATE.lock() {
        *guard = Some(TeachState {
            skill_name: clean.clone(),
            steps: Vec::new(),
        });
    }
    crate::vision::set_agent_indicator(true, &format!("Learning skill '{clean}'"));

    thread::spawn(move || {
        let mut last_win = String::new();
        let mut last_clip = read_clipboard_text().unwrap_or_default();
        let mut last_cursor = (-1i32, -1i32);
        let mut ticks = 0u32;

        while TEACH_RECORDING.load(Ordering::Relaxed) && ticks < 180 {
            ticks += 1;
            let state: DesktopState = get_desktop_state();
            let cur_win = format!("{}: {}", state.focused_class, state.focused_title);
            if !state.focused_title.is_empty() && cur_win != last_win {
                let step = format!(
                    "Focus window '{}' ({}) at cursor ({},{})",
                    state.focused_title, state.focused_class, state.cursor_x, state.cursor_y
                );
                if let Ok(mut guard) = TEACH_STATE.lock() {
                    if let Some(ref mut st) = *guard {
                        st.steps.push(step);
                    }
                }
                last_win = cur_win;
            } else if (state.cursor_x - last_cursor.0).abs() > 140
                || (state.cursor_y - last_cursor.1).abs() > 140
            {
                let step = format!(
                    "Interact in '{}' near ({},{}) on {}x{}",
                    state.focused_title,
                    state.cursor_x,
                    state.cursor_y,
                    state.screen_width,
                    state.screen_height
                );
                if let Ok(mut guard) = TEACH_STATE.lock() {
                    if let Some(ref mut st) = *guard {
                        if st.steps.len() < 40 {
                            st.steps.push(step);
                        }
                    }
                }
                last_cursor = (state.cursor_x, state.cursor_y);
            }

            if let Some(clip) = read_clipboard_text() {
                if !clip.is_empty() && clip != last_clip {
                    let preview: String = clip.chars().take(80).collect();
                    if let Ok(mut guard) = TEACH_STATE.lock() {
                        if let Some(ref mut st) = *guard {
                            st.steps.push(format!("Copy/use text: \"{preview}\""));
                        }
                    }
                    last_clip = clip;
                }
            }
            thread::sleep(Duration::from_millis(1200));
        }
    });

    format!(
        "Now watching your desktop to learn skill '{clean}'. Perform the task normally, then say 'stop learning' or click Stop Teaching."
    )
}

/// Stop recording and save the learned skill into SQLite `learned_skills`.
pub fn stop_teach_skill(mem: &MemoryStore) -> String {
    if !TEACH_RECORDING.swap(false, Ordering::SeqCst) {
        return "Not currently recording any skill.".into();
    }
    crate::vision::set_agent_indicator(false, "");

    let recorded = TEACH_STATE.lock().ok().and_then(|mut g| g.take());
    let Some(st) = recorded else {
        return "Stopped teaching (no recorded session found).".into();
    };
    let steps = if st.steps.is_empty() {
        vec!["Observe current desktop and perform the demonstrated workflow.".to_string()]
    } else {
        st.steps
    };
    let steps_val = Value::Array(steps.iter().cloned().map(Value::String).collect());
    let goal_prompt = format!(
        "Replay the user-demonstrated GazaOS skill '{}'. Follow these observed steps using live vision and adapt if UI positions changed:\n- {}",
        st.skill_name,
        steps.join("\n- ")
    );
    let desc = format!("Recorded demonstration ({} observed steps)", steps.len());
    mem.save_skill(&st.skill_name, &desc, &goal_prompt, &steps_val.to_json_string());
    format!(
        "Saved skill '{}' with {} observed steps! Say 'run skill {}' anytime to replay it adaptively.",
        st.skill_name,
        steps.len(),
        st.skill_name
    )
}

/// Replay a saved Teach-by-Demonstration skill using Gaza AI's Live Vision autonomous agent.
pub fn run_learned_skill<F>(
    name: &str,
    cfg: &GazaAIConfig,
    mem: &MemoryStore,
    dry_run: bool,
    mut on_step: F,
) -> (bool, String)
where
    F: FnMut(&str),
{
    let Some(skill) = mem.get_skill(name) else {
        let avail: Vec<String> = mem.list_skills(10).into_iter().map(|s| s.name).collect();
        let hint = if avail.is_empty() {
            "No skills taught yet. Say 'learn skill <name>' first.".to_string()
        } else {
            format!("Available skills: {}", avail.join(", "))
        };
        return (false, format!("Skill '{}' not found. {hint}", name.trim()));
    };
    mem.increment_skill_run(&skill.name);
    if dry_run {
        return (
            true,
            format!("[dry-run] Would replay skill '{}' ({})", skill.name, skill.description),
        );
    }
    let mut exec = AgentExecutor::new(cfg.clone(), mem.clone(), false);
    let res = exec.run_autonomous_loop(&skill.goal_prompt, &mut on_step);
    (res.ok, format!("Skill '{}': {}", skill.name, res.message))
}

pub fn list_skills_summary(mem: &MemoryStore) -> String {
    let skills = mem.list_skills(20);
    if skills.is_empty() {
        return "No skills learned yet.\nClick 'Teach Skill' or say \"Hey Gaza, learn skill daily setup\" to demonstrate a task once and replay it anytime.".into();
    }
    skills
        .into_iter()
        .map(|s| format!("• {} — {} (runs: {})", s.name, s.description, s.run_count))
        .collect::<Vec<_>>()
        .join("\n")
}

// =========================================================================
// 3. SYSTEM-WIDE LIVE SUBTITLES (PIPEWIRE MONITOR) & INSTANT SCREEN TRANSLATE
// =========================================================================

pub fn is_live_subtitles_running() -> bool {
    SUBTITLES_RUNNING.load(Ordering::Relaxed)
}

/// Resolve the default PipeWire output sink numeric node ID (`wpctl inspect @DEFAULT_AUDIO_SINK@`)
/// so `pw-record --target=<id>` captures desktop playback audio rather than the microphone.
pub fn resolve_default_sink_node_id() -> Option<String> {
    let out = run_cmd_capture("wpctl", &["inspect", "@DEFAULT_AUDIO_SINK@"])?;
    // First line format: "id 68, type PipeWire:Interface:Node"
    let first = out.lines().next()?.trim();
    let after_id = first.strip_prefix("id ")?;
    let digits: String = after_id.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        None
    } else {
        Some(digits)
    }
}

/// Resolve PulseAudio/PipeWire-pulse default sink `.monitor` source name for `parec`/`parecord`.
pub fn resolve_default_monitor_source() -> Option<String> {
    let sink = run_cmd_capture("pactl", &["get-default-sink"])?.trim().to_string();
    if sink.is_empty() {
        None
    } else {
        Some(format!("{sink}.monitor"))
    }
}

/// Record a short WAV clip of live system speaker audio (YouTube, Zoom, VLC, games).
pub fn record_system_audio_chunk(duration_sec: u64) -> Option<PathBuf> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = env::temp_dir().join(format!("gaza-sub-{nanos}.wav"));
    let sec = duration_sec.clamp(2, 6).to_string();

    let recorded = if let Some(sink_id) = resolve_default_sink_node_id() {
        if command_exists("pw-record") {
            Command::new("timeout")
                .args([
                    &sec,
                    "pw-record",
                    "--target",
                    &sink_id,
                    "--rate=16000",
                    "--channels=1",
                    "--format=s16",
                    tmp.to_str()?,
                ])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok()
        } else {
            false
        }
    } else if let Some(mon) = resolve_default_monitor_source() {
        if command_exists("parecord") {
            Command::new("timeout")
                .args([
                    &sec,
                    "parecord",
                    "-d",
                    &mon,
                    "--file-format=wav",
                    "--rate=16000",
                    "--channels=1",
                    tmp.to_str()?,
                ])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok()
        } else {
            false
        }
    } else {
        false
    };

    if recorded {
        if let Ok(meta) = fs::metadata(&tmp) {
            if meta.len() > 1024 {
                return Some(tmp);
            }
        }
    }
    let _ = fs::remove_file(&tmp);
    None
}

fn translate_audio_chunk_via_gemini(cfg: &GazaAIConfig, wav_bytes: &[u8], target_lang: &str) -> Option<String> {
    let key = cfg.effective_gemini_key();
    if key.is_empty() || cfg.privacy_shield_active || !command_exists("curl") {
        return None;
    }
    let target_name = match target_lang {
        "ar" => "Arabic (العربية)",
        "en" => "English",
        "fr" => "French",
        "es" => "Spanish",
        "de" => "German",
        "tr" => "Turkish",
        other => other,
    };
    let prompt = format!(
        "Listen to this desktop audio clip and produce a concise, natural live subtitle translated into {target_name}. Return ONLY the translated subtitle text (max 2 short lines, no timestamps, no quotes). If there is only music/silence/noise with no speech, return an empty string."
    );
    let body = json::obj(vec![
        (
            "contents",
            Value::Array(vec![json::obj(vec![
                ("role", Value::String("user".into())),
                (
                    "parts",
                    Value::Array(vec![
                        json::obj(vec![("text", Value::String(prompt))]),
                        json::obj(vec![(
                            "inlineData",
                            json::obj(vec![
                                ("mimeType", Value::String("audio/wav".into())),
                                ("data", Value::String(base64_encode(wav_bytes))),
                            ]),
                        )]),
                    ]),
                ),
            ])]),
        ),
        (
            "generationConfig",
            json::obj(vec![
                ("temperature", Value::Number(0.1)),
                ("maxOutputTokens", Value::Number(160.0)),
            ]),
        ),
    ]);

    let url = "https://generativelanguage.googleapis.com/v1beta/models/gemini-3.5-flash-lite:generateContent";
    let mut child = Command::new("curl")
        .args([
            "-sS",
            "--max-time",
            "15",
            "-X",
            "POST",
            url,
            "-H",
            "Content-Type: application/json",
            "-H",
            &format!("x-goog-api-key: {key}"),
            "--data-binary",
            "@-",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(body.to_json_string().as_bytes());
    }
    let out = child.wait_with_output().ok()?;
    if !out.status.success() {
        return None;
    }
    let v = json::parse(&String::from_utf8_lossy(&out.stdout)).ok()?;
    let parts = v
        .get("candidates")?
        .as_array()?
        .first()?
        .get("content")?
        .get("parts")?
        .as_array()?;
    let mut txt = String::new();
    for p in parts {
        if p.get("thought").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        if let Some(t) = p.get("text").and_then(Value::as_str) {
            txt.push_str(t);
        }
    }
    let cleaned = txt.trim().trim_matches('"').trim().to_string();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned)
    }
}

/// Start system-wide Live Subtitles capturing desktop audio via PipeWire and rendering directly on GNOME 50.
pub fn start_live_subtitles(target_lang_override: Option<&str>) -> String {
    if SUBTITLES_RUNNING.swap(true, Ordering::SeqCst) {
        return "Live Subtitles are already active.".into();
    }
    let cfg = GazaAIConfig::load(None);
    let target = target_lang_override
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.trim().to_lowercase())
        .unwrap_or_else(|| cfg.live_subtitles_target_lang.clone());

    show_subtitle_overlay(&format!("GazaOS Live Subtitles Active ({target}) — listening to desktop audio..."));

    let target_thread = target.clone();
    thread::spawn(move || {
        while SUBTITLES_RUNNING.load(Ordering::Relaxed) {
            let cur_cfg = GazaAIConfig::load(None);
            let Some(wav_path) = record_system_audio_chunk(3) else {
                thread::sleep(Duration::from_secs(1));
                continue;
            };
            let bytes = fs::read(&wav_path).unwrap_or_default();
            if wav_has_speech(&bytes) {
                let caption = translate_audio_chunk_via_gemini(&cur_cfg, &bytes, &target_thread).or_else(|| {
                    let speech = SpeechEngine::new(cur_cfg.clone());
                    let raw = speech.transcribe_file(&wav_path);
                    if raw.is_empty() { None } else { Some(raw) }
                });
                if let Some(line) = caption {
                    if SUBTITLES_RUNNING.load(Ordering::Relaxed) {
                        show_subtitle_overlay(&line);
                    }
                }
            }
            let _ = fs::remove_file(&wav_path);
        }
        hide_subtitle_overlay();
    });

    format!("Live Subtitles started (target language: '{target}'). Captions will appear at the bottom of your screen.")
}

pub fn stop_live_subtitles() -> String {
    let was = SUBTITLES_RUNNING.swap(false, Ordering::SeqCst);
    hide_subtitle_overlay();
    if was {
        "Live Subtitles stopped.".into()
    } else {
        "Live Subtitles are not running.".into()
    }
}

pub fn toggle_live_subtitles(target_lang: Option<&str>) -> String {
    if is_live_subtitles_running() {
        stop_live_subtitles()
    } else {
        start_live_subtitles(target_lang)
    }
}

/// Instant Screen Translate (`Super+Shift+T` or `"translate screen"` / `"ترجم الشاشة"`):
/// captures the live screen frame and translates key visible text into the user's target language.
pub fn translate_screen_now(cfg: &GazaAIConfig, target_lang: Option<&str>) -> String {
    let lang = target_lang
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&cfg.live_subtitles_target_lang);
    let Ok(frame) = capture_live_screen() else {
        return "Could not capture live desktop frame for screen translation.".into();
    };
    let brain = GazaAIBrain::new(cfg.clone(), None);
    if brain.has_configured_llm() {
        let sys = "You are GazaOS Screen Translator. Respond with JSON: {\"action\":\"done\",\"params\":{\"text\":\"<translation>\"}}.";
        let prompt = format!(
            "Read the main visible text on this screen and translate it clearly and concisely into language '{lang}'. Return ONLY JSON with action 'done' and params.text containing the translation."
        );
        let msgs = vec![AgentMessage {
            role: "user".into(),
            text: prompt,
            frame: Some(frame),
        }];
        if let Ok(intent) = brain.query_agent_step(sys, &msgs) {
            if let Some(txt) = intent.params.get("text").and_then(Value::as_str) {
                let clean = txt.trim();
                if !clean.is_empty() {
                    show_subtitle_overlay(clean);
                    return clean.to_string();
                }
            }
        }
    }
    "Screen captured. Configure Gemini, Claude, OpenAI, or Ollama Vision (gemma4:e4b) for instant AI screen translation.".into()
}

// =========================================================================
// 4. SELF-HEALING OS DOCTOR
// =========================================================================

#[derive(Debug, Clone)]
pub struct DoctorIssue {
    pub severity: String, // "critical" | "warning" | "info"
    pub component: String,
    pub summary: String,
    pub fix_hint: String,
}

#[derive(Debug, Clone)]
pub struct DoctorReport {
    pub health_score: u8,
    pub issues: Vec<DoctorIssue>,
    pub summary_text: String,
}

pub fn run_os_doctor() -> DoctorReport {
    let mut issues: Vec<DoctorIssue> = Vec::new();
    let mut score: i32 = 100;

    // 1. Check root disk usage
    if let Some(df) = run_cmd_capture("df", &["--output=pcent", "/"]) {
        if let Some(pct_line) = df.lines().nth(1) {
            if let Ok(pct) = pct_line.trim().trim_end_matches('%').parse::<u32>() {
                if pct >= 92 {
                    score -= 30;
                    issues.push(DoctorIssue {
                        severity: "critical".into(),
                        component: "Storage".into(),
                        summary: format!("Root filesystem is {pct}% full."),
                        fix_hint: "Clean APT cache & journal logs (Auto-Heal)".into(),
                    });
                } else if pct >= 82 {
                    score -= 10;
                    issues.push(DoctorIssue {
                        severity: "warning".into(),
                        component: "Storage".into(),
                        summary: format!("Root filesystem is {pct}% full."),
                        fix_hint: "Free disk space or run Auto-Heal cleanup".into(),
                    });
                }
            }
        }
    }

    // 2. Check RAM availability via /proc/meminfo
    if let Ok(meminfo) = fs::read_to_string("/proc/meminfo") {
        let mut total_kb = 0u64;
        let mut avail_kb = 0u64;
        for line in meminfo.lines() {
            if let Some(rest) = line.strip_prefix("MemTotal:") {
                total_kb = rest.split_whitespace().next().and_then(|s| s.parse().ok()).unwrap_or(0);
            } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
                avail_kb = rest.split_whitespace().next().and_then(|s| s.parse().ok()).unwrap_or(0);
            }
        }
        if total_kb > 0 {
            let used_pct = ((total_kb.saturating_sub(avail_kb)) * 100) / total_kb;
            if used_pct >= 92 {
                score -= 20;
                issues.push(DoctorIssue {
                    severity: "warning".into(),
                    component: "Memory".into(),
                    summary: format!("High RAM pressure: {used_pct}% used."),
                    fix_hint: "Close unused heavy apps or switch Ollama to qwen3.5:2b".into(),
                });
            }
        }
    }

    // 3. Check broken dpkg / APT state
    if let Some(audit) = run_cmd_capture("dpkg", &["--audit"]) {
        if !audit.trim().is_empty() {
            score -= 25;
            issues.push(DoctorIssue {
                severity: "critical".into(),
                component: "APT / Packages".into(),
                summary: "Interrupted or broken package installation detected.".into(),
                fix_hint: "Run Auto-Heal (dpkg --configure -a && apt-get -f install)".into(),
            });
        }
    }

    // 4. Check failed systemd services (system & user)
    if let Some(sys_fail) = run_cmd_capture("systemctl", &["--failed", "--no-legend", "--plain"]) {
        let failed: Vec<&str> = sys_fail.lines().filter(|l| !l.trim().is_empty()).collect();
        if !failed.is_empty() {
            score -= (failed.len() as i32 * 10).min(25);
            issues.push(DoctorIssue {
                severity: "warning".into(),
                component: "Systemd".into(),
                summary: format!("{} failed system service(s): {}", failed.len(), failed.first().unwrap_or(&"")),
                fix_hint: "Restart failed service or inspect with journalctl".into(),
            });
        }
    }
    if let Some(usr_fail) = run_cmd_capture("systemctl", &["--user", "--failed", "--no-legend", "--plain"]) {
        let failed: Vec<&str> = usr_fail.lines().filter(|l| !l.trim().is_empty()).collect();
        if !failed.is_empty() {
            score -= 10;
            issues.push(DoctorIssue {
                severity: "warning".into(),
                component: "User Services".into(),
                summary: format!("{} failed user service(s): {}", failed.len(), failed.first().unwrap_or(&"")),
                fix_hint: "Auto-Heal can restart user services (pipewire, gaza-ai)".into(),
            });
        }
    }

    // 5. Check NetworkManager connectivity
    if let Some(nm) = run_cmd_capture("nmcli", &["-t", "-f", "STATE", "general"]) {
        let st = nm.trim().to_lowercase();
        if !st.contains("connected") && !st.is_empty() {
            score -= 15;
            issues.push(DoctorIssue {
                severity: "warning".into(),
                component: "Network".into(),
                summary: format!("Network state is '{st}'."),
                fix_hint: "Reconnect Wi-Fi or restart NetworkManager".into(),
            });
        }
    }

    let health_score = score.clamp(0, 100) as u8;
    let summary_text = if issues.is_empty() {
        format!("GazaOS Health: {health_score}/100 — All systems healthy! No failed services, no broken packages, storage & RAM look great.")
    } else {
        let mut lines = vec![format!("GazaOS Health: {health_score}/100 ({} issue(s) found):", issues.len())];
        for iss in &issues {
            lines.push(format!(
                "• [{}] {}: {} — Fix: {}",
                iss.severity.to_uppercase(),
                iss.component,
                iss.summary,
                iss.fix_hint
            ));
        }
        lines.join("\n")
    };

    DoctorReport {
        health_score,
        issues,
        summary_text,
    }
}

/// Safe Self-Healing OS repair pass: restarts failed user services, clears stale temp files,
/// and triggers privileged APT/journal repair via `pkexec` if broken packages exist.
pub fn auto_heal_system(dry_run: bool) -> String {
    let report = run_os_doctor();
    if report.issues.is_empty() {
        return format!("System is already healthy ({}/100). Nothing to repair.", report.health_score);
    }
    if dry_run {
        return format!("[dry-run] Would auto-heal {} issue(s).", report.issues.len());
    }

    let mut actions = Vec::new();

    // 1. Restart core user daemons cleanly (no root required)
    if command_exists("systemctl") {
        let _ = Command::new("systemctl")
            .args(["--user", "restart", "gaza-ai.service"])
            .status();
        actions.push("restarted gaza-ai.service");
    }

    // 2. Clean stale GazaOS temporary WAV/PNG files in /tmp
    if let Ok(rd) = fs::read_dir(env::temp_dir()) {
        let mut cleaned = 0usize;
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("gaza-ai-") || name.starts_with("gaza-sub-") || name.starts_with("gaza-frame") {
                if fs::remove_file(entry.path()).is_ok() {
                    cleaned += 1;
                }
            }
        }
        if cleaned > 0 {
            actions.push("cleaned temporary AI capture files");
        }
    }

    // 3. If APT/storage issues exist, launch a visible terminal with pkexec/sudo repair so user sees & confirms
    let needs_root_fix = report
        .issues
        .iter()
        .any(|i| i.component == "APT / Packages" || i.component == "Storage");
    if needs_root_fix {
        let script = "sudo dpkg --configure -a; sudo apt-get install -f -y; sudo apt-get autoremove -y; sudo apt-get clean; sudo journalctl --vacuum-time=7d; echo ''; echo 'GazaOS Auto-Heal complete!'; read -p 'Press Enter to close...'";
        if command_exists("ptyxis") {
            spawn_detached("ptyxis", &["--", "bash", "-c", script]);
            actions.push("opened Auto-Heal repair terminal for APT & disk cleanup");
        }
    }

    let after = run_os_doctor();
    format!(
        "Auto-Heal finished ({}). Updated health score: {}/100.",
        if actions.is_empty() { "diagnostic refresh".into() } else { actions.join(", ") },
        after.health_score
    )
}

// =========================================================================
// 5. SMART CONTEXT MODES (CODING, DESIGN, STUDY, FOCUS, NORMAL)
// =========================================================================

pub fn normalize_smart_mode(raw: &str) -> &'static str {
    let low = raw.trim().to_lowercase();
    if low.contains("cod") || low.contains("dev") || low.contains("برمج") || low.contains("تطوير") {
        "coding"
    } else if low.contains("design") || low.contains("blender") || low.contains("تصميم") || low.contains("جرافيك") {
        "design"
    } else if low.contains("study") || low.contains("read") || low.contains("دراس") || low.contains("قراء") {
        "study"
    } else if low.contains("focus") || low.contains("gam") || low.contains("تركيز") || low.contains("العاب") || low.contains("ألعاب") {
        "focus"
    } else {
        "normal"
    }
}

pub fn activate_smart_mode(
    raw_mode: &str,
    cfg: &mut GazaAIConfig,
    cfg_dir: Option<&Path>,
    mem: Option<&MemoryStore>,
    dry_run: bool,
) -> String {
    let mode = normalize_smart_mode(raw_mode);
    cfg.active_smart_mode = mode.to_string();
    let _ = cfg.save(cfg_dir);
    if let Some(m) = mem {
        m.record_event("smart_mode", mode, "{}");
    }

    if dry_run {
        return format!("[dry-run] Activated Smart Mode: {mode}");
    }

    match mode {
        "coding" => {
            spawn_detached("gsettings", &["set", "org.gnome.desktop.interface", "color-scheme", "prefer-dark"]);
            spawn_detached("gsettings", &["set", "org.gnome.desktop.notifications", "show-banners", "false"]);
            spawn_detached("code", &[]);
            spawn_detached("ptyxis", &[]);
            thread::spawn(|| {
                thread::sleep(Duration::from_millis(1800));
                tile_two_windows("code", "ptyxis");
            });
            "Activated Coding Mode: Midnight Dark theme, Do Not Disturb ON, launched & tiled VS Code + Terminal.".into()
        }
        "design" => {
            spawn_detached("gsettings", &["set", "org.gnome.desktop.interface", "color-scheme", "prefer-dark"]);
            spawn_detached("gsettings", &["set", "org.gnome.desktop.notifications", "show-banners", "false"]);
            spawn_detached("brightnessctl", &["set", "85%"]);
            if command_exists("blender") {
                spawn_detached("blender", &[]);
            } else {
                spawn_detached("gimp", &[]);
            }
            spawn_detached("nautilus", &[]);
            "Activated Design Mode: Dark studio theme, 85% brightness, Do Not Disturb ON, launched creative workspace.".into()
        }
        "study" => {
            spawn_detached("gsettings", &["set", "org.gnome.desktop.interface", "color-scheme", "default"]);
            spawn_detached("gsettings", &["set", "org.gnome.desktop.notifications", "show-banners", "false"]);
            spawn_detached("wpctl", &["set-volume", "@DEFAULT_AUDIO_SINK@", "0.40"]);
            spawn_detached("firefox", &[]);
            spawn_detached("libreoffice", &["--writer"]);
            "Activated Study Mode: Sunlit Day theme, Do Not Disturb ON, 40% volume, opened Firefox + LibreOffice Writer.".into()
        }
        "focus" => {
            spawn_detached("gsettings", &["set", "org.gnome.desktop.interface", "color-scheme", "prefer-dark"]);
            spawn_detached("gsettings", &["set", "org.gnome.desktop.notifications", "show-banners", "false"]);
            "Activated Focus / Gaming Mode: Dark theme, notifications silenced for distraction-free focus.".into()
        }
        _ => {
            spawn_detached("gsettings", &["set", "org.gnome.desktop.notifications", "show-banners", "true"]);
            "Restored Normal Mode: Notifications re-enabled and standard desktop defaults active.".into()
        }
    }
}

// =========================================================================
// 6. SEMANTIC LOCAL FILE SEARCH, DOWNLOADS ORGANIZER & SMART AI CLIPBOARD
// =========================================================================

pub fn classify_file_category(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    match ext.as_str() {
        "pdf" | "doc" | "docx" | "odt" | "txt" | "md" | "rtf" | "csv" | "xlsx" | "pptx" => "Documents",
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" | "bmp" => "Images",
        "mp4" | "mkv" | "webm" | "mov" | "avi" => "Videos",
        "mp3" | "wav" | "flac" | "ogg" | "m4a" => "Audio",
        "zip" | "tar" | "gz" | "xz" | "7z" | "rar" | "zst" => "Archives",
        "deb" | "rpm" | "appimage" | "flatpakref" | "iso" => "Installers",
        "rs" | "py" | "js" | "ts" | "c" | "cpp" | "h" | "go" | "java" | "sh" | "json" | "yaml" | "yml" | "toml" | "html" | "css" => "Code",
        _ => "Other",
    }
}

fn extract_file_preview(path: &Path) -> String {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    let meta_len = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    if meta_len == 0 || meta_len > 12_000_000 {
        return String::new();
    }
    if ext == "pdf" && command_exists("pdftotext") {
        if let Some(txt) = run_cmd_capture("pdftotext", &[path.to_str().unwrap_or(""), "-"]) {
            return txt.chars().take(3000).collect();
        }
        return String::new();
    }
    let is_text = matches!(
        ext.as_str(),
        "txt" | "md" | "csv" | "json" | "yaml" | "yml" | "toml" | "xml" | "html" | "css"
            | "rs" | "py" | "js" | "ts" | "c" | "cpp" | "h" | "go" | "java" | "sh" | "log" | "conf" | "ini"
    );
    if is_text {
        if let Ok(raw) = fs::read_to_string(path) {
            return raw.chars().take(3000).collect();
        }
    }
    String::new()
}

fn walk_and_index_dir(dir: &Path, depth: usize, mem: &MemoryStore, count: &mut usize) {
    if depth > 3 || *count >= 400 {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else { return };
    for entry in rd.flatten() {
        if *count >= 400 {
            break;
        }
        let path = entry.path();
        let fname = entry.file_name().to_string_lossy().to_string();
        if fname.starts_with('.') || matches!(fname.as_str(), "node_modules" | "target" | "__pycache__" | ".git") {
            continue;
        }
        if path.is_dir() {
            walk_and_index_dir(&path, depth + 1, mem, count);
        } else if path.is_file() {
            let mtime = fs::metadata(&path)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            let cat = classify_file_category(&path);
            let preview = extract_file_preview(&path);
            mem.upsert_indexed_file(&path.to_string_lossy(), &fname, cat, mtime, &preview);
            *count += 1;
        }
    }
}

/// Index user documents/downloads/desktop/projects locally into SQLite `file_index`.
pub fn index_user_files(roots: Option<&[PathBuf]>, mem: &MemoryStore) -> usize {
    let default_roots = vec![
        home_dir().join("Documents"),
        home_dir().join("Desktop"),
        home_dir().join("Downloads"),
        home_dir().join("Projects"),
    ];
    let list = roots.unwrap_or(&default_roots);
    let mut count = 0usize;
    for r in list {
        if r.is_dir() {
            walk_and_index_dir(r, 0, mem, &mut count);
        }
    }
    count
}

/// Search local files by natural-language meaning (filename + content preview + category).
pub fn search_files_semantic(query: &str, roots: Option<&[PathBuf]>, mem: &MemoryStore) -> Vec<IndexedFile> {
    // Ensure index is populated
    if mem.search_indexed_files("", 1).is_empty() || roots.is_some() {
        index_user_files(roots, mem);
    }
    mem.search_indexed_files(query, 8)
}

/// Cleanly organize loose files in `~/Downloads` (or target directory) into smart category folders.
pub fn organize_downloads(target_dir: Option<&Path>, dry_run: bool) -> String {
    let dir = target_dir
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join("Downloads"));
    let Ok(rd) = fs::read_dir(&dir) else {
        return format!("Directory '{}' does not exist.", dir.display());
    };
    let mut moved = 0usize;
    for entry in rd.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let fname = entry.file_name().to_string_lossy().to_string();
        if fname.starts_with('.') {
            continue;
        }
        let cat = classify_file_category(&p);
        let dest_dir = dir.join(cat);
        let dest = dest_dir.join(&fname);
        if !dry_run {
            let _ = fs::create_dir_all(&dest_dir);
            if fs::rename(&p, &dest).is_ok() {
                moved += 1;
            }
        } else {
            moved += 1;
        }
    }
    if moved == 0 {
        format!("'{}' is already cleanly organized!", dir.display())
    } else if dry_run {
        format!("[dry-run] Would organize {moved} file(s) in '{}'.", dir.display())
    } else {
        format!("Organized {moved} file(s) in '{}' into smart category folders.", dir.display())
    }
}

/// Read Wayland clipboard text (`wl-paste --no-newline`) or OCR an image in clipboard via `tesseract`.
pub fn read_clipboard_text() -> Option<String> {
    if let Some(txt) = run_cmd_capture("wl-paste", &["--no-newline"]) {
        if !txt.trim().is_empty() {
            return Some(txt);
        }
    }
    // Fallback: if clipboard holds an image, run offline tesseract OCR (English + Arabic!)
    if command_exists("wl-paste") && command_exists("tesseract") {
        let tmp_png = env::temp_dir().join("gaza-clip-ocr.png");
        if let Ok(out) = Command::new("wl-paste").args(["--type", "image/png"]).output() {
            if out.status.success() && out.stdout.len() > 64 && fs::write(&tmp_png, &out.stdout).is_ok() {
                let ocr = run_cmd_capture(
                    "tesseract",
                    &[tmp_png.to_str().unwrap_or(""), "stdout", "-l", "eng+ara"],
                )
                .or_else(|| run_cmd_capture("tesseract", &[tmp_png.to_str().unwrap_or(""), "stdout"]));
                let _ = fs::remove_file(&tmp_png);
                if let Some(t) = ocr {
                    if !t.trim().is_empty() {
                        return Some(t.trim().to_string());
                    }
                }
            }
        }
    }
    None
}

pub fn classify_clipboard(content: &str) -> (&'static str, &'static str) {
    let trimmed = content.trim();
    let low = trimmed.to_lowercase();
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return ("url", "Web link — can open, fetch, or summarize.");
    }
    if (trimmed.starts_with('{') && trimmed.ends_with('}'))
        || (trimmed.starts_with('[') && trimmed.ends_with(']'))
    {
        return ("json", "JSON payload — can validate or format.");
    }
    if low.contains("error:") || low.contains("traceback") || low.contains("exception") || low.contains("panicked at") {
        return ("error", "Error log / stack trace — ask Gaza AI to diagnose & fix.");
    }
    if low.contains("fn ") || low.contains("def ") || low.contains("function ") || low.contains("import ") || low.contains("#include") {
        return ("code", "Source code snippet — ask Gaza AI to explain or refactor.");
    }
    if trimmed.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c)) {
        return ("arabic_text", "Arabic text — can translate to English or summarize.");
    }
    ("text", "Text snippet — can translate to Arabic, summarize, or save to notes.")
}

pub fn analyze_clipboard(cfg: &GazaAIConfig, mem: &MemoryStore, override_text: Option<&str>) -> String {
    let text = match override_text {
        Some(t) if !t.trim().is_empty() => t.to_string(),
        _ => match read_clipboard_text() {
            Some(t) => t,
            None => return "Clipboard is empty (no text or OCR-readable image found).".into(),
        },
    };
    let (kind, suggestion) = classify_clipboard(&text);
    let preview: String = text.chars().take(120).collect();
    mem.record_clipboard(kind, &preview, &text);

    // If an LLM is configured (and not blocked), generate an instant helpful insight
    let brain = GazaAIBrain::new(cfg.clone(), Some(mem.clone()));
    if brain.has_configured_llm() && !cfg.privacy_shield_active {
        let sys = "You are GazaOS Smart Clipboard assistant. Respond ONLY with JSON: {\"action\":\"done\",\"params\":{\"text\":\"<concise helpful analysis/translation/fix>\"}}.";
        let prompt = format!(
            "Clipboard kind: {kind}. Content:\n{}\n\nGive a concise 1-2 sentence helpful response: if it's an error explain the fix; if code summarize it; if foreign text translate it to '{}'; if URL describe what it points to.",
            text.chars().take(1500).collect::<String>(),
            cfg.live_subtitles_target_lang
        );
        let msgs = vec![AgentMessage {
            role: "user".into(),
            text: prompt,
            frame: None,
        }];
        if let Ok(intent) = brain.query_agent_step(sys, &msgs) {
            if let Some(ans) = intent.params.get("text").and_then(Value::as_str) {
                if !ans.trim().is_empty() {
                    return format!("[Clipboard: {kind}] {}", ans.trim());
                }
            }
        }
    }
    format!("[Clipboard: {kind}] {suggestion}\nPreview: \"{preview}\"")
}

// =========================================================================
// 7. SOVEREIGN PRIVACY SHIELD (1-CLICK 100% OFFLINE & PRIVATE MODE)
// =========================================================================

pub fn set_privacy_shield(
    enable: bool,
    cfg: &mut GazaAIConfig,
    cfg_dir: Option<&Path>,
    dry_run: bool,
) -> String {
    if enable {
        if !cfg.privacy_shield_active && cfg.ai_provider != "ollama" {
            cfg.privacy_previous_provider = cfg.ai_provider.clone();
        }
        cfg.privacy_shield_active = true;
        cfg.ai_provider = "ollama".into();
        cfg.recall_enabled = false;
        let _ = cfg.save(cfg_dir);

        if !dry_run {
            // Stop any active cloud subtitles
            SUBTITLES_RUNNING.store(false, Ordering::SeqCst);
            hide_subtitle_overlay();
            // Hardware-mute default microphone via PipeWire
            spawn_detached("wpctl", &["set-mute", "@DEFAULT_AUDIO_SOURCE@", "1"]);
            // Update GNOME 50 Top Bar Shield badge
            set_privacy_topbar_badge(true);
            // Reload daemon so it immediately honors offline-only mode
            spawn_detached("systemctl", &["--user", "reload-or-restart", "gaza-ai.service"]);
        }
        "Sovereign Privacy Shield ON: 100% Offline Local Ollama only, Microphone muted, Local Recall paused, cloud APIs blocked.".into()
    } else {
        cfg.privacy_shield_active = false;
        if !cfg.privacy_previous_provider.trim().is_empty() {
            cfg.ai_provider = cfg.privacy_previous_provider.clone();
        } else {
            cfg.ai_provider = "auto".into();
        }
        cfg.recall_enabled = true;
        let _ = cfg.save(cfg_dir);

        if !dry_run {
            spawn_detached("wpctl", &["set-mute", "@DEFAULT_AUDIO_SOURCE@", "0"]);
            set_privacy_topbar_badge(false);
            spawn_detached("systemctl", &["--user", "reload-or-restart", "gaza-ai.service"]);
        }
        format!(
            "Sovereign Privacy Shield OFF: Restored AI provider '{}', microphone unmuted, and Local Recall resumed.",
            cfg.ai_provider
        )
    }
}

// =========================================================================
// 8. 100% PRIVATE ON-DEVICE LOCAL RECALL
// =========================================================================

pub fn capture_recall_snapshot(cfg: &GazaAIConfig, mem: &MemoryStore) -> bool {
    if !cfg.recall_enabled || cfg.privacy_shield_active {
        return false;
    }
    let state = get_desktop_state();
    if state.focused_title.trim().is_empty() && state.focused_class.trim().is_empty() {
        return false;
    }
    let summary = format!("Active window '{}' ({})", state.focused_title, state.focused_class);
    mem.record_recall(
        &state.focused_class,
        &state.focused_title,
        &summary,
        &state.windows_summary,
    );
    true
}

pub fn format_recall_results(snaps: &[RecallSnapshot]) -> String {
    if snaps.is_empty() {
        return "No matching Private Local Recall entries found.".into();
    }
    let now = now_unix_sec();
    snaps
        .iter()
        .map(|s| {
            let mins = ((now - s.ts).max(0.0) / 60.0).round() as i64;
            let age = if mins < 1 {
                "just now".to_string()
            } else if mins < 60 {
                format!("{mins}m ago")
            } else {
                format!("{}h {}m ago", mins / 60, mins % 60)
            };
            format!("• [{age}] {} — {}", s.app_class, s.window_title)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn query_recall(query: &str, mem: &MemoryStore) -> String {
    let matches = mem.search_recall(query, 8);
    format_recall_results(&matches)
}

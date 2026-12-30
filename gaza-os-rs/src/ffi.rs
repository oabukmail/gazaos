//! C-ABI bridge allowing the native GTK4 / Libadwaita desktop UI to call directly into Rust gaza_ai.

use std::collections::BTreeMap;
use std::env;
use std::ffi::{CStr, CString};
use std::fs;
use std::os::raw::{c_char, c_int, c_void};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use crate::agent::AgentExecutor;
use crate::config::GazaAIConfig;
use crate::json::{self, Value};
use crate::memory::MemoryStore;
use crate::os_controller::OSController;
use crate::vision::{check_ollama_status, launch_ollama_installer, request_agent_stop};
use crate::voice::{normalize_speech, InteractionMode, SpeechEngine};

static VOICE_CHAT_STOP: AtomicBool = AtomicBool::new(false);

fn to_c_string(s: &str) -> *mut c_char {
    CString::new(s.replace('\0', " "))
        .unwrap_or_else(|_| CString::new("").unwrap())
        .into_raw()
}

unsafe fn from_c_str(ptr: *const c_char) -> String {
    if ptr.is_null() {
        return String::new();
    }
    CStr::from_ptr(ptr).to_string_lossy().into_owned()
}

fn welcome_marker() -> PathBuf {
    PathBuf::from(env::var("HOME").unwrap_or_else(|_| "/tmp".into()))
        .join(".config")
        .join("gazaos")
        .join("welcome-autostart-disabled")
}

#[no_mangle]
pub unsafe extern "C" fn gaza_free_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        let _ = CString::from_raw(ptr);
    }
}

#[no_mangle]
pub extern "C" fn gaza_get_config_field(key: *const c_char) -> *mut c_char {
    let k = unsafe { from_c_str(key) };
    let cfg = GazaAIConfig::load(None);
    let val = match k.as_str() {
        "hotword" => cfg.hotword,
        "speech_language" => cfg.speech_language,
        "ai_provider" => cfg.ai_provider,
        "claude_model" => cfg.claude_model,
        "claude_api_key" => cfg.claude_api_key,
        "gemini_model" => cfg.gemini_model,
        "gemini_api_key" => cfg.gemini_api_key,
        "openai_model" => cfg.openai_model,
        "openai_api_key" => cfg.openai_api_key,
        "ollama_model" => cfg.ollama_model,
        "ollama_url" => cfg.ollama_url,
        "silence_timeout" => cfg.conversation_silence_timeout_seconds.to_string(),
        "voice_enabled" => if cfg.voice_enabled { "1" } else { "0" }.into(),
        "continuous_conversation" => if cfg.continuous_conversation { "1" } else { "0" }.into(),
        "tts_enabled" => if cfg.tts_enabled { "1" } else { "0" }.into(),
        "computer_use_enabled" => if cfg.computer_use_enabled { "1" } else { "0" }.into(),
        "learning_enabled" => if cfg.learning_enabled { "1" } else { "0" }.into(),
        "suggestions_enabled" => if cfg.suggestions_enabled { "1" } else { "0" }.into(),
        _ => String::new(),
    };
    to_c_string(&val)
}

#[no_mangle]
pub unsafe extern "C" fn gaza_save_settings(
    hotword: *const c_char,
    silence_timeout: c_int,
    speech_language: *const c_char,
    ai_provider: *const c_char,
    claude_model: *const c_char,
    claude_api_key: *const c_char,
    gemini_model: *const c_char,
    gemini_api_key: *const c_char,
    openai_model: *const c_char,
    openai_api_key: *const c_char,
    ollama_model: *const c_char,
    ollama_url: *const c_char,
    voice_enabled: c_int,
    continuous_conversation: c_int,
    tts_enabled: c_int,
    computer_use_enabled: c_int,
    learning_enabled: c_int,
    suggestions_enabled: c_int,
) -> *mut c_char {
    let mut cfg = GazaAIConfig::load(None);
    let hw = from_c_str(hotword);
    if !hw.trim().is_empty() {
        let _ = cfg.set_hotword(&hw, None);
    }
    let _ = cfg.set_silence_timeout(silence_timeout.clamp(2, 600) as u64, None);
    let lang = from_c_str(speech_language);
    if !lang.trim().is_empty() {
        let _ = cfg.set_language(&lang, None);
    }
    let prov = from_c_str(ai_provider);
    if !prov.trim().is_empty() {
        cfg.ai_provider = prov.trim().to_lowercase();
    }
    let cm = from_c_str(claude_model);
    if !cm.trim().is_empty() {
        cfg.claude_model = cm.trim().to_string();
    }
    cfg.claude_api_key = from_c_str(claude_api_key).trim().to_string();

    let gm = from_c_str(gemini_model);
    if !gm.trim().is_empty() {
        cfg.gemini_model = gm.trim().to_string();
    }
    cfg.gemini_api_key = from_c_str(gemini_api_key).trim().to_string();

    let om = from_c_str(openai_model);
    if !om.trim().is_empty() {
        cfg.openai_model = om.trim().to_string();
    }
    cfg.openai_api_key = from_c_str(openai_api_key).trim().to_string();

    let ol_m = from_c_str(ollama_model);
    if !ol_m.trim().is_empty() {
        cfg.ollama_model = ol_m.trim().to_string();
    }
    let ol_u = from_c_str(ollama_url);
    if !ol_u.trim().is_empty() {
        cfg.ollama_url = ol_u.trim().to_string();
    }

    cfg.voice_enabled = voice_enabled != 0;
    cfg.continuous_conversation = continuous_conversation != 0;
    cfg.tts_enabled = tts_enabled != 0;
    cfg.computer_use_enabled = computer_use_enabled != 0;
    cfg.learning_enabled = learning_enabled != 0;
    cfg.suggestions_enabled = suggestions_enabled != 0;

    // Avoid '&' in toast strings (Pango markup safety)
    let msg = match cfg.save(None) {
        Ok(_) => {
            let _ = Command::new("systemctl")
                .args(["--user", "reload-or-restart", "gaza-ai.service"])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
            "Settings saved and Gaza AI daemon reloaded."
        }
        Err(_) => "Failed to write Gaza AI config file.",
    };
    to_c_string(msg)
}

pub type AgentCallback = extern "C" fn(msg: *const c_char, done: c_int, user_data: *mut c_void);

/// Run a typed user command or multi-step autonomous live-vision task asynchronously on a worker thread.
/// Strict Text-to-Text: typed input NEVER triggers spoken TTS output.
#[no_mangle]
pub unsafe extern "C" fn gaza_run_agent_async(
    text: *const c_char,
    cb: Option<AgentCallback>,
    user_data: *mut c_void,
) {
    let utterance = from_c_str(text);
    let ud_addr = user_data as usize;
    thread::spawn(move || {
        let cfg = GazaAIConfig::load(None);
        let mem = MemoryStore::new(None);
        let mut exec = AgentExecutor::new(cfg, mem, false);
        let res = exec.execute_request(&utterance, |step| {
            if let Some(f) = cb {
                let c_step = to_c_string(step);
                f(c_step, 0, ud_addr as *mut c_void);
                gaza_free_string(c_step);
            }
        });
        if let Some(f) = cb {
            let final_str = format!("[{}] {}", res.action, res.message);
            let c_final = to_c_string(&final_str);
            f(c_final, 1, ud_addr as *mut c_void);
            gaza_free_string(c_final);
        }
    });
}

fn emit_cb(cb: Option<AgentCallback>, msg: &str, done: c_int, ud_addr: usize) {
    if let Some(f) = cb {
        let c_msg = to_c_string(msg);
        f(c_msg, done, ud_addr as *mut c_void);
        unsafe { gaza_free_string(c_msg) };
    }
}

fn is_voice_stop_phrase(text: &str) -> bool {
    let norm = normalize_speech(text);
    matches!(
        norm.as_str(),
        "goodbye"
            | "bye"
            | "bye gaza"
            | "stop listening"
            | "go to sleep"
            | "end conversation"
            | "مع السلامه"
            | "توقف عن الاستماع"
            | "كفي"
    )
}

/// Start an interactive Speech-to-Speech voice conversation directly from the Gaza AI Settings console:
/// records via mic with VAD -> transcribes (Whisper / Gemini / OpenAI gpt-transcribe) -> executes with
/// full conversational memory & live screen control -> responds in speech (Gemini 3.8 Neural TTS / espeak-ng).
/// Stays in continuous conversation until silent for `conversation_silence_timeout_seconds`, goodbye, or Stop.
#[no_mangle]
pub unsafe extern "C" fn gaza_start_voice_chat_async(
    cb: Option<AgentCallback>,
    user_data: *mut c_void,
) {
    VOICE_CHAT_STOP.store(false, Ordering::Relaxed);
    let ud_addr = user_data as usize;
    thread::spawn(move || {
        let mut turns = 0usize;
        while !VOICE_CHAT_STOP.load(Ordering::Relaxed) {
            let cfg = GazaAIConfig::load(None);
            let speech = SpeechEngine::new(cfg.clone());
            let wait_sec = cfg.conversation_silence_timeout_seconds.clamp(3, 60);
            emit_cb(
                cb,
                &format!("Listening... speak now (Speech-to-Speech, {wait_sec}s timeout)"),
                0,
                ud_addr,
            );
            let heard = speech.listen_utterance_vad(wait_sec, 12, || {
                VOICE_CHAT_STOP.load(Ordering::Relaxed)
            });
            if VOICE_CHAT_STOP.load(Ordering::Relaxed) {
                emit_cb(cb, "Voice chat stopped.", 1, ud_addr);
                return;
            }
            if heard.trim().is_empty() {
                let end_msg = if turns == 0 {
                    "No speech detected. Check your microphone input or configure Gemini/OpenAI API key or local Whisper."
                        .to_string()
                } else {
                    format!(
                        "Voice chat paused after {wait_sec}s of silence. Click Talk anytime to continue."
                    )
                };
                emit_cb(cb, &end_msg, 1, ud_addr);
                return;
            }

            if is_voice_stop_phrase(&heard) {
                let bye = "Ending voice conversation. Click Talk or say Hey Gaza anytime.";
                emit_cb(cb, bye, 0, ud_addr);
                speech.speak_for_mode(bye, InteractionMode::Speech);
                emit_cb(cb, bye, 1, ud_addr);
                return;
            }

            turns += 1;
            emit_cb(cb, &format!("Heard: \"{heard}\" — working..."), 0, ud_addr);
            let mem = MemoryStore::new(None);
            let mut exec = AgentExecutor::new(cfg.clone(), mem, false);
            let res = exec.execute_request(&heard, |step| {
                emit_cb(cb, step, 0, ud_addr);
            });

            if VOICE_CHAT_STOP.load(Ordering::Relaxed) {
                emit_cb(cb, "Voice chat stopped.", 1, ud_addr);
                return;
            }

            // done=2 tells GTK4 to refresh Conversation History live while keeping Talk active
            let speaking_status = format!("[voice] {} (Speaking...)", res.message);
            emit_cb(cb, &speaking_status, 2, ud_addr);
            speech.speak_for_mode(&res.message, InteractionMode::Speech);

            if !cfg.continuous_conversation || VOICE_CHAT_STOP.load(Ordering::Relaxed) {
                let final_str = format!("[voice] {}", res.message);
                emit_cb(cb, &final_str, 1, ud_addr);
                return;
            }
        }
        emit_cb(cb, "Voice chat stopped.", 1, ud_addr);
    });
}

#[no_mangle]
pub extern "C" fn gaza_stop_agent() {
    VOICE_CHAT_STOP.store(true, Ordering::Relaxed);
    request_agent_stop();
}

#[no_mangle]
pub extern "C" fn gaza_clear_chat() {
    MemoryStore::new(None).clear_conversation();
}

#[no_mangle]
pub extern "C" fn gaza_get_chat_history() -> *mut c_char {
    let mem = MemoryStore::new(None);
    let turns = mem.recent_conversation_turns(8);
    if turns.is_empty() {
        return to_c_string("Ready. Ask Gaza AI anything — it remembers your conversation across turns.");
    }
    let mut lines = Vec::new();
    for (u, a) in turns {
        // Strip internal [Actions: ...] suffix for clean display in UI
        let clean_a = a.split(" [Actions:").next().unwrap_or(&a).trim();
        lines.push(format!("You: {u}\nGaza AI: {clean_a}"));
    }
    to_c_string(&lines.join("\n\n"))
}

#[no_mangle]
pub unsafe extern "C" fn gaza_get_ollama_status(
    ollama_url: *const c_char,
    ollama_model: *const c_char,
) -> *mut c_char {
    let url = from_c_str(ollama_url);
    let model = from_c_str(ollama_model);
    let cfg = GazaAIConfig::load(None);
    let eff_url = if url.trim().is_empty() { cfg.ollama_url } else { url };
    let eff_model = if model.trim().is_empty() { cfg.ollama_model } else { model };
    let (_, status) = check_ollama_status(&eff_url, &eff_model);
    to_c_string(&status)
}

#[no_mangle]
pub unsafe extern "C" fn gaza_install_ollama_and_pull(ollama_model: *const c_char) -> *mut c_char {
    let model = from_c_str(ollama_model);
    let msg = launch_ollama_installer(&model);
    to_c_string(&msg)
}

#[no_mangle]
pub extern "C" fn gaza_get_knowledge_summary() -> *mut c_char {
    let mem = MemoryStore::new(None);
    let facts = mem.list_facts(15);
    if facts.is_empty() {
        return to_c_string(
            "No knowledge learned yet.\nUse GazaOS normally or say \"Hey Gaza, remember ...\" to build your personal knowledge.",
        );
    }
    let lines: Vec<String> = facts
        .into_iter()
        .map(|f| format!("• {} ({})", f.value, f.source))
        .collect();
    to_c_string(&lines.join("\n"))
}

#[no_mangle]
pub extern "C" fn gaza_clear_memory() {
    MemoryStore::new(None).clear_all();
}

#[no_mangle]
pub extern "C" fn gaza_get_os_pretty_name() -> *mut c_char {
    if let Ok(txt) = fs::read_to_string("/etc/os-release") {
        for line in txt.lines() {
            if let Some(rest) = line.strip_prefix("PRETTY_NAME=") {
                return to_c_string(rest.trim().trim_matches('"'));
            }
        }
    }
    to_c_string("GazaOS 26.04 LTS (Olive)")
}

#[no_mangle]
pub extern "C" fn gaza_is_live_session() -> c_int {
    if Path::new("/cdrom/casper/filesystem.squashfs").exists()
        || Path::new("/usr/bin/calamares").exists()
    {
        1
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn gaza_get_welcome_autostart() -> c_int {
    if welcome_marker().exists() { 0 } else { 1 }
}

#[no_mangle]
pub extern "C" fn gaza_set_welcome_autostart(enabled: c_int) {
    let m = welcome_marker();
    if enabled != 0 {
        let _ = fs::remove_file(&m);
    } else {
        if let Some(p) = m.parent() {
            let _ = fs::create_dir_all(p);
        }
        let _ = fs::write(&m, "disabled\n");
    }
}

#[no_mangle]
pub extern "C" fn gaza_set_theme(dark: c_int) {
    let mut ctrl = OSController::new(GazaAIConfig::load(None), None, None, false);
    let mut p = BTreeMap::new();
    p.insert(
        "mode".into(),
        Value::String(if dark != 0 { "dark" } else { "light" }.into()),
    );
    ctrl.execute("set_theme", &p, true);
}

#[no_mangle]
pub unsafe extern "C" fn gaza_spawn_app(cmd: *const c_char) {
    let bin = from_c_str(cmd);
    if !bin.trim().is_empty() {
        let _ = Command::new(bin.trim())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}

#[no_mangle]
pub unsafe extern "C" fn gaza_handle_popup_outcome(
    payload_json: *const c_char,
    outcome: *const c_char,
) {
    let raw = from_c_str(payload_json);
    let out = from_c_str(outcome);
    let Ok(payload) = json::parse(&raw) else { return };
    let rule_id = payload.get("rule_id").and_then(Value::as_str).unwrap_or("");
    let mem = MemoryStore::new(None);
    if !rule_id.is_empty() {
        mem.record_suggestion_feedback(rule_id, &out, None);
    }
    if out == "accepted" {
        let action = payload.get("action").and_then(Value::as_str).unwrap_or("reply");
        let params = payload
            .get("params")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let cfg = GazaAIConfig::load(None);
        let mut ctrl = OSController::new(cfg, Some(mem), None, false);
        ctrl.execute(action, &params, true);
    }
}

// =========================================================================
// GAZAOS EXCLUSIVE OS SUPERPOWERS FFI (Settings Tab + Floating HUD)
// =========================================================================

#[no_mangle]
pub unsafe extern "C" fn gaza_activate_smart_mode(mode: *const c_char) -> *mut c_char {
    let m = from_c_str(mode);
    let mut cfg = GazaAIConfig::load(None);
    let mem = MemoryStore::new(None);
    let msg = crate::features::activate_smart_mode(&m, &mut cfg, None, Some(&mem), false);
    to_c_string(&msg)
}

#[no_mangle]
pub extern "C" fn gaza_run_os_doctor() -> *mut c_char {
    let report = crate::features::run_os_doctor();
    to_c_string(&report.summary_text)
}

#[no_mangle]
pub extern "C" fn gaza_auto_heal() -> *mut c_char {
    let msg = crate::features::auto_heal_system(false);
    to_c_string(&msg)
}

#[no_mangle]
pub extern "C" fn gaza_get_privacy_shield() -> c_int {
    if GazaAIConfig::load(None).privacy_shield_active { 1 } else { 0 }
}

#[no_mangle]
pub extern "C" fn gaza_set_privacy_shield(enable: c_int) -> *mut c_char {
    let mut cfg = GazaAIConfig::load(None);
    let msg = crate::features::set_privacy_shield(enable != 0, &mut cfg, None, false);
    to_c_string(&msg)
}

#[no_mangle]
pub extern "C" fn gaza_is_subtitles_running() -> c_int {
    if crate::features::is_live_subtitles_running() { 1 } else { 0 }
}

#[no_mangle]
pub unsafe extern "C" fn gaza_toggle_live_subtitles(lang: *const c_char) -> *mut c_char {
    let l = from_c_str(lang);
    let opt = if l.trim().is_empty() { None } else { Some(l.trim()) };
    if let Some(code) = opt {
        let mut cfg = GazaAIConfig::load(None);
        cfg.live_subtitles_target_lang = code.to_lowercase();
        let _ = cfg.save(None);
    }
    let msg = crate::features::toggle_live_subtitles(opt);
    to_c_string(&msg)
}

#[no_mangle]
pub unsafe extern "C" fn gaza_translate_screen_async(
    cb: Option<AgentCallback>,
    user_data: *mut c_void,
) {
    let ud_addr = user_data as usize;
    thread::spawn(move || {
        emit_cb(cb, "Capturing live screen & translating...", 0, ud_addr);
        let cfg = GazaAIConfig::load(None);
        let msg = crate::features::translate_screen_now(&cfg, None);
        emit_cb(cb, &format!("[translate] {msg}"), 1, ud_addr);
    });
}

#[no_mangle]
pub extern "C" fn gaza_is_teaching_skill() -> c_int {
    if crate::features::is_teaching_skill() { 1 } else { 0 }
}

#[no_mangle]
pub unsafe extern "C" fn gaza_teach_skill_toggle(name: *const c_char) -> *mut c_char {
    let mem = MemoryStore::new(None);
    let msg = if crate::features::is_teaching_skill() {
        crate::features::stop_teach_skill(&mem)
    } else {
        let n = from_c_str(name);
        crate::features::start_teach_skill(&n)
    };
    to_c_string(&msg)
}

#[no_mangle]
pub extern "C" fn gaza_list_skills() -> *mut c_char {
    let mem = MemoryStore::new(None);
    to_c_string(&crate::features::list_skills_summary(&mem))
}

#[no_mangle]
pub unsafe extern "C" fn gaza_run_skill_async(
    name: *const c_char,
    cb: Option<AgentCallback>,
    user_data: *mut c_void,
) {
    let skill_name = from_c_str(name);
    let ud_addr = user_data as usize;
    thread::spawn(move || {
        let cfg = GazaAIConfig::load(None);
        let mem = MemoryStore::new(None);
        let (_, msg) = crate::features::run_learned_skill(&skill_name, &cfg, &mem, false, |s| {
            emit_cb(cb, s, 0, ud_addr);
        });
        emit_cb(cb, &format!("[skill] {msg}"), 1, ud_addr);
    });
}

#[no_mangle]
pub unsafe extern "C" fn gaza_semantic_search(query: *const c_char) -> *mut c_char {
    let q = from_c_str(query);
    let mem = MemoryStore::new(None);
    let hits = crate::features::search_files_semantic(&q, None, &mem);
    if hits.is_empty() {
        return to_c_string(&format!("No local files matched '{q}'."));
    }
    let out = hits
        .into_iter()
        .map(|f| format!("• [{}] {} — {}", f.category, f.filename, f.path))
        .collect::<Vec<_>>()
        .join("\n");
    to_c_string(&out)
}

#[no_mangle]
pub extern "C" fn gaza_organize_downloads() -> *mut c_char {
    to_c_string(&crate::features::organize_downloads(None, false))
}

#[no_mangle]
pub extern "C" fn gaza_analyze_clipboard() -> *mut c_char {
    let cfg = GazaAIConfig::load(None);
    let mem = MemoryStore::new(None);
    to_c_string(&crate::features::analyze_clipboard(&cfg, &mem, None))
}

#[no_mangle]
pub unsafe extern "C" fn gaza_query_recall(query: *const c_char) -> *mut c_char {
    let q = from_c_str(query);
    let mem = MemoryStore::new(None);
    to_c_string(&crate::features::query_recall(&q, &mem))
}

#[no_mangle]
pub extern "C" fn gaza_clear_recall() {
    MemoryStore::new(None).clear_recall();
}

#[no_mangle]
pub extern "C" fn gaza_get_recall_enabled() -> c_int {
    if GazaAIConfig::load(None).recall_enabled { 1 } else { 0 }
}

#[no_mangle]
pub extern "C" fn gaza_set_recall_enabled(enabled: c_int) {
    let mut cfg = GazaAIConfig::load(None);
    cfg.recall_enabled = enabled != 0;
    let _ = cfg.save(None);
}


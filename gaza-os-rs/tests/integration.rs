//! Integration tests for GazaOS Rust AI: continuous conversation (10s configurable silence timeout),
//! all-languages support (Arabic/English/etc.), Claude Messages API, OS control, habits & popups.

use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use gaza_ai::brain::GazaAIBrain;
use gaza_ai::config::GazaAIConfig;
use gaza_ai::daemon::{ConversationState, GazaAIDaemon};
use gaza_ai::json::Value;
use gaza_ai::memory::MemoryStore;
use gaza_ai::os_controller::{is_dangerous_command, OSController};
use gaza_ai::proactive::ProactiveEngine;
use gaza_ai::voice::{detect_tts_lang, HotwordDetector};

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("gaza-ai-test-{tag}-{nanos}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn test_default_hotword_hey_gaza_and_custom_change() {
    let dir = temp_dir("hotword");
    let mut cfg = GazaAIConfig::load(Some(&dir));
    assert_eq!(cfg.hotword, "hey gaza");
    assert_eq!(cfg.conversation_silence_timeout_seconds, 10);
    assert_eq!(cfg.speech_language, "auto");

    let det = HotwordDetector::new(cfg.clone());
    let m = det.detect("Hey Gaza, open Firefox please");
    assert!(m.matched);
    assert_eq!(m.remainder_command, "open firefox please");

    assert!(!det.detect("the weather is sunny today").matched);
    let fuzzy = det.detect("hey gassa switch to dark mode");
    assert!(fuzzy.matched);
    assert!(fuzzy.remainder_command.contains("dark mode"));

    let updated = cfg.set_hotword("Hey Olive", Some(&dir)).unwrap();
    assert_eq!(updated, "hey olive");

    let reloaded = GazaAIConfig::load(Some(&dir));
    assert_eq!(reloaded.hotword, "hey olive");
    let det2 = HotwordDetector::new(reloaded);
    assert!(!det2.detect("hey gaza open terminal").matched);
    let m2 = det2.detect("Hey Olive, set volume to 55");
    assert!(m2.matched);
    assert_eq!(m2.remainder_command, "set volume to 55");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_continuous_conversation_and_configurable_10s_silence_timeout() {
    let dir = temp_dir("continuous");
    let db = dir.join("memory.db");
    let mut cfg = GazaAIConfig::load(Some(&dir));
    cfg.ai_provider = "builtin".into();
    cfg.save(Some(&dir)).unwrap();

    let mut daemon = GazaAIDaemon::new(Some(dir.clone()), Some(db), true);
    assert_eq!(daemon.conversation_state, ConversationState::Idle);

    // Before wake word: plain speech is ignored
    assert!(daemon.process_audio_chunk("open firefox", 100.0).is_none());

    // t=100: Wake with hotword -> enters Active continuous conversation
    let r1 = daemon
        .process_audio_chunk("Hey Gaza, open firefox", 100.0)
        .expect("wake should trigger");
    assert!(r1.ok);
    assert_eq!(r1.action, "open_app");
    assert_eq!(daemon.conversation_state, ConversationState::Active);

    // t=105 (5s later < 10s default): follow-up WITHOUT hotword succeeds!
    let r2 = daemon
        .process_audio_chunk("switch to dark mode", 105.0)
        .expect("follow-up without hotword should execute");
    assert!(r2.ok);
    assert_eq!(r2.action, "set_theme");
    assert_eq!(daemon.conversation_history.len(), 2);

    // t=112 (7s since t=105 < 10s): another follow-up WITHOUT hotword succeeds & resets timer!
    let r3 = daemon
        .process_audio_chunk("set volume to 60", 112.0)
        .expect("second follow-up should execute");
    assert!(r3.ok);
    assert_eq!(r3.action, "set_volume");

    // t=123 (11s silence since t=112 >= 10s timeout): conversation expired -> hotword required again!
    assert!(daemon.process_audio_chunk("open terminal", 123.0).is_none());
    assert_eq!(daemon.conversation_state, ConversationState::Idle);
    assert!(daemon.conversation_history.is_empty());

    // t=124: Wake again and change silence timeout to 20s by voice!
    let r4 = daemon
        .process_audio_chunk("Hey Gaza, set silence timeout to 20 seconds", 124.0)
        .expect("should re-wake and update silence timeout");
    assert!(r4.ok);
    assert_eq!(r4.action, "set_silence_timeout");
    assert_eq!(daemon.config.conversation_silence_timeout_seconds, 20);
    assert_eq!(GazaAIConfig::load(Some(&dir)).conversation_silence_timeout_seconds, 20);

    // t=139 (15s later < new 20s timeout): STILL active without hotword!
    let r5 = daemon
        .process_audio_chunk("mute", 139.0)
        .expect("should remain active at 15s with 20s timeout");
    assert!(r5.ok);
    assert_eq!(r5.action, "set_volume");

    // Saying goodbye immediately ends continuous conversation back to Idle
    let r6 = daemon
        .process_audio_chunk("goodbye", 142.0)
        .expect("goodbye should end session");
    assert_eq!(r6.action, "end_conversation");
    assert_eq!(daemon.conversation_state, ConversationState::Idle);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_multilingual_arabic_and_all_languages_support() {
    let dir = temp_dir("multilang");
    let db = dir.join("memory.db");
    let mut cfg = GazaAIConfig::load(Some(&dir));
    cfg.ai_provider = "builtin".into();
    cfg.save(Some(&dir)).unwrap();

    let mut daemon = GazaAIDaemon::new(Some(dir.clone()), Some(db), true);

    // Wake in Arabic with diacritics and open Firefox
    let r1 = daemon
        .process_audio_chunk("يا غَزَّة افتح فايرفوكس", 200.0)
        .expect("Arabic hotword should wake Gaza AI");
    assert!(r1.ok);
    assert_eq!(r1.action, "open_app");
    assert_eq!(daemon.conversation_state, ConversationState::Active);

    // Follow-up in Arabic WITHOUT hotword (within 10s silence window)
    let r2 = daemon
        .process_audio_chunk("الوضع الليلي", 204.0)
        .expect("Arabic follow-up should switch to dark mode");
    assert!(r2.ok);
    assert_eq!(r2.action, "set_theme");

    // Switch mid-conversation to Spanish without hotword
    let r3 = daemon
        .process_audio_chunk("modo claro", 208.0)
        .expect("Spanish follow-up should switch to light mode");
    assert!(r3.ok);
    assert_eq!(r3.action, "set_theme");

    // End conversation in Arabic
    let r4 = daemon
        .process_audio_chunk("مع السلامة", 211.0)
        .expect("Arabic goodbye should end conversation");
    assert_eq!(r4.action, "end_conversation");
    assert_eq!(daemon.conversation_state, ConversationState::Idle);

    // Script-aware TTS language auto-detection
    assert_eq!(detect_tts_lang("مرحبا بك في نظام غزة", "auto"), "ar");
    assert_eq!(detect_tts_lang("こんにちは", "auto"), "ja");
    assert_eq!(detect_tts_lang("Привет", "auto"), "ru");
    assert_eq!(detect_tts_lang("Hello GazaOS", "auto"), "en");
    assert_eq!(detect_tts_lang("Hello", "fr"), "fr");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_latest_dec2026_models_claude_5_6_thinking_and_provider_switch() {
    let dir = temp_dir("claude56");
    let db = dir.join("memory.db");
    let mut cfg = GazaAIConfig::load(Some(&dir));

    // Verify latest Dec 2026 default model IDs
    assert_eq!(cfg.claude_model, "claude-sonnet-5-6");
    assert_eq!(cfg.claude_api_version, "2026-10-21");
    assert_eq!(cfg.gemini_model, "gemini-helium");
    assert_eq!(cfg.openai_model, "gpt-6.2-sol");
    assert_eq!(cfg.ollama_model, "gemma4:e4b");

    // Verify retired model auto-migration on reload
    cfg.claude_model = "claude-sonnet-4-5".into();
    cfg.save(Some(&dir)).unwrap();
    let migrated = GazaAIConfig::load(Some(&dir));
    assert_eq!(migrated.claude_model, "claude-sonnet-5-6");

    let mut cfg = migrated;
    cfg.ai_provider = "claude".into();

    let mem = MemoryStore::new(Some(db));
    mem.set_fact("workspace", "Main repo is ~/dev/gazaos", "user", 1.0);

    let brain = GazaAIBrain::new(cfg.clone(), Some(mem.clone()));
    let history = vec![
        ("open firefox".to_string(), "Opening firefox.".to_string()),
    ];
    let payload = brain.build_claude_payload("Now switch to dark mode", &history);
    assert_eq!(
        payload.get("model").and_then(Value::as_str),
        Some("claude-sonnet-5-6")
    );
    let sys = payload.get("system").and_then(Value::as_str).unwrap();
    assert!(sys.contains("Main repo is ~/dev/gazaos"));
    assert!(sys.contains("ANY human language"));
    // History (2 messages) + current user turn (1) = 3 messages
    assert_eq!(payload.get("messages").and_then(Value::as_array).unwrap().len(), 3);

    // Claude 5.6 may emit an adaptive thinking block before the JSON text block
    let mock_claude_resp = r#"{
        "id": "msg_01XYZ",
        "type": "message",
        "role": "assistant",
        "model": "claude-sonnet-5-6",
        "content": [
            {
                "type": "thinking",
                "thinking": "The user wants dark mode enabled."
            },
            {
                "type": "text",
                "text": "{\"action\": \"set_theme\", \"params\": {\"mode\": \"dark\"}}"
            }
        ]
    }"#;
    let parsed = brain
        .parse_claude_response(mock_claude_resp)
        .expect("Claude 5.6 response with thinking block should parse");
    assert_eq!(parsed.source, "claude");
    assert_eq!(parsed.action, "set_theme");
    assert_eq!(parsed.params.get("mode").and_then(Value::as_str), Some("dark"));

    let mut ctrl = OSController::new(cfg, Some(mem), Some(dir.clone()), true);
    for (phrase, expected_provider) in [
        ("switch to claude", "claude"),
        ("switch to gemini", "gemini"),
        ("switch to openai", "openai"),
        ("switch to ollama", "ollama"),
    ] {
        let intent = brain.parse(phrase);
        assert_eq!(intent.action, "set_provider");
        let res = ctrl.execute(&intent.action, &intent.params, true);
        assert!(res.ok, "Failed switching provider with '{phrase}': {}", res.message);
        assert_eq!(GazaAIConfig::load(Some(&dir)).ai_provider, expected_provider);
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_full_os_control_knowledge_and_destructive_confirmation() {
    let dir = temp_dir("ctrl");
    let db = dir.join("memory.db");
    let mut cfg = GazaAIConfig::load(Some(&dir));
    cfg.ai_provider = "builtin".into();
    cfg.save(Some(&dir)).unwrap();

    let mem = MemoryStore::new(Some(db.clone()));
    let brain = GazaAIBrain::new(cfg.clone(), Some(mem.clone()));
    let mut ctrl = OSController::new(cfg, Some(mem), Some(dir.clone()), true);

    let cases = [
        ("open firefox", "open_app"),
        ("close firefox", "close_app"),
        ("open youtube.com on the browser", "open_url"),
        ("open youtube", "open_url"),
        ("what time is it", "tell_time"),
        ("set volume to 70", "set_volume"),
        ("mute", "set_volume"),
        ("switch to dark mode", "set_theme"),
        ("turn off wifi", "set_wifi"),
        ("turn on bluetooth", "set_bluetooth"),
        ("lower brightness", "set_brightness"),
        ("take a screenshot", "take_screenshot"),
        ("lock the screen", "lock_screen"),
        ("next track", "media_control"),
        ("system status", "system_status"),
        ("search web for ubuntu 26.04", "web_search"),
    ];
    for (text, expected) in cases {
        let intent = brain.parse(text);
        assert_eq!(intent.action, expected, "Failed parsing: {text}");
        let res = ctrl.execute(&intent.action, &intent.params, false);
        assert!(res.ok, "Failed executing {text}: {}", res.message);
    }

    // Verify clean URL extraction when user includes filler phrases like "on the browser"
    let yt_url = brain.parse("open youtube.com on the browser");
    assert_eq!(
        yt_url.params.get("url").and_then(Value::as_str),
        Some("https://youtube.com")
    );
    let yt_name = brain.parse("open youtube");
    assert_eq!(
        yt_name.params.get("url").and_then(Value::as_str),
        Some("https://www.youtube.com")
    );

    let i1 = brain.parse("remember that my coding workspace is in ~/dev/gazaos");
    assert_eq!(i1.action, "remember_fact");
    assert!(ctrl.execute(&i1.action, &i1.params, false).ok);

    let i2 = brain.parse("what do you remember about coding workspace");
    assert_eq!(i2.action, "recall_facts");
    let r2 = ctrl.execute(&i2.action, &i2.params, false);
    assert!(r2.ok);
    assert!(r2.message.to_lowercase().contains("gazaos"));

    assert!(is_dangerous_command("rm -rf /tmp/foo"));
    assert!(!is_dangerous_command("ls -la"));

    let mut daemon = GazaAIDaemon::new(Some(dir.clone()), Some(db), true);
    let r_shut = daemon.handle_utterance("shutdown the computer", false);
    assert!(!r_shut.ok);
    assert!(r_shut.needs_confirmation);

    let r_conf = daemon.handle_utterance("confirm", false);
    assert!(r_conf.ok);
    assert_eq!(r_conf.action, "power_action");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_behavior_learning_knowledge_synthesis_and_proactive_popups() {
    let dir = temp_dir("learn");
    let db = dir.join("memory.db");
    let cfg = GazaAIConfig::load(Some(&dir));
    let mem = MemoryStore::new(Some(db));

    let base_ts = 1_797_843_900.0;
    for day in 0..4u32 {
        let t_code = base_ts + (day as f64) * 86400.0;
        let t_term = t_code + 180.0;
        mem.record_event_at("action:open_app", "vs code", "{}", t_code, 9, day);
        mem.record_event_at("action:open_app", "terminal", "{}", t_term, 9, day);
    }

    let time_habits = mem.learn_time_habits(3);
    assert!(time_habits.iter().any(|h| h.target == "vs code" && h.hour == 9));

    let pairs = mem.learn_cooccurrence_habits(15, 3);
    assert!(pairs.iter().any(|h| h.trigger_app == "vs code" && h.follow_app == "terminal"));

    let added = mem.synthesize_knowledge(3);
    assert!(added >= 2);
    assert!(mem.list_facts(20).iter().any(|f| f.source == "learned"));

    let engine = ProactiveEngine::new(cfg, mem.clone());
    let friday_ts = base_ts + 4.0 * 86400.0 + 300.0;

    let morning = engine.generate_suggestions(Some(friday_ts), Some(9), Some(4), &[], None, None, None);
    assert!(morning.iter().any(|s| s.action == "open_app" && s.params.get("app").and_then(Value::as_str) == Some("vs code")));

    let active = vec!["vs code".to_string()];
    let paired = engine.generate_suggestions(Some(friday_ts), Some(9), Some(4), &active, Some("vs code"), None, None);
    assert!(paired.iter().any(|s| s.params.get("app").and_then(Value::as_str) == Some("terminal")));

    assert!(engine.generate_suggestions(Some(friday_ts), Some(2), Some(4), &[], None, Some(15), None).is_empty());

    let bat = engine.generate_suggestions(Some(friday_ts), Some(14), Some(4), &[], None, Some(15), None);
    let bat_rule = bat.iter().find(|s| s.rule_id == "ctx:low_battery_dim").expect("expected battery suggestion");
    mem.record_suggestion_feedback(&bat_rule.rule_id, "muted", Some(friday_ts));
    let after_mute = engine.generate_suggestions(Some(friday_ts), Some(14), Some(4), &[], None, Some(15), None);
    assert!(!after_mute.iter().any(|s| s.rule_id == "ctx:low_battery_dim"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_conversational_folder_create_and_rename_follow_up() {
    let dir = temp_dir("conv_folder");
    let db = dir.join("memory.db");
    let mut cfg = GazaAIConfig::load(Some(&dir));
    cfg.ai_provider = "builtin".into();
    cfg.save(Some(&dir)).unwrap();

    let mem = MemoryStore::new(Some(db));
    let mut exec = gaza_ai::agent::AgentExecutor::new(cfg, mem.clone(), false);

    // Turn 1: "create a folder named <dir>/Test1"
    let test1 = dir.join("Test1");
    let r1 = exec.execute_request(
        &format!("create a folder named {}", test1.display()),
        |_| {},
    );
    assert!(r1.ok, "create_folder failed: {}", r1.message);
    assert_eq!(r1.action, "create_folder");
    assert!(test1.is_dir(), "Test1 should exist on disk");

    // Turn 2: "rename that folder to Test5" (conversational pronoun resolution via SQLite memory!)
    let r2 = exec.execute_request("rename that folder to Test5", |_| {});
    assert!(r2.ok, "rename_path failed: {}", r2.message);
    assert_eq!(r2.action, "rename_path");
    let test5 = dir.join("Test5");
    assert!(!test1.exists(), "Test1 should no longer exist");
    assert!(test5.is_dir(), "Test5 should exist on disk");

    // Turn 3: "rename it to Test9" (chained conversational follow-up!)
    let r3 = exec.execute_request("rename it to Test9", |_| {});
    assert!(r3.ok, "second rename failed: {}", r3.message);
    let test9 = dir.join("Test9");
    assert!(test9.is_dir(), "Test9 should exist on disk");

    // Verify persistent conversation turns stored in SQLite
    let turns = mem.recent_conversation_turns(10);
    assert_eq!(turns.len(), 3);

    // Verify location-before-name phrasing parses cleanly offline
    let brain = GazaAIBrain::new(GazaAIConfig::load(Some(&dir)), Some(mem.clone()));
    let loc_intent = brain.parse("create a folder in home named Test1");
    assert_eq!(loc_intent.action, "create_folder");
    assert_eq!(loc_intent.params.get("name").and_then(Value::as_str), Some("Test1"));
    assert_eq!(loc_intent.params.get("location").and_then(Value::as_str), Some("home"));

    // Verify run_shell mkdir synchronizes session_context.last_folder for conversational follow-up rename
    let shell_folder = dir.join("ShellFolder");
    let mut shell_params = std::collections::BTreeMap::new();
    shell_params.insert(
        "command".into(),
        Value::String(format!("mkdir -p {}", shell_folder.display())),
    );
    let shell_out = exec.execute_agent_tool("run_shell", &shell_params, None);
    assert!(shell_folder.is_dir(), "ShellFolder should exist on disk: {shell_out}");
    assert_eq!(
        mem.get_context("last_folder").as_deref(),
        Some(shell_folder.to_string_lossy().as_ref()),
        "run_shell mkdir should update session_context.last_folder"
    );

    let r_shell_rename = exec.execute_request("rename that folder to RenamedFolder", |_| {});
    assert!(r_shell_rename.ok, "follow-up rename after shell mkdir failed: {}", r_shell_rename.message);
    assert!(dir.join("RenamedFolder").is_dir(), "RenamedFolder should exist on disk");
    assert!(!shell_folder.exists(), "ShellFolder should have been renamed");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_multimodal_vision_payloads_human_input_and_agent_routing() {
    use gaza_ai::agent::{is_fast_direct_intent, scale_image_to_screen, AgentExecutor};
    use gaza_ai::brain::AgentMessage;
    use gaza_ai::input::{ascii_char_to_key, key_name_to_code, normalize_abs};
    use gaza_ai::vision::{base64_encode, CapturedFrame, DesktopState};
    use std::collections::BTreeMap;

    assert_eq!(base64_encode(b"GazaOS"), "R2F6YU9T");

    // Coordinate normalization (0..32767) & scaling between resized vision JPEG and real monitor
    assert_eq!(normalize_abs(960, 540, 1920, 1080), (16384, 16384));
    assert_eq!(key_name_to_code("ctrl"), Some(29));
    assert_eq!(key_name_to_code("enter"), Some(28));
    assert_eq!(key_name_to_code("super"), Some(125));
    assert_eq!(ascii_char_to_key('A'), Some((30, true)));
    assert_eq!(ascii_char_to_key('a'), Some((30, false)));

    let frame = CapturedFrame {
        image_base64: base64_encode(b"fakejpeg"),
        mime_type: "image/jpeg".into(),
        image_width: 1280,
        image_height: 720,
        desktop: DesktopState {
            screen_width: 1920,
            screen_height: 1080,
            cursor_x: 640,
            cursor_y: 360,
            focused_title: "Blender".into(),
            focused_class: "blender".into(),
            windows_summary: "- blender: \"Blender\" (0,0 1920x1080) [FOCUSED]".into(),
        },
    };
    assert_eq!(scale_image_to_screen(640, 360, Some(&frame)), (960, 540, 1920, 1080));

    // Verify fast-path vs conversational/autonomous LLM routing:
    // Pure context-free hardware/system toggles take the fast path, while folder/file/pronoun
    // and complex GUI requests always route to the conversational LLM when configured.
    assert!(is_fast_direct_intent("set volume to 60").is_some());
    assert!(is_fast_direct_intent("switch to dark mode").is_some());
    assert!(is_fast_direct_intent("create a folder named Test1").is_none());
    assert!(is_fast_direct_intent("rename that folder to Test5").is_none());
    assert!(is_fast_direct_intent("search for google chrome and install it").is_none());
    assert!(is_fast_direct_intent("open blender and create a 3D house").is_none());
    assert!(is_fast_direct_intent("click the download button").is_none());

    // Verify multimodal payloads across all 4 providers
    let dir = temp_dir("vision_api");
    let db = dir.join("memory.db");
    let cfg = GazaAIConfig::load(Some(&dir));
    let mem = MemoryStore::new(Some(db));
    let brain = GazaAIBrain::new(cfg.clone(), Some(mem.clone()));
    let msgs = vec![AgentMessage {
        role: "user".into(),
        text: "What is on screen?".into(),
        frame: Some(frame.clone()),
    }];

    let claude_p = brain.build_claude_vision_payload("sys", &msgs);
    assert!(claude_p.to_json_string().contains("\"type\":\"image\""));

    let gemini_p = brain.build_gemini_native_payload("sys", &msgs);
    assert!(gemini_p.to_json_string().contains("\"inlineData\""));
    let mock_gemini = r#"{
        "candidates": [{
            "content": {
                "parts": [
                    {"thought": true, "text": "thinking..."},
                    {"text": "{\"thought\": \"Clicking Blender viewport\", \"action\": \"mouse_click\", \"params\": {\"x\": 640, \"y\": 360, \"button\": \"left\"}}"}
                ]
            }
        }]
    }"#;
    let parsed_g = brain.parse_gemini_native_response(mock_gemini).expect("Gemini native response should parse");
    assert_eq!(parsed_g.action, "mouse_click");
    assert_eq!(parsed_g.params.get("_thought").and_then(Value::as_str), Some("Clicking Blender viewport"));

    let openai_p = brain.build_openai_vision_payload("gpt-6.2-sol", "sys", &msgs);
    assert!(openai_p.to_json_string().contains("data:image/jpeg;base64,"));

    let ollama_p = brain.build_ollama_vision_payload("sys", &msgs);
    let ollama_str = ollama_p.to_json_string();
    assert!(ollama_str.contains("\"think\":false"));
    assert!(ollama_str.contains("\"images\""));

    // Verify dry-run execution of live human GUI & safety-gated shell tools
    let mut exec = AgentExecutor::new(cfg, mem, true);
    let mut click_p = BTreeMap::new();
    click_p.insert("x".into(), Value::Number(640.0));
    click_p.insert("y".into(), Value::Number(360.0));
    let click_out = exec.execute_agent_tool("mouse_click", &click_p, Some(&frame));
    assert!(click_out.contains("960") && click_out.contains("540"));

    let mut bad_shell = BTreeMap::new();
    bad_shell.insert("command".into(), Value::String("rm -rf /".into()));
    assert!(exec.execute_agent_tool("run_shell", &bad_shell, None).contains("Blocked"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_speech_to_speech_and_text_to_text_modality_pipeline() {
    use gaza_ai::vision::base64_encode;
    use gaza_ai::voice::{
        base64_decode, ensure_wav_bytes, pcm16_to_wav, sanitize_for_speech, wav_has_speech,
        InteractionMode, SpeechEngine,
    };

    let cfg = GazaAIConfig::default();
    assert_eq!(cfg.gemini_tts_model, "gemini-3.8-flash-lite-tts");
    assert_eq!(cfg.gemini_tts_voice, "Kore");
    assert_eq!(cfg.openai_stt_model, "gpt-transcribe");

    let speech = SpeechEngine::new(cfg);

    // Strict modality matching: Speech -> Speech, Text -> Text (never speaks!)
    assert!(speech.should_speak(InteractionMode::Speech));
    assert!(!speech.should_speak(InteractionMode::Text));
    assert!(!speech.speak_for_mode("Hello world", InteractionMode::Text));

    // Sanitizer strips internal action logs & markdown before speaking
    let clean = sanitize_for_speech("**Done!** Created `Test1` [Actions: run_shell -> ok]");
    assert_eq!(clean, "Done! Created Test1");

    // PCM RMS VAD gate: silent WAV returns false, active speech tone returns true
    let silent_pcm = vec![0u8; 3200];
    let silent_wav = pcm16_to_wav(&silent_pcm, 16_000, 1);
    assert!(!wav_has_speech(&silent_wav));

    let mut loud_pcm = Vec::with_capacity(3200);
    for i in 0..1600 {
        let s: i16 = if i % 2 == 0 { 12000 } else { -12000 };
        loud_pcm.extend_from_slice(&s.to_le_bytes());
    }
    let loud_wav = pcm16_to_wav(&loud_pcm, 16_000, 1);
    assert!(wav_has_speech(&loud_wav));

    // Gemini 3.8 Flash-Lite TTS payload & WAV decoder (both native RIFF WAV and raw audio/l16 PCM)
    let tts_payload = speech.build_gemini_tts_payload("مرحبا بك في نظام غزة").to_json_string();
    assert!(tts_payload.contains("\"AUDIO\""));
    assert!(tts_payload.contains("\"voiceName\":\"Kore\""));

    let b64_wav = base64_encode(&loud_wav);
    assert_eq!(base64_decode(&b64_wav).as_deref(), Some(loud_wav.as_slice()));
    let mock_wav_resp = format!(
        r#"{{"candidates":[{{"content":{{"parts":[{{"inlineData":{{"mimeType":"audio/wav","data":"{b64_wav}"}}}}]}}}}]}}"#
    );
    let decoded_wav = speech
        .parse_gemini_tts_audio(&mock_wav_resp)
        .expect("Gemini WAV TTS response should decode");
    // Must preserve native RIFF header without double-wrapping
    assert_eq!(decoded_wav, loud_wav);

    let wrapped_pcm = ensure_wav_bytes(&loud_pcm, "audio/l16;rate=24000;channels=1");
    assert_eq!(&wrapped_pcm[0..4], b"RIFF");
    assert_eq!(&wrapped_pcm[8..12], b"WAVE");
    assert_eq!(wrapped_pcm.len(), 44 + loud_pcm.len());

    // Gemini native audio STT payload carries base64 audio/wav inlineData
    let stt_payload = speech.build_gemini_stt_payload(&loud_wav).to_json_string();
    assert!(stt_payload.contains("\"mimeType\":\"audio/wav\""));
    assert!(stt_payload.contains("\"inlineData\""));
}

#[test]
fn test_all_eight_gazaos_superpowers() {
    use gaza_ai::features::{
        activate_smart_mode, analyze_clipboard, classify_clipboard, index_user_files,
        organize_downloads, query_recall, run_learned_skill, run_os_doctor, search_files_semantic,
        set_privacy_shield,
    };

    let dir = temp_dir("superpowers");
    let db = dir.join("memory.db");
    let mem = MemoryStore::new(Some(db));
    let mut cfg = GazaAIConfig::load(Some(&dir));
    cfg.ai_provider = "gemini".into();
    cfg.save(Some(&dir)).unwrap();

    // 1. Smart Context Modes (English + Arabic intent parsing & dry-run activation)
    let brain = GazaAIBrain::new(cfg.clone(), Some(mem.clone()));
    assert_eq!(brain.parse("activate coding mode").action, "smart_mode");
    assert_eq!(brain.parse("وضع البرمجة").action, "smart_mode");
    assert_eq!(brain.parse("وضع التصميم").action, "smart_mode");
    let mode_msg = activate_smart_mode("coding", &mut cfg, Some(&dir), Some(&mem), true);
    assert!(mode_msg.contains("coding"));
    assert_eq!(cfg.active_smart_mode, "coding");

    // 2. Sovereign Privacy Shield (saves previous provider, forces ollama, pauses Recall, restores cleanly)
    assert_eq!(brain.parse("فعّل درع الخصوصية").action, "privacy_shield");
    let on_msg = set_privacy_shield(true, &mut cfg, Some(&dir), true);
    assert!(on_msg.contains("Privacy Shield ON"));
    assert!(cfg.privacy_shield_active);
    assert_eq!(cfg.ai_provider, "ollama");
    assert!(!cfg.recall_enabled);

    let off_msg = set_privacy_shield(false, &mut cfg, Some(&dir), true);
    assert!(off_msg.contains("Privacy Shield OFF"));
    assert!(!cfg.privacy_shield_active);
    assert_eq!(cfg.ai_provider, "gemini");
    assert!(cfg.recall_enabled);

    // 3. Teach-by-Demonstration Skills (save, retrieve, dry-run replay, run_count increment)
    assert_eq!(brain.parse("learn skill daily backup").action, "teach_skill");
    assert_eq!(brain.parse("run skill daily backup").action, "run_skill");
    mem.save_skill(
        "daily backup",
        "Demonstrated backup workflow",
        "Open terminal and sync project",
        r#"["Focus terminal","Run sync"]"#,
    );
    let (ok_sk, sk_msg) = run_learned_skill("daily backup", &cfg, &mem, true, |_| {});
    assert!(ok_sk && sk_msg.contains("daily backup"));
    assert_eq!(mem.get_skill("daily backup").unwrap().run_count, 1);

    // 4. Self-Healing OS Doctor
    assert_eq!(brain.parse("افحص النظام").action, "os_doctor");
    let doc = run_os_doctor();
    assert!(doc.health_score <= 100);
    assert!(doc.summary_text.contains("GazaOS Health:"));

    // 5. Semantic Local File Search & Downloads Organizer
    let docs_dir = dir.join("docs");
    let dl_dir = dir.join("downloads");
    fs::create_dir_all(&docs_dir).unwrap();
    fs::create_dir_all(&dl_dir).unwrap();
    fs::write(
        docs_dir.join("notes_q4.txt"),
        "PostgreSQL database connection pool configuration for GazaOS backend",
    )
    .unwrap();
    fs::write(dl_dir.join("invoice_oct.pdf"), "PDF content").unwrap();
    fs::write(dl_dir.join("photo.png"), "PNG").unwrap();

    let indexed = index_user_files(Some(&[docs_dir.clone()]), &mem);
    assert_eq!(indexed, 1);
    let hits = search_files_semantic("database connection", Some(&[docs_dir]), &mem);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].filename, "notes_q4.txt");

    let org_msg = organize_downloads(Some(&dl_dir), false);
    assert!(org_msg.contains("Organized 2"));
    assert!(dl_dir.join("Documents/invoice_oct.pdf").is_file());
    assert!(dl_dir.join("Images/photo.png").is_file());

    // 6. Smart AI Clipboard classifier & analyzer
    assert_eq!(classify_clipboard("https://gazaos.org").0, "url");
    assert_eq!(classify_clipboard("error: panicked at src/main.rs:10").0, "error");
    assert_eq!(classify_clipboard("fn main() { println!(\"hi\"); }").0, "code");
    assert_eq!(classify_clipboard("مرحبا بك في غزة").0, "arabic_text");
    let mut builtin_cfg = cfg.clone();
    builtin_cfg.ai_provider = "builtin".into();
    let clip_out = analyze_clipboard(&builtin_cfg, &mem, Some("error: failed to connect"));
    assert!(clip_out.contains("[Clipboard: error]"));
    assert_eq!(mem.recent_clipboard(5).len(), 1);

    // 7. Private Local Recall Timeline (record, search, wipe)
    assert_eq!(brain.parse("شو كنت فاتح قبل شوي").action, "query_recall");
    mem.record_recall("firefox", "RTX 5090 Benchmark Review - Firefox", "Browsing GPU prices", "");
    mem.record_recall("ptyxis", "cargo build error - Terminal", "Compiling Rust", "");
    let rec_out = query_recall("benchmark", &mem);
    assert!(rec_out.contains("RTX 5090"));
    mem.clear_recall();
    assert!(mem.recent_recall(5).is_empty());

    // 8. Live Subtitles & Screen Translate intent parsing
    assert_eq!(brain.parse("start live subtitles").action, "live_subtitles");
    assert_eq!(brain.parse("شغل الترجمة الفورية").action, "live_subtitles");
    assert_eq!(brain.parse("ترجم الشاشة").action, "translate_screen");

    let _ = fs::remove_dir_all(&dir);
}



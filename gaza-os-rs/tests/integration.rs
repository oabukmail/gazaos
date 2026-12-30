//! Integration tests for GazaOS native Rust AI (hotword, Claude API, Ollama/OpenAI, OS control, habits & popups).

use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use gaza_ai::brain::GazaAIBrain;
use gaza_ai::config::GazaAIConfig;
use gaza_ai::daemon::GazaAIDaemon;
use gaza_ai::json::Value;
use gaza_ai::memory::MemoryStore;
use gaza_ai::os_controller::{is_dangerous_command, OSController};
use gaza_ai::proactive::ProactiveEngine;
use gaza_ai::voice::HotwordDetector;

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

    let det = HotwordDetector::new(cfg.clone());
    let m = det.detect("Hey Gaza, open Firefox please");
    assert!(m.matched);
    assert_eq!(m.remainder_command, "open firefox please");

    // Fuzzy tolerance & negative case
    assert!(!det.detect("the weather is sunny today").matched);
    let fuzzy = det.detect("hey gassa switch to dark mode");
    assert!(fuzzy.matched);
    assert!(fuzzy.remainder_command.contains("dark mode"));

    // User changes hotword and persists to config.json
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
fn test_claude_messages_api_payload_parsing_and_provider_switch() {
    let dir = temp_dir("claude");
    let db = dir.join("memory.db");
    let mut cfg = GazaAIConfig::load(Some(&dir));
    cfg.ai_provider = "claude".into();
    cfg.claude_model = "claude-sonnet-4-5".into();

    let mem = MemoryStore::new(Some(db));
    mem.set_fact("workspace", "Main repo is ~/dev/gazaos", "user", 1.0);

    let brain = GazaAIBrain::new(cfg.clone(), Some(mem.clone()));
    let payload = brain.build_claude_payload("Open my editor and switch to dark mode");
    assert_eq!(payload.get("model").and_then(Value::as_str), Some("claude-sonnet-4-5"));
    let sys = payload.get("system").and_then(Value::as_str).unwrap();
    assert!(sys.contains("Main repo is ~/dev/gazaos"));

    // Parse an authentic Anthropic Claude Messages API response
    let mock_claude_resp = r#"{
        "id": "msg_01XYZ",
        "type": "message",
        "role": "assistant",
        "model": "claude-sonnet-4-5",
        "content": [
            {
                "type": "text",
                "text": "{\"action\": \"set_theme\", \"params\": {\"mode\": \"dark\"}}"
            }
        ]
    }"#;
    let parsed = brain.parse_claude_response(mock_claude_resp).expect("Claude response should parse");
    assert_eq!(parsed.source, "claude");
    assert_eq!(parsed.action, "set_theme");
    assert_eq!(parsed.params.get("mode").and_then(Value::as_str), Some("dark"));

    // Voice switching provider to Claude
    let mut ctrl = OSController::new(cfg, Some(mem), Some(dir.clone()), true);
    let intent = brain.parse("switch to claude");
    assert_eq!(intent.action, "set_provider");
    let res = ctrl.execute(&intent.action, &intent.params, true);
    assert!(res.ok);
    assert_eq!(GazaAIConfig::load(Some(&dir)).ai_provider, "claude");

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

    // Personal knowledge remember & recall
    let i1 = brain.parse("remember that my coding workspace is in ~/dev/gazaos");
    assert_eq!(i1.action, "remember_fact");
    assert!(ctrl.execute(&i1.action, &i1.params, false).ok);

    let i2 = brain.parse("what do you remember about coding workspace");
    assert_eq!(i2.action, "recall_facts");
    let r2 = ctrl.execute(&i2.action, &i2.params, false);
    assert!(r2.ok);
    assert!(r2.message.to_lowercase().contains("gazaos"));

    // Destructive command safety confirmation gate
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

    // Simulate 4 weekdays opening VS Code at 09:05 followed 3 minutes later by Terminal
    let base_ts = 1_797_843_900.0; // Monday 09:05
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

    // Morning habit popup when VS Code isn't running
    let morning = engine.generate_suggestions(Some(friday_ts), Some(9), Some(4), &[], None, None, None);
    assert!(morning.iter().any(|s| s.action == "open_app" && s.params.get("app").and_then(Value::as_str) == Some("vs code")));

    // Co-occurrence workflow popup right after VS Code opens
    let active = vec!["vs code".to_string()];
    let paired = engine.generate_suggestions(Some(friday_ts), Some(9), Some(4), &active, Some("vs code"), None, None);
    assert!(paired.iter().any(|s| s.params.get("app").and_then(Value::as_str) == Some("terminal")));

    // Quiet hours (02:00 AM -> zero popups even with low battery)
    assert!(engine.generate_suggestions(Some(friday_ts), Some(2), Some(4), &[], None, Some(15), None).is_empty());

    // Low battery suggestion respects "Don't Ask Again" mute
    let bat = engine.generate_suggestions(Some(friday_ts), Some(14), Some(4), &[], None, Some(15), None);
    let bat_rule = bat.iter().find(|s| s.rule_id == "ctx:low_battery_dim").expect("expected battery suggestion");
    mem.record_suggestion_feedback(&bat_rule.rule_id, "muted", Some(friday_ts));
    let after_mute = engine.generate_suggestions(Some(friday_ts), Some(14), Some(4), &[], None, Some(15), None);
    assert!(!after_mute.iter().any(|s| s.rule_id == "ctx:low_battery_dim"));

    let _ = fs::remove_dir_all(&dir);
}

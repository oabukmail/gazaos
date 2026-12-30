//! Gaza AI CLI (native Rust) — continuous multilingual voice conversation, Claude/Ollama/Gemini, hotword & silence timeout.

use std::collections::BTreeMap;
use std::env;
use std::process::ExitCode;

use gaza_ai::agent::AgentExecutor;
use gaza_ai::config::GazaAIConfig;
use gaza_ai::daemon::{ConversationState, GazaAIDaemon};
use gaza_ai::json::{self, Value};
use gaza_ai::memory::{now_unix_sec, MemoryStore};
use gaza_ai::os_controller::OSController;
use gaza_ai::proactive::ProactiveEngine;
use gaza_ai::vision::request_agent_stop;

fn print_usage() {
    eprintln!(
        "Gaza AI CLI (Rust Native — Continuous Multilingual Voice & Live Screen Computer-Use)\n\
         Usage:\n\
         \tgaza-ai-ctl ask <command or multi-step goal>\n\
         \tgaza-ai-ctl listen                         (continuous conversation until silence timeout)\n\
         \tgaza-ai-ctl stop                           (immediately stop running live screen agent)\n\
         \tgaza-ai-ctl clear-chat                     (reset conversational memory)\n\
         \tgaza-ai-ctl set-hotword <new wake phrase>\n\
         \tgaza-ai-ctl set-silence-timeout <seconds>  (default: 10)\n\
         \tgaza-ai-ctl set-language <auto|ar|en|...>\n\
         \tgaza-ai-ctl set-provider <auto|claude|gemini|openai|ollama|builtin>\n\
         \tgaza-ai-ctl remember <fact>\n\
         \tgaza-ai-ctl knowledge\n\
         \tgaza-ai-ctl habits\n\
         \tgaza-ai-ctl suggest\n\
         \tgaza-ai-ctl status"
    );
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        print_usage();
        return ExitCode::from(1);
    }

    let mut cfg = GazaAIConfig::load(None);
    let mem = MemoryStore::new(None);
    let cmd = args[0].as_str();

    match cmd {
        "ask" => {
            // Strict Text-to-Text: typed CLI input never triggers spoken TTS output.
            let mut parts = Vec::new();
            for a in &args[1..] {
                if a != "--yes" && a != "-y" {
                    parts.push(a.as_str());
                }
            }
            let utterance = parts.join(" ");
            if utterance.is_empty() {
                eprintln!("Missing command text.");
                return ExitCode::from(1);
            }
            let mut exec = AgentExecutor::new(cfg, mem, false);
            let res = exec.execute_request(&utterance, |step| {
                eprintln!("[Gaza AI] {step}");
            });
            println!("{}", res.message);
            if res.ok { ExitCode::SUCCESS } else { ExitCode::from(1) }
        }
        "stop" => {
            request_agent_stop();
            println!("Requested Gaza AI live agent to stop.");
            ExitCode::SUCCESS
        }
        "clear-chat" => {
            mem.clear_conversation();
            println!("Conversation history cleared.");
            ExitCode::SUCCESS
        }
        "listen" => {
            // Strict Speech-to-Speech: spoken input always responds in speech (neural Gemini 3.8 TTS / offline espeak-ng)
            // and stays active until silent for conversation_silence_timeout_seconds (default 10s).
            use gaza_ai::voice::InteractionMode;
            let mut daemon = GazaAIDaemon::new(None, None, false);
            daemon.conversation_state = ConversationState::Active;
            daemon.last_activity_ts = Some(now_unix_sec());
            daemon.speech.speak_for_mode("Listening.", InteractionMode::Speech);
            daemon.last_activity_ts = Some(now_unix_sec());
            println!(
                "Continuous Speech-to-Speech active (language: {}, silence timeout: {}s)...",
                daemon.config.speech_language, daemon.config.conversation_silence_timeout_seconds
            );
            while daemon.conversation_state == ConversationState::Active {
                let heard = daemon.speech.listen_utterance_vad(2, 12, || false);
                let now = now_unix_sec();
                if let Some(res) = daemon.process_audio_chunk(&heard, now) {
                    println!("You (voice): {heard}");
                    println!("Gaza AI: {}", res.message);
                    daemon.speech.speak_for_mode(&res.message, InteractionMode::Speech);
                    if daemon.conversation_state == ConversationState::Active {
                        daemon.last_activity_ts = Some(now_unix_sec());
                    }
                }
            }
            println!("Conversation ended (silence timeout or goodbye).");
            ExitCode::SUCCESS
        }
        "set-hotword" => {
            let phrase = args[1..].join(" ");
            match cfg.set_hotword(&phrase, None) {
                Ok(updated) => {
                    println!("Hotword updated to: '{updated}'");
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("Error: {e}");
                    ExitCode::from(1)
                }
            }
        }
        "set-silence-timeout" => {
            let Some(secs) = args.get(1).and_then(|s| s.parse::<u64>().ok()) else {
                eprintln!("Provide timeout in seconds (2..600), e.g. gaza-ai-ctl set-silence-timeout 15");
                return ExitCode::from(1);
            };
            match cfg.set_silence_timeout(secs, None) {
                Ok(v) => {
                    println!("Conversation silence timeout updated to {v} seconds.");
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("Error: {e}");
                    ExitCode::from(1)
                }
            }
        }
        "set-language" => {
            let Some(lang) = args.get(1) else {
                eprintln!("Specify 'auto' (all languages) or an ISO code like 'ar', 'en', 'fr', 'es'.");
                return ExitCode::from(1);
            };
            match cfg.set_language(lang, None) {
                Ok(v) => {
                    println!("Speech language updated to '{v}'.");
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("Error: {e}");
                    ExitCode::from(1)
                }
            }
        }
        "set-provider" => {
            let Some(prov) = args.get(1) else {
                eprintln!("Specify one of: auto, claude, gemini, openai, ollama, builtin");
                return ExitCode::from(1);
            };
            let mut ctrl = OSController::new(cfg, Some(mem), None, false);
            let mut p = BTreeMap::new();
            p.insert("provider".into(), Value::String(prov.clone()));
            let res = ctrl.execute("set_provider", &p, true);
            println!("{}", res.message);
            if res.ok { ExitCode::SUCCESS } else { ExitCode::from(1) }
        }
        "remember" => {
            let fact = args[1..].join(" ");
            let mut ctrl = OSController::new(cfg, Some(mem), None, false);
            let mut p = BTreeMap::new();
            p.insert("fact".into(), Value::String(fact));
            let res = ctrl.execute("remember_fact", &p, true);
            println!("{}", res.message);
            if res.ok { ExitCode::SUCCESS } else { ExitCode::from(1) }
        }
        "knowledge" => {
            let arr: Vec<Value> = mem
                .list_facts(50)
                .into_iter()
                .map(|f| {
                    json::obj(vec![
                        ("key", Value::String(f.key)),
                        ("value", Value::String(f.value)),
                        ("source", Value::String(f.source)),
                        ("confidence", Value::Number(f.confidence)),
                    ])
                })
                .collect();
            println!("{}", Value::Array(arr).to_json_pretty());
            ExitCode::SUCCESS
        }
        "habits" => {
            let mut arr = Vec::new();
            for h in mem.learn_time_habits(cfg.min_habit_occurrences) {
                arr.push(json::obj(vec![
                    ("rule_id", Value::String(h.rule_id)),
                    ("kind", Value::String("time".into())),
                    ("summary", Value::String(h.summary)),
                    ("occurrences", Value::Number(h.occurrences as f64)),
                    ("confidence", Value::Number(h.confidence)),
                ]));
            }
            for h in mem.learn_cooccurrence_habits(15, cfg.min_habit_occurrences) {
                arr.push(json::obj(vec![
                    ("rule_id", Value::String(h.rule_id)),
                    ("kind", Value::String("cooccurrence".into())),
                    ("summary", Value::String(h.summary)),
                    ("occurrences", Value::Number(h.occurrences as f64)),
                    ("confidence", Value::Number(h.confidence)),
                ]));
            }
            println!("{}", Value::Array(arr).to_json_pretty());
            ExitCode::SUCCESS
        }
        "suggest" => {
            let eng = ProactiveEngine::new(cfg, mem);
            let list = eng.generate_suggestions(None, None, None, &[], None, None, None);
            if let Some(top) = list.first() {
                eng.present_popup(top);
                println!("Displayed suggestion: {}", top.title);
            } else {
                println!("No proactive suggestions right now.");
            }
            ExitCode::SUCCESS
        }
        "mode" => {
            let mode = args.get(1).map(String::as_str).unwrap_or("normal");
            let msg = gaza_ai::features::activate_smart_mode(mode, &mut cfg, None, Some(&mem), false);
            println!("{msg}");
            ExitCode::SUCCESS
        }
        "doctor" => {
            let heal = args.iter().any(|a| a == "--heal" || a == "heal" || a == "fix");
            if heal {
                println!("{}", gaza_ai::features::auto_heal_system(false));
            } else {
                println!("{}", gaza_ai::features::run_os_doctor().summary_text);
            }
            ExitCode::SUCCESS
        }
        "privacy" => {
            let arg = args.get(1).map(|s| s.to_lowercase()).unwrap_or_else(|| "toggle".into());
            let enable = match arg.as_str() {
                "on" | "1" | "true" | "enable" => true,
                "off" | "0" | "false" | "disable" => false,
                _ => !cfg.privacy_shield_active,
            };
            let msg = gaza_ai::features::set_privacy_shield(enable, &mut cfg, None, false);
            println!("{msg}");
            ExitCode::SUCCESS
        }
        "subtitles" => {
            let sub = args.get(1).map(String::as_str).unwrap_or("toggle");
            let lang = args.get(2).map(String::as_str);
            if sub == "stop" || sub == "off" {
                println!("{}", gaza_ai::features::stop_live_subtitles());
            } else {
                println!("{}", gaza_ai::features::start_live_subtitles(lang));
                // Keep foreground process alive while running subtitles from CLI / Top Bar
                while gaza_ai::features::is_live_subtitles_running() {
                    std::thread::sleep(std::time::Duration::from_secs(1));
                }
            }
            ExitCode::SUCCESS
        }
        "translate-screen" => {
            let lang = args.get(1).map(String::as_str);
            println!("{}", gaza_ai::features::translate_screen_now(&cfg, lang));
            ExitCode::SUCCESS
        }
        "skill" => {
            let sub = args.get(1).map(String::as_str).unwrap_or("list");
            let name = if args.len() > 2 { args[2..].join(" ") } else { String::new() };
            match sub {
                "list" => {
                    println!("{}", gaza_ai::features::list_skills_summary(&mem));
                    ExitCode::SUCCESS
                }
                "run" => {
                    let (ok, msg) = gaza_ai::features::run_learned_skill(&name, &cfg, &mem, false, |s| {
                        eprintln!("[Gaza Skill] {s}");
                    });
                    println!("{msg}");
                    if ok { ExitCode::SUCCESS } else { ExitCode::from(1) }
                }
                "delete" => {
                    mem.delete_skill(&name);
                    println!("Deleted skill '{name}'.");
                    ExitCode::SUCCESS
                }
                _ => {
                    eprintln!("Usage: gaza-ai-ctl skill <list|run <name>|delete <name>>");
                    ExitCode::from(1)
                }
            }
        }
        "search" => {
            let q = args[1..].join(" ");
            let hits = gaza_ai::features::search_files_semantic(&q, None, &mem);
            if hits.is_empty() {
                println!("No matching files found for '{q}'.");
            } else {
                for f in hits {
                    println!("[{}] {} — {}", f.category, f.filename, f.path);
                }
            }
            ExitCode::SUCCESS
        }
        "organize-downloads" => {
            println!("{}", gaza_ai::features::organize_downloads(None, false));
            ExitCode::SUCCESS
        }
        "clipboard" => {
            let override_txt = if args.len() > 1 { Some(args[1..].join(" ")) } else { None };
            println!(
                "{}",
                gaza_ai::features::analyze_clipboard(&cfg, &mem, override_txt.as_deref())
            );
            ExitCode::SUCCESS
        }
        "recall" => {
            let q = args[1..].join(" ");
            if q == "clear" || q == "--clear" {
                mem.clear_recall();
                println!("Cleared all Private Local Recall snapshots.");
            } else {
                println!("{}", gaza_ai::features::query_recall(&q, &mem));
            }
            ExitCode::SUCCESS
        }
        "status" => {
            let out = json::obj(vec![
                ("runtime", Value::String("rust-native-gtk4".into())),
                ("hotword", Value::String(cfg.hotword.clone())),
                ("continuous_conversation", Value::Bool(cfg.continuous_conversation)),
                (
                    "conversation_silence_timeout_seconds",
                    Value::Number(cfg.conversation_silence_timeout_seconds as f64),
                ),
                ("speech_language", Value::String(cfg.speech_language.clone())),
                ("ai_provider", Value::String(cfg.ai_provider.clone())),
                ("claude_model", Value::String(cfg.claude_model.clone())),
                ("claude_api_version", Value::String(cfg.claude_api_version.clone())),
                (
                    "claude_configured",
                    Value::Bool(!cfg.effective_claude_key().is_empty()),
                ),
                ("gemini_model", Value::String(cfg.gemini_model.clone())),
                ("gemini_tts_model", Value::String(cfg.gemini_tts_model.clone())),
                (
                    "gemini_configured",
                    Value::Bool(!cfg.effective_gemini_key().is_empty()),
                ),
                ("openai_model", Value::String(cfg.openai_model.clone())),
                ("openai_stt_model", Value::String(cfg.openai_stt_model.clone())),
                (
                    "openai_configured",
                    Value::Bool(!cfg.effective_openai_key().is_empty()),
                ),
                ("ollama_model", Value::String(cfg.ollama_model.clone())),
                ("voice_enabled", Value::Bool(cfg.voice_enabled)),
                ("learning_enabled", Value::Bool(cfg.learning_enabled)),
                ("suggestions_enabled", Value::Bool(cfg.suggestions_enabled)),
                ("privacy_shield_active", Value::Bool(cfg.privacy_shield_active)),
                ("recall_enabled", Value::Bool(cfg.recall_enabled)),
                ("active_smart_mode", Value::String(cfg.active_smart_mode.clone())),
                ("live_subtitles_target_lang", Value::String(cfg.live_subtitles_target_lang.clone())),
            ]);
            println!("{}", out.to_json_pretty());
            ExitCode::SUCCESS
        }
        _ => {
            print_usage();
            ExitCode::from(1)
        }
    }
}

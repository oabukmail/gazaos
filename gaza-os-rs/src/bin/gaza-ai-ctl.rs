//! Gaza AI CLI (native Rust binary) — voice/text control, Claude/Ollama/Gemini selection, hotword & memory.

use std::collections::BTreeMap;
use std::env;
use std::process::ExitCode;

use gaza_ai::brain::GazaAIBrain;
use gaza_ai::config::GazaAIConfig;
use gaza_ai::json::{self, Value};
use gaza_ai::memory::MemoryStore;
use gaza_ai::os_controller::OSController;
use gaza_ai::proactive::ProactiveEngine;
use gaza_ai::voice::SpeechEngine;

fn print_usage() {
    eprintln!(
        "Gaza AI CLI (Rust)\n\
         Usage:\n\
         \tgaza-ai-ctl ask [--yes] <command text>\n\
         \tgaza-ai-ctl listen\n\
         \tgaza-ai-ctl set-hotword <new wake phrase>\n\
         \tgaza-ai-ctl set-provider <auto|claude|ollama|openai_compat|builtin>\n\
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
            let mut auto_yes = false;
            let mut parts = Vec::new();
            for a in &args[1..] {
                if a == "--yes" || a == "-y" {
                    auto_yes = true;
                } else {
                    parts.push(a.as_str());
                }
            }
            let utterance = parts.join(" ");
            if utterance.is_empty() {
                eprintln!("Missing command text.");
                return ExitCode::from(1);
            }
            let brain = GazaAIBrain::new(cfg.clone(), Some(mem.clone()));
            let mut ctrl = OSController::new(cfg, Some(mem), None, false);
            let intent = brain.parse(&utterance);
            let res = ctrl.execute(&intent.action, &intent.params, auto_yes);
            println!("{}", res.message);
            if res.ok { ExitCode::SUCCESS } else { ExitCode::from(1) }
        }
        "listen" => {
            let speech = SpeechEngine::new(cfg.clone());
            speech.speak("Listening.");
            let utterance = speech.listen_once(Some(cfg.command_timeout_seconds));
            if utterance.is_empty() {
                println!("No speech detected.");
                return ExitCode::from(1);
            }
            println!("Heard: {utterance}");
            let brain = GazaAIBrain::new(cfg.clone(), Some(mem.clone()));
            let mut ctrl = OSController::new(cfg, Some(mem), None, false);
            let intent = brain.parse(&utterance);
            let res = ctrl.execute(&intent.action, &intent.params, false);
            println!("{}", res.message);
            speech.speak(&res.message);
            if res.ok { ExitCode::SUCCESS } else { ExitCode::from(1) }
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
        "set-provider" => {
            let Some(prov) = args.get(1) else {
                eprintln!("Specify one of: auto, claude, ollama, openai_compat, builtin");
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
        "status" => {
            let out = json::obj(vec![
                ("runtime", Value::String("rust-native".into())),
                ("hotword", Value::String(cfg.hotword.clone())),
                ("ai_provider", Value::String(cfg.ai_provider.clone())),
                ("claude_model", Value::String(cfg.claude_model.clone())),
                ("claude_configured", Value::Bool(!cfg.effective_claude_key().is_empty())),
                ("ollama_model", Value::String(cfg.ollama_model.clone())),
                ("voice_enabled", Value::Bool(cfg.voice_enabled)),
                ("learning_enabled", Value::Bool(cfg.learning_enabled)),
                ("suggestions_enabled", Value::Bool(cfg.suggestions_enabled)),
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

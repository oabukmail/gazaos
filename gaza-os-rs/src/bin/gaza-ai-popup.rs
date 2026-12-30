//! Gaza AI Proactive Suggestion Popup (native Rust binary using GTK4 Zenity / libnotify).

use std::env;
use std::process::{Command, ExitCode};

use gaza_ai::config::GazaAIConfig;
use gaza_ai::json::{self, Value};
use gaza_ai::memory::MemoryStore;
use gaza_ai::os_controller::OSController;
use gaza_ai::voice::command_exists;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    let mut payload_raw = String::new();
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--payload" && i + 1 < args.len() {
            payload_raw = args[i + 1].clone();
            break;
        }
        i += 1;
    }
    if payload_raw.is_empty() {
        eprintln!("Usage: gaza-ai-popup --payload '<json>'");
        return ExitCode::from(1);
    }

    let Ok(payload) = json::parse(&payload_raw) else {
        eprintln!("Invalid JSON payload.");
        return ExitCode::from(1);
    };

    let rule_id = payload.get("rule_id").and_then(Value::as_str).unwrap_or("");
    let title = payload.get("title").and_then(Value::as_str).unwrap_or("Gaza AI Suggestion");
    let body = payload.get("body").and_then(Value::as_str).unwrap_or("");
    let accept_label = payload.get("accept_label").and_then(Value::as_str).unwrap_or("Yes, Do It");
    let action = payload.get("action").and_then(Value::as_str).unwrap_or("reply");
    let params = payload
        .get("params")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();

    let cfg = GazaAIConfig::load(None);
    let mem = MemoryStore::new(None);

    if command_exists("zenity") {
        let out = Command::new("zenity")
            .args([
                "--question",
                "--title",
                "Gaza AI Suggestion",
                "--icon",
                "gazaos-logo",
                "--width",
                "420",
                "--timeout",
                "18",
                "--ok-label",
                accept_label,
                "--cancel-label",
                "Not Now",
                "--extra-button",
                "Don't Ask Again",
                "--text",
                &format!("<b>{title}</b>\n\n{body}"),
            ])
            .output();

        if let Ok(result) = out {
            let stdout = String::from_utf8_lossy(&result.stdout).trim().to_string();
            if stdout == "Don't Ask Again" {
                if !rule_id.is_empty() {
                    mem.record_suggestion_feedback(rule_id, "muted", None);
                }
            } else if result.status.success() {
                if !rule_id.is_empty() {
                    mem.record_suggestion_feedback(rule_id, "accepted", None);
                }
                let mut ctrl = OSController::new(cfg, Some(mem), None, false);
                ctrl.execute(action, &params, true);
            } else if result.status.code() == Some(1) && !rule_id.is_empty() {
                mem.record_suggestion_feedback(rule_id, "dismissed", None);
            }
            return ExitCode::SUCCESS;
        }
    }

    if command_exists("notify-send") {
        let _ = Command::new("notify-send")
            .args(["-a", "Gaza AI", "-i", "gazaos-logo", title, body])
            .status();
    }
    ExitCode::SUCCESS
}

//! Gaza AI Proactive Suggestion Popup — 100% Native GTK4 / Libadwaita desktop popup (with libnotify fallback).

use std::env;
use std::ffi::CString;
use std::os::raw::{c_char, c_int};
use std::process::{Command, ExitCode};

use gaza_ai::json::{self, Value};
use gaza_ai::voice::command_exists;

extern "C" {
    fn gaza_run_popup_window(
        payload_json: *const c_char,
        title: *const c_char,
        body: *const c_char,
        accept_label: *const c_char,
    ) -> c_int;
}

fn has_graphical_session() -> bool {
    env::var("WAYLAND_DISPLAY")
        .map(|v| !v.is_empty())
        .unwrap_or(false)
        || env::var("DISPLAY").map(|v| !v.is_empty()).unwrap_or(false)
}

fn to_cstring(s: &str) -> CString {
    CString::new(s.replace('\0', " ")).unwrap_or_else(|_| CString::new("").unwrap())
}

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

    let title = payload
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("Gaza AI Suggestion");
    let body = payload.get("body").and_then(Value::as_str).unwrap_or("");
    let accept_label = payload
        .get("accept_label")
        .and_then(Value::as_str)
        .unwrap_or("Yes, Do It");

    if has_graphical_session() {
        let c_payload = to_cstring(&payload_raw);
        let c_title = to_cstring(title);
        let c_body = to_cstring(body);
        let c_accept = to_cstring(accept_label);
        let status = unsafe {
            gaza_run_popup_window(
                c_payload.as_ptr(),
                c_title.as_ptr(),
                c_body.as_ptr(),
                c_accept.as_ptr(),
            )
        };
        return if status == 0 {
            ExitCode::SUCCESS
        } else {
            ExitCode::from(status as u8)
        };
    }

    if command_exists("notify-send") {
        let _ = Command::new("notify-send")
            .args(["-a", "Gaza AI", "-i", "gazaos-logo", title, body])
            .status();
    }
    ExitCode::SUCCESS
}

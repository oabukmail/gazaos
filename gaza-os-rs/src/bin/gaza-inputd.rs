//! GazaOS Virtual Human Input System Daemon (`gaza-inputd`)
//! Holds a persistent Linux `/dev/uinput` virtual mouse & keyboard device and serves
//! pixel-exact absolute mouse moves, clicks, smooth drags, scroll, typing, and hotkeys
//! over `/run/gaza-inputd.sock` for GNOME 50 Wayland.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::raw::c_int;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

use gaza_ai::input::{
    ascii_char_to_key, button_name_to_code, key_name_to_code, normalize_abs, INPUTD_SOCKET,
    KEY_LEFTSHIFT,
};
use gaza_ai::json::{self, Value};

extern "C" {
    fn gaza_uinput_open() -> c_int;
    fn gaza_uinput_move_abs(fd: c_int, abs_x: c_int, abs_y: c_int);
    fn gaza_uinput_button(fd: c_int, btn_code: c_int, down: c_int);
    fn gaza_uinput_scroll(fd: c_int, dy: c_int, dx: c_int);
    fn gaza_uinput_key(fd: c_int, key_code: c_int, down: c_int);
    fn gaza_uinput_close(fd: c_int);
}

fn handle_request(fd: c_int, line: &str) -> Result<(), String> {
    let val = json::parse(line).map_err(|_| "Invalid JSON".to_string())?;
    let op = val.get("op").and_then(Value::as_str).unwrap_or("");
    let w = val.get("w").and_then(Value::as_i64).unwrap_or(1920) as i32;
    let h = val.get("h").and_then(Value::as_i64).unwrap_or(1080) as i32;

    match op {
        "move" => {
            let x = val.get("x").and_then(Value::as_i64).unwrap_or(0) as i32;
            let y = val.get("y").and_then(Value::as_i64).unwrap_or(0) as i32;
            let (ax, ay) = normalize_abs(x, y, w, h);
            unsafe { gaza_uinput_move_abs(fd, ax, ay) };
        }
        "click" => {
            let x = val.get("x").and_then(Value::as_i64).unwrap_or(0) as i32;
            let y = val.get("y").and_then(Value::as_i64).unwrap_or(0) as i32;
            let btn = button_name_to_code(
                val.get("button").and_then(Value::as_str).unwrap_or("left"),
            );
            let clicks = val.get("clicks").and_then(Value::as_i64).unwrap_or(1).clamp(1, 3);
            let (ax, ay) = normalize_abs(x, y, w, h);
            unsafe { gaza_uinput_move_abs(fd, ax, ay) };
            thread::sleep(Duration::from_millis(35));
            for _ in 0..clicks {
                unsafe {
                    gaza_uinput_button(fd, btn, 1);
                    thread::sleep(Duration::from_millis(35));
                    gaza_uinput_button(fd, btn, 0);
                }
                thread::sleep(Duration::from_millis(75));
            }
        }
        "drag" => {
            let x1 = val.get("x1").and_then(Value::as_i64).unwrap_or(0) as i32;
            let y1 = val.get("y1").and_then(Value::as_i64).unwrap_or(0) as i32;
            let x2 = val.get("x2").and_then(Value::as_i64).unwrap_or(0) as i32;
            let y2 = val.get("y2").and_then(Value::as_i64).unwrap_or(0) as i32;
            let steps = val.get("steps").and_then(Value::as_i64).unwrap_or(20).clamp(4, 80);
            let btn = button_name_to_code(
                val.get("button").and_then(Value::as_str).unwrap_or("left"),
            );
            let (ax1, ay1) = normalize_abs(x1, y1, w, h);
            let (ax2, ay2) = normalize_abs(x2, y2, w, h);
            unsafe {
                gaza_uinput_move_abs(fd, ax1, ay1);
                thread::sleep(Duration::from_millis(45));
                gaza_uinput_button(fd, btn, 1);
                thread::sleep(Duration::from_millis(45));
                for step in 1..=steps {
                    let t = step as f64 / steps as f64;
                    let cx = ax1 + ((ax2 - ax1) as f64 * t).round() as i32;
                    let cy = ay1 + ((ay2 - ay1) as f64 * t).round() as i32;
                    gaza_uinput_move_abs(fd, cx, cy);
                    thread::sleep(Duration::from_millis(16));
                }
                thread::sleep(Duration::from_millis(35));
                gaza_uinput_button(fd, btn, 0);
            }
        }
        "scroll" => {
            let x = val.get("x").and_then(Value::as_i64).unwrap_or(w as i64 / 2) as i32;
            let y = val.get("y").and_then(Value::as_i64).unwrap_or(h as i64 / 2) as i32;
            let dy = val.get("dy").and_then(Value::as_i64).unwrap_or(0) as i32;
            let dx = val.get("dx").and_then(Value::as_i64).unwrap_or(0) as i32;
            let (ax, ay) = normalize_abs(x, y, w, h);
            unsafe {
                gaza_uinput_move_abs(fd, ax, ay);
                thread::sleep(Duration::from_millis(25));
                gaza_uinput_scroll(fd, dy, dx);
            }
        }
        "type" => {
            let text = val.get("text").and_then(Value::as_str).unwrap_or("");
            let enter = val.get("enter").and_then(Value::as_bool).unwrap_or(false);
            for ch in text.chars() {
                if let Some((code, shift)) = ascii_char_to_key(ch) {
                    unsafe {
                        if shift {
                            gaza_uinput_key(fd, KEY_LEFTSHIFT, 1);
                            thread::sleep(Duration::from_millis(8));
                        }
                        gaza_uinput_key(fd, code, 1);
                        thread::sleep(Duration::from_millis(10));
                        gaza_uinput_key(fd, code, 0);
                        if shift {
                            thread::sleep(Duration::from_millis(8));
                            gaza_uinput_key(fd, KEY_LEFTSHIFT, 0);
                        }
                    }
                    thread::sleep(Duration::from_millis(14));
                }
            }
            if enter {
                unsafe {
                    gaza_uinput_key(fd, 28, 1);
                    thread::sleep(Duration::from_millis(15));
                    gaza_uinput_key(fd, 28, 0);
                }
            }
        }
        "key" => {
            let combo = val.get("combo").and_then(Value::as_str).unwrap_or("");
            let mut codes = Vec::new();
            for part in combo.split('+') {
                if let Some(code) = key_name_to_code(part) {
                    codes.push(code);
                }
            }
            if codes.is_empty() {
                return Err(format!("Unknown key combo: '{combo}'"));
            }
            unsafe {
                for &c in &codes {
                    gaza_uinput_key(fd, c, 1);
                    thread::sleep(Duration::from_millis(14));
                }
                thread::sleep(Duration::from_millis(25));
                for &c in codes.iter().rev() {
                    gaza_uinput_key(fd, c, 0);
                    thread::sleep(Duration::from_millis(14));
                }
            }
        }
        _ => return Err(format!("Unsupported op: '{op}'")),
    }
    Ok(())
}

fn handle_client(fd: c_int, mut stream: UnixStream) {
    let mut reader = BufReader::new(match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    });
    let mut line = String::new();
    while let Ok(n) = reader.read_line(&mut line) {
        if n == 0 {
            break;
        }
        let resp = match handle_request(fd, line.trim()) {
            Ok(()) => "{\"ok\":true}\n".to_string(),
            Err(e) => format!("{{\"ok\":false,\"error\":{}}}\n", Value::String(e).to_json_string()),
        };
        let _ = stream.write_all(resp.as_bytes());
        line.clear();
    }
}

fn main() -> ExitCode {
    let fd = unsafe { gaza_uinput_open() };
    if fd < 0 {
        eprintln!("[gaza-inputd] ERROR: Cannot open /dev/uinput (ensure uinput module is loaded and running as root).");
        return ExitCode::from(1);
    }

    if Path::new(INPUTD_SOCKET).exists() {
        let _ = fs::remove_file(INPUTD_SOCKET);
    }
    let listener = match UnixListener::bind(INPUTD_SOCKET) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("[gaza-inputd] ERROR: Failed binding {INPUTD_SOCKET}: {e}");
            unsafe { gaza_uinput_close(fd) };
            return ExitCode::from(1);
        }
    };
    let _ = fs::set_permissions(INPUTD_SOCKET, fs::Permissions::from_mode(0o666));
    println!("[gaza-inputd] Ready on {INPUTD_SOCKET} (virtual absolute mouse + full keyboard active).");

    for incoming in listener.incoming() {
        if let Ok(stream) = incoming {
            handle_client(fd, stream);
        }
    }

    unsafe { gaza_uinput_close(fd) };
    ExitCode::SUCCESS
}

//! Real human mouse & keyboard control on GNOME 50 Wayland via native /dev/uinput daemon (`gaza-inputd`),
//! with automatic clipboard paste for Unicode/Arabic text and `ydotool` fallback.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use crate::json::{self, Value};
use crate::voice::command_exists;

pub const INPUTD_SOCKET: &str = "/run/gaza-inputd.sock";

// Linux input-event-codes.h constants
pub const BTN_LEFT: i32 = 0x110;
pub const BTN_RIGHT: i32 = 0x111;
pub const BTN_MIDDLE: i32 = 0x112;
pub const KEY_LEFTSHIFT: i32 = 42;
pub const KEY_LEFTCTRL: i32 = 29;
pub const KEY_LEFTALT: i32 = 56;
pub const KEY_LEFTMETA: i32 = 125;

/// Normalize pixel `(x, y)` on a `(screen_w, screen_h)` display into Linux `ABS_X/ABS_Y` `0..32767`.
pub fn normalize_abs(x: i32, y: i32, screen_w: i32, screen_h: i32) -> (i32, i32) {
    let w = screen_w.max(1) as f64;
    let h = screen_h.max(1) as f64;
    let ax = ((x.clamp(0, screen_w.max(1)) as f64) / w * 32767.0).round() as i32;
    let ay = ((y.clamp(0, screen_h.max(1)) as f64) / h * 32767.0).round() as i32;
    (ax.clamp(0, 32767), ay.clamp(0, 32767))
}

/// Map a human key name (e.g. `"ctrl"`, `"enter"`, `"a"`, `"f12"`, `"super"`) to Linux `KEY_*` code.
pub fn key_name_to_code(name: &str) -> Option<i32> {
    let low = name.trim().to_lowercase();
    let code = match low.as_str() {
        "esc" | "escape" => 1,
        "1" => 2, "2" => 3, "3" => 4, "4" => 5, "5" => 6,
        "6" => 7, "7" => 8, "8" => 9, "9" => 10, "0" => 11,
        "-" | "minus" => 12, "=" | "equal" => 13,
        "backspace" | "bksp" => 14,
        "tab" => 15,
        "q" => 16, "w" => 17, "e" => 18, "r" => 19, "t" => 20,
        "y" => 21, "u" => 22, "i" => 23, "o" => 24, "p" => 25,
        "[" | "leftbrace" => 26, "]" | "rightbrace" => 27,
        "enter" | "return" | "ret" => 28,
        "ctrl" | "control" | "lctrl" | "leftctrl" => 29,
        "a" => 30, "s" => 31, "d" => 32, "f" => 33, "g" => 34,
        "h" => 35, "j" => 36, "k" => 37, "l" => 38,
        ";" | "semicolon" => 39, "'" | "apostrophe" => 40, "`" | "grave" => 41,
        "shift" | "lshift" | "leftshift" => 42,
        "\\" | "backslash" => 43,
        "z" => 44, "x" => 45, "c" => 46, "v" => 47, "b" => 48,
        "n" => 49, "m" => 50,
        "," | "comma" => 51, "." | "dot" | "period" => 52, "/" | "slash" => 53,
        "rshift" | "rightshift" => 54,
        "alt" | "lalt" | "leftalt" => 56,
        "space" | " " => 57,
        "capslock" => 58,
        "f1" => 59, "f2" => 60, "f3" => 61, "f4" => 62, "f5" => 63,
        "f6" => 64, "f7" => 65, "f8" => 66, "f9" => 67, "f10" => 68,
        "kp0" => 82, "kp1" => 79, "kp2" => 80, "kp3" => 81, "kp4" => 75,
        "kp5" => 76, "kp6" => 77, "kp7" => 71, "kp8" => 72, "kp9" => 73,
        "f11" => 87, "f12" => 88,
        "rctrl" | "rightctrl" => 97,
        "ralt" | "rightalt" => 100,
        "home" => 102, "up" => 103, "pageup" | "pgup" => 104,
        "left" => 105, "right" => 106, "end" => 107,
        "down" => 108, "pagedown" | "pgdn" => 109,
        "insert" | "ins" => 110, "delete" | "del" => 111,
        "super" | "meta" | "win" | "cmd" | "leftmeta" => 125,
        _ => return None,
    };
    Some(code)
}

/// Map a printable ASCII char to `(keycode, needs_shift)`.
pub fn ascii_char_to_key(ch: char) -> Option<(i32, bool)> {
    let pair = match ch {
        'a'..='z' => (key_name_to_code(&ch.to_string())?, false),
        'A'..='Z' => (key_name_to_code(&ch.to_ascii_lowercase().to_string())?, true),
        '0'..='9' => (key_name_to_code(&ch.to_string())?, false),
        ' ' => (57, false),
        '\n' | '\r' => (28, false),
        '\t' => (15, false),
        '-' => (12, false), '_' => (12, true),
        '=' => (13, false), '+' => (13, true),
        '[' => (26, false), '{' => (26, true),
        ']' => (27, false), '}' => (27, true),
        ';' => (39, false), ':' => (39, true),
        '\'' => (40, false), '"' => (40, true),
        '`' => (41, false), '~' => (41, true),
        '\\' => (43, false), '|' => (43, true),
        ',' => (51, false), '<' => (51, true),
        '.' => (52, false), '>' => (52, true),
        '/' => (53, false), '?' => (53, true),
        '!' => (2, true), '@' => (3, true), '#' => (4, true), '$' => (5, true),
        '%' => (6, true), '^' => (7, true), '&' => (8, true), '*' => (9, true),
        '(' => (10, true), ')' => (11, true),
        _ => return None,
    };
    Some(pair)
}

pub fn button_name_to_code(btn: &str) -> i32 {
    match btn.trim().to_lowercase().as_str() {
        "right" | "r" | "2" => BTN_RIGHT,
        "middle" | "mid" | "m" | "3" => BTN_MIDDLE,
        _ => BTN_LEFT,
    }
}

/// Client that sends live human mouse/keyboard events to `gaza-inputd` (or `ydotool` fallback).
pub struct HumanInput {
    pub dry_run: bool,
}

impl HumanInput {
    pub fn new(dry_run: bool) -> Self {
        Self { dry_run }
    }

    fn send_daemon(&self, payload: &Value) -> Result<(), String> {
        let mut stream = UnixStream::connect(INPUTD_SOCKET)
            .map_err(|e| format!("gaza-inputd unavailable ({e})"))?;
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
        let line = format!("{}\n", payload.to_json_string());
        stream
            .write_all(line.as_bytes())
            .map_err(|e| format!("Failed writing to gaza-inputd: {e}"))?;
        let mut reader = BufReader::new(stream);
        let mut resp = String::new();
        let _ = reader.read_line(&mut resp);
        if resp.contains("\"ok\":false") {
            return Err(format!("gaza-inputd error: {}", resp.trim()));
        }
        Ok(())
    }

    pub fn mouse_move(&self, x: i32, y: i32, w: i32, h: i32) -> Result<String, String> {
        if self.dry_run {
            return Ok(format!("[dry-run] Moved mouse to ({x}, {y})."));
        }
        let payload = json::obj(vec![
            ("op", Value::String("move".into())),
            ("x", Value::Number(x as f64)),
            ("y", Value::Number(y as f64)),
            ("w", Value::Number(w as f64)),
            ("h", Value::Number(h as f64)),
        ]);
        if self.send_daemon(&payload).is_ok() {
            return Ok(format!("Moved mouse to ({x}, {y})."));
        }
        if command_exists("ydotool") {
            let _ = Command::new("ydotool")
                .args(["mousemove", "--absolute", &x.to_string(), &y.to_string()])
                .status();
            return Ok(format!("Moved mouse to ({x}, {y}) via ydotool."));
        }
        Err("Neither gaza-inputd nor ydotool is available for mouse control.".into())
    }

    pub fn mouse_click(
        &self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        button: &str,
        clicks: u32,
    ) -> Result<String, String> {
        let clicks = clicks.clamp(1, 3);
        if self.dry_run {
            return Ok(format!("[dry-run] Clicked {button} button {clicks}x at ({x}, {y})."));
        }
        let payload = json::obj(vec![
            ("op", Value::String("click".into())),
            ("x", Value::Number(x as f64)),
            ("y", Value::Number(y as f64)),
            ("w", Value::Number(w as f64)),
            ("h", Value::Number(h as f64)),
            ("button", Value::String(button.to_string())),
            ("clicks", Value::Number(clicks as f64)),
        ]);
        if self.send_daemon(&payload).is_ok() {
            return Ok(format!("Clicked {button} button {clicks}x at ({x}, {y})."));
        }
        if command_exists("ydotool") {
            let _ = Command::new("ydotool")
                .args(["mousemove", "--absolute", &x.to_string(), &y.to_string()])
                .status();
            let code = match button.to_lowercase().as_str() {
                "right" => "0xC1",
                "middle" => "0xC2",
                _ => "0xC0",
            };
            for _ in 0..clicks {
                let _ = Command::new("ydotool").args(["click", code]).status();
                thread::sleep(Duration::from_millis(60));
            }
            return Ok(format!("Clicked {button} button {clicks}x at ({x}, {y}) via ydotool."));
        }
        Err("Neither gaza-inputd nor ydotool is available for clicking.".into())
    }

    pub fn mouse_drag(
        &self,
        x1: i32,
        y1: i32,
        x2: i32,
        y2: i32,
        w: i32,
        h: i32,
        button: &str,
    ) -> Result<String, String> {
        if self.dry_run {
            return Ok(format!("[dry-run] Dragged {button} from ({x1},{y1}) to ({x2},{y2})."));
        }
        let payload = json::obj(vec![
            ("op", Value::String("drag".into())),
            ("x1", Value::Number(x1 as f64)),
            ("y1", Value::Number(y1 as f64)),
            ("x2", Value::Number(x2 as f64)),
            ("y2", Value::Number(y2 as f64)),
            ("w", Value::Number(w as f64)),
            ("h", Value::Number(h as f64)),
            ("button", Value::String(button.to_string())),
            ("steps", Value::Number(24.0)),
        ]);
        if self.send_daemon(&payload).is_ok() {
            return Ok(format!("Dragged {button} from ({x1},{y1}) to ({x2},{y2})."));
        }
        Err("gaza-inputd is unavailable for mouse dragging.".into())
    }

    pub fn mouse_scroll(&self, x: i32, y: i32, w: i32, h: i32, dy: i32, dx: i32) -> Result<String, String> {
        if self.dry_run {
            return Ok(format!("[dry-run] Scrolled ({dx}, {dy}) at ({x}, {y})."));
        }
        let payload = json::obj(vec![
            ("op", Value::String("scroll".into())),
            ("x", Value::Number(x as f64)),
            ("y", Value::Number(y as f64)),
            ("w", Value::Number(w as f64)),
            ("h", Value::Number(h as f64)),
            ("dy", Value::Number(dy as f64)),
            ("dx", Value::Number(dx as f64)),
        ]);
        if self.send_daemon(&payload).is_ok() {
            return Ok(format!("Scrolled (dx={dx}, dy={dy}) at ({x}, {y})."));
        }
        Err("gaza-inputd is unavailable for scrolling.".into())
    }

    pub fn key_combo(&self, combo: &str) -> Result<String, String> {
        if self.dry_run {
            return Ok(format!("[dry-run] Pressed key combo '{combo}'."));
        }
        let payload = json::obj(vec![
            ("op", Value::String("key".into())),
            ("combo", Value::String(combo.to_string())),
        ]);
        if self.send_daemon(&payload).is_ok() {
            return Ok(format!("Pressed '{combo}'."));
        }
        Err("gaza-inputd is unavailable for key combos.".into())
    }

    /// Type arbitrary text (ASCII typed directly via uinput; non-ASCII like Arabic pasted via wl-copy + Ctrl+V).
    pub fn type_text(&self, text: &str, press_enter: bool) -> Result<String, String> {
        if self.dry_run {
            return Ok(format!("[dry-run] Typed '{}' (enter={press_enter}).", text));
        }
        let all_ascii = text.chars().all(|c| ascii_char_to_key(c).is_some());
        if all_ascii {
            let payload = json::obj(vec![
                ("op", Value::String("type".into())),
                ("text", Value::String(text.to_string())),
                ("enter", Value::Bool(press_enter)),
            ]);
            if self.send_daemon(&payload).is_ok() {
                return Ok(format!("Typed '{}'.", text));
            }
            if command_exists("ydotool") {
                let _ = Command::new("ydotool").args(["type", text]).status();
                if press_enter {
                    let _ = Command::new("ydotool").args(["key", "28:1", "28:0"]).status();
                }
                return Ok(format!("Typed '{}' via ydotool.", text));
            }
            return Err("Neither gaza-inputd nor ydotool is available for typing.".into());
        }

        // Multilingual / Unicode / Arabic path: copy to Wayland clipboard & paste with Ctrl+V
        if command_exists("wl-copy") {
            if let Ok(mut child) = Command::new("wl-copy")
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(text.as_bytes());
                }
                let _ = child.wait();
                thread::sleep(Duration::from_millis(80));
                let _ = self.key_combo("ctrl+v");
                if press_enter {
                    thread::sleep(Duration::from_millis(60));
                    let _ = self.key_combo("enter");
                }
                return Ok(format!("Typed Unicode text '{}'.", text));
            }
        }
        Err("Unable to type non-ASCII text (wl-copy unavailable).".into())
    }
}

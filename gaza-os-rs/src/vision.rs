//! Live Screen Vision, GNOME 50 Desktop State, Image JPEG Encoding, Base64, Stop Flag & Ollama Status.

use std::env;
use std::ffi::CString;
use std::fs;
use std::os::raw::{c_char, c_int};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::json::{self, Value};
use crate::voice::command_exists;

extern "C" {
    fn gaza_scale_image_to_jpeg(
        src_path: *const c_char,
        dst_path: *const c_char,
        max_w: c_int,
        quality: c_int,
        out_w: *mut c_int,
        out_h: *mut c_int,
    ) -> c_int;
}

/// Pure-Rust Base64 encoder (RFC 4648) — zero external crates.
pub fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

#[derive(Debug, Clone)]
pub struct DesktopState {
    pub screen_width: i32,
    pub screen_height: i32,
    pub cursor_x: i32,
    pub cursor_y: i32,
    pub focused_title: String,
    pub focused_class: String,
    pub windows_summary: String,
}

impl Default for DesktopState {
    fn default() -> Self {
        Self {
            screen_width: 1280,
            screen_height: 800,
            cursor_x: 640,
            cursor_y: 400,
            focused_title: String::new(),
            focused_class: String::new(),
            windows_summary: "(window list unavailable)".into(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct CapturedFrame {
    pub image_base64: String,
    pub mime_type: String,
    pub image_width: i32,
    pub image_height: i32,
    pub desktop: DesktopState,
}

pub fn runtime_dir() -> PathBuf {
    let base = env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
    let dir = PathBuf::from(base).join("gaza-ai");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn agent_stop_flag_path() -> PathBuf {
    runtime_dir().join("stop-agent")
}

pub fn clear_stop_flag() {
    let _ = fs::remove_file(agent_stop_flag_path());
}

pub fn request_agent_stop() {
    let _ = fs::write(agent_stop_flag_path(), "stop\n");
}

pub fn is_stop_requested() -> bool {
    agent_stop_flag_path().exists()
}

/// Extract the inner quoted string returned by `gdbus call` (e.g. `('{"width":1280...}',)`).
fn parse_gdbus_string_output(raw: &str) -> Option<String> {
    let s = raw.trim();
    let start = s.find('\'')?;
    let end = s.rfind('\'')?;
    if end <= start {
        return None;
    }
    let inner = &s[start + 1..end];
    // gdbus escapes single quotes as \' and backslashes as \\
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(next) = chars.next() {
                match next {
                    '\'' => out.push('\''),
                    '\\' => out.push('\\'),
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    other => {
                        out.push('\\');
                        out.push(other);
                    }
                }
            }
        } else {
            out.push(c);
        }
    }
    Some(out)
}

/// Query live screen size, cursor position, and open windows from the built-in GNOME 50 extension.
pub fn get_desktop_state() -> DesktopState {
    if !command_exists("gdbus") {
        return DesktopState::default();
    }
    let out = Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--dest",
            "org.gazaos.DesktopAgent",
            "--object-path",
            "/org/gazaos/DesktopAgent",
            "--method",
            "org.gazaos.DesktopAgent.GetDesktopState",
        ])
        .output();

    let Ok(output) = out else {
        return DesktopState::default();
    };
    if !output.status.success() {
        return DesktopState::default();
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let Some(json_str) = parse_gdbus_string_output(&stdout) else {
        return DesktopState::default();
    };
    let Ok(val) = json::parse(&json_str) else {
        return DesktopState::default();
    };

    let mut state = DesktopState::default();
    if let Some(w) = val.get("width").and_then(Value::as_i64) {
        if w > 0 {
            state.screen_width = w as i32;
        }
    }
    if let Some(h) = val.get("height").and_then(Value::as_i64) {
        if h > 0 {
            state.screen_height = h as i32;
        }
    }
    if let Some(cur) = val.get("cursor").and_then(Value::as_array) {
        if cur.len() >= 2 {
            state.cursor_x = cur[0].as_i64().unwrap_or(0) as i32;
            state.cursor_y = cur[1].as_i64().unwrap_or(0) as i32;
        }
    }
    state.focused_title = val
        .get("focused_title")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    state.focused_class = val
        .get("focused_class")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();

    if let Some(wins) = val.get("windows").and_then(Value::as_array) {
        let mut lines = Vec::new();
        for w in wins.iter().take(12) {
            let title = w.get("title").and_then(Value::as_str).unwrap_or("");
            let cls = w.get("wm_class").and_then(Value::as_str).unwrap_or("");
            let x = w.get("x").and_then(Value::as_i64).unwrap_or(0);
            let y = w.get("y").and_then(Value::as_i64).unwrap_or(0);
            let ww = w.get("width").and_then(Value::as_i64).unwrap_or(0);
            let hh = w.get("height").and_then(Value::as_i64).unwrap_or(0);
            let foc = if w.get("focused").and_then(Value::as_bool).unwrap_or(false) {
                " [FOCUSED]"
            } else {
                ""
            };
            lines.push(format!("- {cls}: \"{title}\" ({x},{y} {ww}x{hh}){foc}"));
        }
        if !lines.is_empty() {
            state.windows_summary = lines.join("\n");
        }
    }

    state
}

pub fn focus_window(query: &str) -> bool {
    if !command_exists("gdbus") || query.trim().is_empty() {
        return false;
    }
    Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--dest",
            "org.gazaos.DesktopAgent",
            "--object-path",
            "/org/gazaos/DesktopAgent",
            "--method",
            "org.gazaos.DesktopAgent.FocusWindow",
            query.trim(),
        ])
        .output()
        .map(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).contains("true"))
        .unwrap_or(false)
}

pub fn set_agent_indicator(active: bool, label: &str) {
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
            "org.gazaos.DesktopAgent.SetAgentStatus",
            if active { "true" } else { "false" },
            label,
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Capture the live desktop framebuffer (zero flash/popup via GNOME 50 GazaOS extension, with fallbacks)
/// and compress to a fast <=1280px JPEG for multimodal AI vision.
pub fn capture_live_screen() -> Result<CapturedFrame, String> {
    let desktop = get_desktop_state();
    let dir = runtime_dir();
    let raw_png = dir.join("live_frame.png");
    let jpg_path = dir.join("live_frame.jpg");
    let _ = fs::remove_file(&raw_png);
    let _ = fs::remove_file(&jpg_path);
    let raw_str = raw_png.to_string_lossy().to_string();

    let mut captured = false;

    // 1. Primary: Native GNOME 50 GazaOS Live Vision Extension (zero flash, zero dialog, includes cursor)
    if command_exists("gdbus") {
        if let Ok(out) = Command::new("gdbus")
            .args([
                "call",
                "--session",
                "--dest",
                "org.gazaos.DesktopAgent",
                "--object-path",
                "/org/gazaos/DesktopAgent",
                "--method",
                "org.gazaos.DesktopAgent.CaptureFrame",
                &raw_str,
            ])
            .output()
        {
            if out.status.success() && raw_png.exists() {
                captured = true;
            }
        }
    }

    // 2. Fallback: GNOME Shell Screenshot D-Bus
    if !captured && command_exists("gdbus") {
        if let Ok(out) = Command::new("gdbus")
            .args([
                "call",
                "--session",
                "--dest",
                "org.gnome.Shell.Screenshot",
                "--object-path",
                "/org/gnome/Shell/Screenshot",
                "--method",
                "org.gnome.Shell.Screenshot.Screenshot",
                "true",
                "false",
                &raw_str,
            ])
            .output()
        {
            if out.status.success() && raw_png.exists() {
                captured = true;
            }
        }
    }

    // 3. Fallback: gnome-screenshot or grim
    if !captured && command_exists("gnome-screenshot") {
        if Command::new("gnome-screenshot")
            .args(["-p", "-f", &raw_str])
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
            && raw_png.exists()
        {
            captured = true;
        }
    }
    if !captured && command_exists("grim") {
        if Command::new("grim")
            .arg(&raw_str)
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
            && raw_png.exists()
        {
            captured = true;
        }
    }

    if !captured || !raw_png.exists() {
        return Err(
            "Could not capture live desktop frame (ensure GazaOS GNOME extension is active)."
                .into(),
        );
    }

    // Scale & compress to JPEG via native GdkPixbuf (fast, ~80KB per frame)
    let c_src = CString::new(raw_str.clone()).unwrap_or_else(|_| CString::new("").unwrap());
    let c_dst = CString::new(jpg_path.to_string_lossy().as_ref())
        .unwrap_or_else(|_| CString::new("").unwrap());
    let mut img_w: c_int = desktop.screen_width;
    let mut img_h: c_int = desktop.screen_height;
    let scaled_ok = unsafe {
        gaza_scale_image_to_jpeg(c_src.as_ptr(), c_dst.as_ptr(), 1280, 78, &mut img_w, &mut img_h)
    };

    if scaled_ok == 1 && jpg_path.exists() {
        let bytes = fs::read(&jpg_path).map_err(|e| format!("Failed reading live JPEG: {e}"))?;
        return Ok(CapturedFrame {
            image_base64: base64_encode(&bytes),
            mime_type: "image/jpeg".into(),
            image_width: if img_w > 0 { img_w } else { desktop.screen_width },
            image_height: if img_h > 0 { img_h } else { desktop.screen_height },
            desktop,
        });
    }

    // Raw PNG fallback
    let bytes = fs::read(&raw_png).map_err(|e| format!("Failed reading live PNG: {e}"))?;
    Ok(CapturedFrame {
        image_base64: base64_encode(&bytes),
        mime_type: "image/png".into(),
        image_width: desktop.screen_width,
        image_height: desktop.screen_height,
        desktop,
    })
}

/// Check live Ollama installation, server health, and whether `model` is already downloaded.
pub fn check_ollama_status(ollama_url: &str, model: &str) -> (bool, String) {
    let installed = command_exists("ollama") || Path::new("/usr/local/bin/ollama").exists();
    let tags_url = format!("{}/api/tags", ollama_url.trim_end_matches('/'));
    let resp = Command::new("curl")
        .args(["-fsS", "--max-time", "2", &tags_url])
        .output();

    match resp {
        Ok(o) if o.status.success() => {
            let body = String::from_utf8_lossy(&o.stdout);
            let mut models = Vec::new();
            if let Ok(root) = json::parse(&body) {
                if let Some(arr) = root.get("models").and_then(Value::as_array) {
                    for m in arr {
                        if let Some(name) = m.get("name").and_then(Value::as_str) {
                            models.push(name.to_string());
                        }
                    }
                }
            }
            let target = model.trim().to_lowercase();
            let has_model = models.iter().any(|m| {
                let low = m.to_lowercase();
                low == target || low.starts_with(&format!("{target}:"))
            });
            if has_model {
                (
                    true,
                    format!(
                        "Ready — Ollama is running and '{}' is installed ({} model(s) available).",
                        model,
                        models.len()
                    ),
                )
            } else if models.is_empty() {
                (
                    false,
                    format!(
                        "Ollama is running, but no models are downloaded yet. Click 'Install & Pull Model' to download '{}'.",
                        model
                    ),
                )
            } else {
                (
                    false,
                    format!(
                        "Ollama is running (installed: {}), but '{}' is not pulled yet. Click 'Install & Pull Model'.",
                        models.join(", "),
                        model
                    ),
                )
            }
        }
        _ => {
            if installed {
                (
                    false,
                    format!(
                        "Ollama is installed, but server is not running on {ollama_url}. Click 'Install & Pull Model' to start it and pull '{model}'."
                    ),
                )
            } else {
                (
                    false,
                    format!(
                        "Ollama is not installed yet. Click 'Install & Pull Model' for automatic 1-click setup of Ollama + '{model}'."
                    ),
                )
            }
        }
    }
}

/// Launch a visible terminal window to install Ollama (if missing), start the service, and pull `model`.
pub fn launch_ollama_installer(model: &str) -> String {
    let clean_model: String = model
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '.' | '-' | '_' | '/'))
        .collect();
    let target = if clean_model.is_empty() {
        "gemma4:e4b".to_string()
    } else {
        clean_model
    };

    let script = format!(
        "echo '=== GazaOS Local Offline Ollama Setup ==='; \
         if ! command -v ollama >/dev/null 2>&1; then \
           echo '[1/3] Installing Ollama (official Linux installer)...'; \
           curl -fsSL https://ollama.com/install.sh | sh; \
         else \
           echo '[1/3] Ollama is already installed.'; \
         fi; \
         echo '[2/3] Ensuring Ollama service is running...'; \
         sudo systemctl enable --now ollama 2>/dev/null || (nohup ollama serve >/tmp/ollama-serve.log 2>&1 & sleep 2); \
         echo '[3/3] Downloading model: {target} (this may take a few minutes)...'; \
         ollama pull '{target}'; \
         echo ''; \
         echo 'Setup complete! Return to Gaza AI Settings and click Check Status.'; \
         read -rp 'Press Enter to close this window...'"
    );

    let terminals: &[(&str, &[&str])] = &[
        ("ptyxis", &["--", "bash", "-lc"]),
        ("gnome-terminal", &["--", "bash", "-lc"]),
        ("kgx", &["--", "bash", "-lc"]),
        ("x-terminal-emulator", &["-e", "bash", "-lc"]),
    ];

    for (bin, args) in terminals {
        if command_exists(bin) {
            let mut cmd = Command::new(bin);
            cmd.args(*args).arg(&script);
            if cmd.stdout(Stdio::null()).stderr(Stdio::null()).spawn().is_ok() {
                return format!("Opened terminal to install Ollama and pull '{target}'.");
            }
        }
    }

    format!("Run in terminal: curl -fsSL https://ollama.com/install.sh | sh && ollama pull {target}")
}

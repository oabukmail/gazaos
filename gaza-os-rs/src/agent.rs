//! GazaOS Autonomous Live-Vision Human Computer-Use & Conversational Agent
//!
//! Combines:
//! 1. Persistent multi-turn conversation memory (SQLite `conversation_turns` + `session_context`)
//! 2. Fast direct OS execution when mouse movement isn't needed (volume, folders, theme, apps, shell, web)
//! 3. Live Observe → Reason → Act → Verify loop with multimodal screen vision (Claude 5.6, Gemini Helium/4,
//!    OpenAI GPT-6.2/6.1 Terra, Ollama Gemma 4 Vision) + native Wayland `/dev/uinput` mouse/keyboard control!

use std::collections::BTreeMap;
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use crate::brain::{parse_builtin, AgentMessage, GazaAIBrain, ParsedIntent};
use crate::config::GazaAIConfig;
use crate::input::HumanInput;
use crate::json::Value;
use crate::memory::MemoryStore;
use crate::os_controller::{is_dangerous_command, ActionResult, OSController};
use crate::vision::{
    capture_live_screen, clear_stop_flag, focus_window, is_stop_requested, set_agent_indicator,
    CapturedFrame,
};
use crate::voice::command_exists;

pub const AGENT_SYSTEM_PROMPT: &str = r#"You are Gaza AI, an autonomous human-level operating system agent running natively inside GazaOS 26.04 LTS (Ubuntu 26.04 LTS + GNOME 50 Wayland).
You can SEE the user's live desktop screen (with the real mouse cursor and open windows) AND control the entire OS like a real human: moving the mouse, clicking, dragging, scrolling, typing, pressing shortcuts, opening terminals, searching the web, installing software, verifying results, fixing errors, and operating any GUI app (like Blender, GIMP, Firefox, LibreOffice, VS Code, Terminal).

CORE PRINCIPLES:
1. MULTILINGUAL: Understand ANY language (Arabic, English, French, Spanish, etc.) and always write your final "summary" in the user's language.
2. CONVERSATIONAL MEMORY: You receive recent conversation turns and recent file/folder/app paths. Resolve follow-ups naturally ("rename that folder to Test5", "now make the roof red", "close it").
3. BE SMART — FAST DIRECT TOOLS WHEN POSSIBLE, LIVE GUI CONTROL WHEN NEEDED:
   - If a task can be done faster & more reliably via direct shell/web/file tools (e.g., searching the web for a download URL, downloading & installing a .deb or apt/flatpak package, creating/renaming folders, verifying with `--version`), use `web_search`, `web_fetch`, `run_shell`, or `open_terminal_run` — AND always check the output/screen to verify there were no errors! If an error occurs, diagnose and fix it automatically.
   - If a task requires controlling a GUI application (e.g., modeling in Blender, clicking buttons in a browser, editing in GIMP, dismissing dialogs, watching an app window), use live GUI actions (`focus_window`, `mouse_click`, `mouse_drag`, `mouse_scroll`, `type_text`, `key_combo`, `wait`) while observing the live screen frame after every step!
   - For Blender 3D modeling: you can EITHER control Blender via mouse/keyboard shortcuts (Shift+A, G, S, R, E, Tab, middle-mouse drag to orbit) OR open Blender's Scripting workspace / run a Blender Python (`bpy`) script via `run_shell` or Blender's console while inspecting the live 3D viewport visually!
4. EXACT COORDINATES: All mouse `(x, y)` coordinates refer to the pixel dimensions of the live screen image provided (`image_width x image_height`).
5. SAFETY: Never execute destructive system wipes (`rm -rf /`, `mkfs`, `dd of=/dev/sd*`).

RETURN ONLY ONE VALID JSON OBJECT PER STEP (no markdown fences):
{"thought": "<brief 1-sentence plan of what you see and what you're doing next>", "action": "<tool_name>", "params": { ... }}

AVAILABLE TOOLS:
Live Human GUI Control (Wayland /dev/uinput + GNOME 50):
- "mouse_move":    {"x": 640, "y": 400}
- "mouse_click":   {"x": 640, "y": 400, "button": "left|right|middle", "clicks": 1}
- "mouse_drag":    {"x1": 400, "y1": 300, "x2": 700, "y2": 500, "button": "left|right|middle"}
- "mouse_scroll":  {"x": 640, "y": 400, "dy": -3, "dx": 0}
- "type_text":     {"text": "hello world", "press_enter": true}
- "key_combo":     {"keys": "ctrl+shift+t"}  (examples: "enter", "escape", "tab", "super", "shift+a", "ctrl+c", "ctrl+v", "alt+f4", "g", "x")
- "focus_window":  {"target": "blender"}
- "wait":          {"seconds": 2}

Direct OS, Terminal, Files & Web Research Tools:
- "web_search":        {"query": "google chrome ubuntu deb download official"}
- "web_fetch":         {"url": "https://..."}
- "run_shell":         {"command": "wget -qO /tmp/chrome.deb https://... && sudo apt-get install -y /tmp/chrome.deb"}
- "open_terminal_run": {"command": "sudo apt update && sudo apt install -y blender"}
- "open_app":          {"app": "firefox"}
- "close_app":         {"app": "firefox"}
- "open_url":          {"url": "https://..."}
- "create_folder":     {"name": "Test1", "location": "desktop|home|documents|downloads"}
- "rename_path":       {"from": "that", "to": "Test5"}
- "set_theme":         {"mode": "dark|light"}
- "set_volume":        {"level": 60} or {"mode": "up|down|mute|unmute"}
- "set_brightness":    {"level": 70} or {"mode": "up|down"}
- "remember_fact":     {"fact": "..."}
- "recall_facts":      {"query": "..."}
- "smart_mode":        {"mode": "coding|design|study|focus|normal"}
- "os_doctor":         {"heal": false}  (set heal=true to auto-repair system issues)
- "privacy_shield":    {"enable": true} (1-click 100% offline local Ollama + mic mute)
- "live_subtitles":    {"state": "start|stop|toggle", "lang": "ar"}
- "translate_screen":  {"lang": "ar"}
- "teach_skill":       {"mode": "start|stop", "name": "daily setup"}
- "run_skill":         {"name": "daily setup"}
- "semantic_search":   {"query": "invoice or database code"}
- "organize_downloads": {}
- "analyze_clipboard": {}
- "query_recall":      {"query": "terminal error or website"}

Completion (MUST call when the user's goal is achieved or to answer conversationally):
- "done": {"summary": "<clear friendly answer in the user's language explaining what you did or verified>"}
"#;

#[derive(Debug, Clone)]
pub struct AgentRunResult {
    pub ok: bool,
    pub action: String,
    pub message: String,
    pub steps_taken: usize,
}

/// Live DuckDuckGo Lite web search returning real titles, URLs & snippets (zero crates).
pub fn live_web_search(query: &str) -> String {
    let encoded: String = query
        .trim()
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            b' ' => "+".to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect();
    let url = format!("https://lite.duckduckgo.com/lite/?q={encoded}");
    let out = Command::new("curl")
        .args([
            "-fsSL",
            "--max-time",
            "12",
            "-A",
            "Mozilla/5.0 (X11; Linux x86_64; rv:136.0) Gecko/20100101 Firefox/136.0",
            &url,
        ])
        .output();
    let Ok(output) = out else {
        return "Web search failed (curl unavailable).".into();
    };
    if !output.status.success() {
        return format!(
            "Web search HTTP failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    let html = String::from_utf8_lossy(&output.stdout);
    let results = parse_ddg_lite_html(&html);
    if results.is_empty() {
        let plain = strip_html_tags(&html);
        plain.chars().take(1800).collect()
    } else {
        results.join("\n\n")
    }
}

pub fn live_web_fetch(url: &str) -> String {
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return "Invalid URL (must start with http:// or https://).".into();
    }
    let out = Command::new("curl")
        .args([
            "-fsSL",
            "--max-time",
            "15",
            "-A",
            "Mozilla/5.0 (X11; Linux x86_64; rv:136.0) Gecko/20100101 Firefox/136.0",
            url,
        ])
        .output();
    let Ok(output) = out else {
        return "Failed invoking curl.".into();
    };
    if !output.status.success() {
        return format!(
            "Failed fetching {url}: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    let text = strip_html_tags(&String::from_utf8_lossy(&output.stdout));
    text.chars().take(4000).collect()
}

pub fn strip_html_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len() / 2);
    let mut in_tag = false;
    let mut in_script = false;
    let lower = html.to_lowercase();
    let bytes = html.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if !in_tag && lower[i..].starts_with("<script") {
            in_script = true;
        }
        if in_script {
            if let Some(pos) = lower[i..].find("</script>") {
                i += pos + 9;
                in_script = false;
                continue;
            } else {
                break;
            }
        }
        let ch = html[i..].chars().next().unwrap_or(' ');
        i += ch.len_utf8();
        match ch {
            '<' => {
                in_tag = true;
                out.push(' ');
            }
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    let cleaned = out
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ");
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn parse_ddg_lite_html(html: &str) -> Vec<String> {
    let mut items = Vec::new();
    let mut cursor = 0usize;
    while items.len() < 7 {
        let Some(rel) = html[cursor..].find("class=\"result-link\"") else {
            break;
        };
        let pos = cursor + rel;
        let window_start = pos.saturating_sub(240);
        let href = html[window_start..pos]
            .rfind("href=\"")
            .and_then(|h| {
                let s = window_start + h + 6;
                html[s..].find('"').map(|e| &html[s..s + e])
            })
            .unwrap_or("");
        let title = html[pos..]
            .find('>')
            .and_then(|gt| {
                let s = pos + gt + 1;
                html[s..].find("</a>").map(|e| strip_html_tags(&html[s..s + e]))
            })
            .unwrap_or_default();
        let snippet = html[pos..]
            .find("class=\"result-snippet\"")
            .and_then(|sr| {
                let sp = pos + sr;
                html[sp..].find('>').and_then(|gt| {
                    let s = sp + gt + 1;
                    html[s..].find("</td>").map(|e| strip_html_tags(&html[s..s + e]))
                })
            })
            .unwrap_or_default();
        if !title.is_empty() {
            items.push(format!("{}. {}\n   URL: {}\n   {}", items.len() + 1, title, href, snippet));
        }
        cursor = pos + 20;
    }
    items
}

/// Decides if a user request is a purely context-free hardware/settings toggle that needs ZERO
/// LLM reasoning or conversational context (e.g. "mute", "dark mode", "set volume to 60").
/// Conversational, pronoun ("that", "it"), file/folder, install, and GUI requests NEVER get
/// hijacked here when an LLM is configured!
pub fn is_fast_direct_intent(utterance: &str) -> Option<ParsedIntent> {
    let low = utterance.trim().to_lowercase();
    let conversational_or_complex = [
        " and ",
        " then ",
        " it",
        " that",
        " this",
        " them",
        " those",
        "folder",
        "directory",
        "file",
        "rename",
        "create",
        "delete",
        "move ",
        "install ",
        "download ",
        "blender",
        "create a model",
        "3d model",
        "click ",
        "type ",
        "scroll ",
        "drag ",
        "on screen",
        "my screen",
        "what do you see",
        "fix the error",
        "check if",
        "search for ",
        "ثم ",
        "ثبت ",
        "نزل ",
        "مجلد",
        "ملف",
    ];
    if conversational_or_complex.iter().any(|m| low.contains(m)) {
        return None;
    }

    let intent = parse_builtin(utterance);
    if matches!(
        intent.action.as_str(),
        "set_volume"
            | "set_brightness"
            | "set_theme"
            | "set_wifi"
            | "set_bluetooth"
            | "lock_screen"
            | "take_screenshot"
            | "media_control"
            | "tell_time"
            | "system_status"
            | "change_hotword"
            | "set_silence_timeout"
            | "set_language"
            | "set_provider"
            | "smart_mode"
            | "privacy_shield"
            | "os_doctor"
            | "live_subtitles"
            | "organize_downloads"
    ) {
        Some(intent)
    } else {
        None
    }
}

/// Scale image pixel `(ix, iy)` back to real monitor pixel `(sx, sy)`.
pub fn scale_image_to_screen(ix: i32, iy: i32, frame: Option<&CapturedFrame>) -> (i32, i32, i32, i32) {
    let Some(f) = frame else {
        return (ix, iy, 1280, 800);
    };
    let sw = f.desktop.screen_width.max(1);
    let sh = f.desktop.screen_height.max(1);
    let iw = f.image_width.max(1);
    let ih = f.image_height.max(1);
    let sx = ((ix as f64) * (sw as f64) / (iw as f64)).round() as i32;
    let sy = ((iy as f64) * (sh as f64) / (ih as f64)).round() as i32;
    (sx.clamp(0, sw), sy.clamp(0, sh), sw, sh)
}

/// Best-effort extraction of created/moved path from shell commands like `mkdir -p ~/Test1` or `mv ~/Test1 ~/Test5`
/// so session_context stays synchronized even when the LLM uses `run_shell` instead of `create_folder`.
fn extract_shell_last_path(cmd: &str) -> Option<String> {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/home/gaza".into());
    for part in cmd.split("&&").chain(cmd.split(';')) {
        let tokens: Vec<&str> = part.split_whitespace().collect();
        if tokens.is_empty() {
            continue;
        }
        let bin = tokens[0];
        if bin == "mkdir" || bin == "mv" || bin == "touch" {
            if let Some(last_arg) = tokens.iter().rev().find(|t| !t.starts_with('-')) {
                let cleaned = last_arg.trim_matches(|c: char| "\"'".contains(c));
                if !cleaned.is_empty() && cleaned != bin {
                    let expanded = if let Some(rest) = cleaned.strip_prefix("~/") {
                        format!("{home}/{rest}")
                    } else if cleaned.starts_with("$HOME/") {
                        format!("{home}/{}", &cleaned[6..])
                    } else {
                        cleaned.to_string()
                    };
                    return Some(expanded);
                }
            }
        }
    }
    None
}

pub struct AgentExecutor {
    pub config: GazaAIConfig,
    pub memory: MemoryStore,
    pub brain: GazaAIBrain,
    pub controller: OSController,
    pub input: HumanInput,
    pub dry_run: bool,
}

impl AgentExecutor {
    pub fn new(config: GazaAIConfig, memory: MemoryStore, dry_run: bool) -> Self {
        let brain = GazaAIBrain::new(config.clone(), Some(memory.clone()));
        let controller = OSController::new(config.clone(), Some(memory.clone()), None, dry_run);
        let input = HumanInput::new(dry_run);
        Self {
            config,
            memory,
            brain,
            controller,
            input,
            dry_run,
        }
    }

    /// Execute any user request: instant direct OS action ONLY for context-free hardware toggles;
    /// full conversational LLM + live-vision human computer-use loop for everything else when an LLM
    /// is configured, with full offline conversational fallback when no LLM is configured.
    pub fn execute_request<F>(&mut self, utterance: &str, mut on_progress: F) -> AgentRunResult
    where
        F: FnMut(&str),
    {
        let text = utterance.trim();
        if text.is_empty() {
            return AgentRunResult {
                ok: true,
                action: "reply".into(),
                message: "I'm listening — how can I help?".into(),
                steps_taken: 0,
            };
        }

        // 1. Purely context-free hardware toggles (mute, volume, brightness, theme, time) execute instantly
        if let Some(direct) = is_fast_direct_intent(text) {
            on_progress(&format!("Running fast OS action: {}", direct.action));
            let res = self.controller.execute(&direct.action, &direct.params, false);
            self.memory.record_conversation_turn(text, &res.message);
            return AgentRunResult {
                ok: res.ok,
                action: res.action,
                message: res.message,
                steps_taken: 1,
            };
        }

        // 2. When an LLM is configured & computer-use is enabled, run the conversational live-vision agent!
        if self.config.computer_use_enabled && self.brain.has_configured_llm() {
            return self.run_autonomous_loop(text, &mut on_progress);
        }

        // 3. Offline / single-turn conversational fallback (uses persistent history + session_context)
        let history = self
            .memory
            .recent_conversation_turns(self.config.conversation_history_turns);
        let intent = self.brain.parse_with_history(text, &history);
        let res = self.controller.execute(&intent.action, &intent.params, false);
        self.memory.record_conversation_turn(text, &res.message);
        AgentRunResult {
            ok: res.ok,
            action: res.action,
            message: res.message,
            steps_taken: 1,
        }
    }

    pub fn run_autonomous_loop<F>(&mut self, goal: &str, on_progress: &mut F) -> AgentRunResult
    where
        F: FnMut(&str),
    {
        clear_stop_flag();
        if !self.dry_run {
            set_agent_indicator(true, "Observing screen...");
        }

        let ctx_block = self.brain.build_memory_context_block();
        let system_prompt = if ctx_block.is_empty() {
            AGENT_SYSTEM_PROMPT.to_string()
        } else {
            format!("{AGENT_SYSTEM_PROMPT}\n\nPERSISTENT USER CONTEXT:\n{ctx_block}")
        };

        // Load persistent multi-turn conversation history so follow-ups ("rename that folder to Test5") ALWAYS work!
        let prior_turns = self.memory.recent_conversation_turns(10);
        let mut messages: Vec<AgentMessage> = Vec::new();
        let mut recent_transcript_lines: Vec<String> = Vec::new();
        for (u, a) in &prior_turns {
            messages.push(AgentMessage {
                role: "user".into(),
                text: u.clone(),
                frame: None,
            });
            messages.push(AgentMessage {
                role: "assistant".into(),
                text: a.clone(),
                frame: None,
            });
            recent_transcript_lines.push(format!("User: {u}\nAssistant: {a}"));
        }
        let recent_transcript = if recent_transcript_lines.is_empty() {
            String::new()
        } else {
            format!(
                "RECENT CONVERSATION HISTORY (use this to resolve 'that folder', 'it', etc.):\n{}\n\n",
                recent_transcript_lines.join("\n")
            )
        };

        let max_steps = self.config.agent_max_steps.clamp(3, 60);
        let mut last_observation = String::new();
        let mut final_msg = String::new();
        let mut executed_log: Vec<String> = Vec::new();
        let mut steps_taken = 0usize;

        for step in 1..=max_steps {
            if is_stop_requested() {
                final_msg = format!("Stopped by user after {} step(s).", step - 1);
                break;
            }
            steps_taken = step;

            // Observe live screen (gracefully proceeds even if headless/dry-run)
            let live_frame = if self.dry_run {
                None
            } else {
                capture_live_screen().ok()
            };

            let screen_desc = if let Some(ref f) = live_frame {
                format!(
                    "Live screen image: {}x{} (real monitor {}x{}), cursor at ({}, {}), focused: '{}' ({}).\nOpen windows:\n{}",
                    f.image_width,
                    f.image_height,
                    f.desktop.screen_width,
                    f.desktop.screen_height,
                    f.desktop.cursor_x,
                    f.desktop.cursor_y,
                    f.desktop.focused_title,
                    f.desktop.focused_class,
                    f.desktop.windows_summary
                )
            } else {
                "Live desktop framebuffer unavailable in current session; use shell/web/file tools directly.".into()
            };

            let step_prompt = if step == 1 {
                format!(
                    "{recent_transcript}USER REQUEST: {goal}\n\nCURRENT LIVE DESKTOP STATE (Step 1/{max_steps}):\n{screen_desc}\n\nDecide the next single JSON action."
                )
            } else {
                format!(
                    "STEP {step}/{max_steps} OBSERVATION:\nPrevious tool result: {last_observation}\n\nUPDATED LIVE DESKTOP STATE:\n{screen_desc}\n\nContinue toward USER REQUEST: \"{goal}\". If completed, call action \"done\" with a concise summary."
                )
            };

            // Keep only the latest live frame attached to avoid bloating multi-turn vision payloads
            for prev in &mut messages {
                prev.frame = None;
            }
            messages.push(AgentMessage {
                role: "user".into(),
                text: step_prompt,
                frame: live_frame.clone(),
            });

            let status_txt = format!("Step {step}/{max_steps}: Thinking...");
            on_progress(&status_txt);
            if !self.dry_run {
                set_agent_indicator(true, &format!("Step {step}/{max_steps}"));
            }

            let intent = match self.brain.query_agent_step(&system_prompt, &messages) {
                Ok(it) => it,
                Err(err) => {
                    if !self.dry_run {
                        set_agent_indicator(false, "");
                    }
                    self.memory.record_conversation_turn(goal, &err);
                    return AgentRunResult {
                        ok: false,
                        action: "error".into(),
                        message: err,
                        steps_taken,
                    };
                }
            };

            let thought = intent
                .params
                .get("_thought")
                .and_then(Value::as_str)
                .unwrap_or("");
            if !thought.is_empty() {
                on_progress(&format!("Step {step}/{max_steps} [{}]: {thought}", intent.action));
            } else {
                on_progress(&format!("Step {step}/{max_steps}: {}", intent.action));
            }

            let action_summary = format!(
                "{{\"action\":{},\"params\":{}}}",
                Value::String(intent.action.clone()).to_json_string(),
                Value::Object(intent.params.clone()).to_json_string()
            );
            messages.push(AgentMessage {
                role: "assistant".into(),
                text: action_summary,
                frame: None,
            });

            if intent.action == "done" || intent.action == "reply" {
                final_msg = intent
                    .params
                    .get("summary")
                    .or_else(|| intent.params.get("text"))
                    .and_then(Value::as_str)
                    .unwrap_or("Done.")
                    .to_string();
                break;
            }

            last_observation = self.execute_agent_tool(&intent.action, &intent.params, live_frame.as_ref());
            executed_log.push(format!(
                "{} -> {}",
                intent.action,
                truncate_str(&last_observation, 120)
            ));
            on_progress(&format!("Step {step}/{max_steps} result: {}", truncate_str(&last_observation, 180)));

            // Small human settle pause after GUI actions so the live screen updates before next capture
            if !self.dry_run
                && matches!(
                    intent.action.as_str(),
                    "mouse_click" | "mouse_drag" | "type_text" | "key_combo" | "open_app" | "open_terminal_run" | "focus_window"
                )
            {
                thread::sleep(Duration::from_millis(650));
            }
        }

        if !self.dry_run {
            set_agent_indicator(false, "");
        }
        clear_stop_flag();

        if final_msg.is_empty() {
            final_msg = format!(
                "Completed {steps_taken} steps. Latest observation: {}",
                truncate_str(&last_observation, 240)
            );
        }

        let stored_reply = if executed_log.is_empty() {
            final_msg.clone()
        } else {
            format!("{} [Actions: {}]", final_msg, executed_log.join("; "))
        };
        self.memory.record_conversation_turn(goal, &stored_reply);
        AgentRunResult {
            ok: true,
            action: "agent".into(),
            message: final_msg,
            steps_taken,
        }
    }

    pub fn execute_agent_tool(
        &mut self,
        action: &str,
        params: &BTreeMap<String, Value>,
        frame: Option<&CapturedFrame>,
    ) -> String {
        match action {
            "mouse_move" => {
                let ix = params.get("x").and_then(Value::as_i64).unwrap_or(0) as i32;
                let iy = params.get("y").and_then(Value::as_i64).unwrap_or(0) as i32;
                let (sx, sy, sw, sh) = scale_image_to_screen(ix, iy, frame);
                self.input.mouse_move(sx, sy, sw, sh).unwrap_or_else(|e| e)
            }
            "mouse_click" => {
                let ix = params.get("x").and_then(Value::as_i64).unwrap_or(0) as i32;
                let iy = params.get("y").and_then(Value::as_i64).unwrap_or(0) as i32;
                let btn = params.get("button").and_then(Value::as_str).unwrap_or("left");
                let clicks = params.get("clicks").and_then(Value::as_i64).unwrap_or(1) as u32;
                let (sx, sy, sw, sh) = scale_image_to_screen(ix, iy, frame);
                self.input
                    .mouse_click(sx, sy, sw, sh, btn, clicks)
                    .unwrap_or_else(|e| e)
            }
            "mouse_drag" => {
                let x1 = params.get("x1").and_then(Value::as_i64).unwrap_or(0) as i32;
                let y1 = params.get("y1").and_then(Value::as_i64).unwrap_or(0) as i32;
                let x2 = params.get("x2").and_then(Value::as_i64).unwrap_or(0) as i32;
                let y2 = params.get("y2").and_then(Value::as_i64).unwrap_or(0) as i32;
                let btn = params.get("button").and_then(Value::as_str).unwrap_or("left");
                let (sx1, sy1, sw, sh) = scale_image_to_screen(x1, y1, frame);
                let (sx2, sy2, _, _) = scale_image_to_screen(x2, y2, frame);
                self.input
                    .mouse_drag(sx1, sy1, sx2, sy2, sw, sh, btn)
                    .unwrap_or_else(|e| e)
            }
            "mouse_scroll" => {
                let ix = params.get("x").and_then(Value::as_i64).unwrap_or(640) as i32;
                let iy = params.get("y").and_then(Value::as_i64).unwrap_or(400) as i32;
                let dy = params.get("dy").and_then(Value::as_i64).unwrap_or(-3) as i32;
                let dx = params.get("dx").and_then(Value::as_i64).unwrap_or(0) as i32;
                let (sx, sy, sw, sh) = scale_image_to_screen(ix, iy, frame);
                self.input
                    .mouse_scroll(sx, sy, sw, sh, dy, dx)
                    .unwrap_or_else(|e| e)
            }
            "type_text" => {
                let text = params.get("text").and_then(Value::as_str).unwrap_or("");
                let enter = params.get("press_enter").and_then(Value::as_bool).unwrap_or(false);
                self.input.type_text(text, enter).unwrap_or_else(|e| e)
            }
            "key_combo" => {
                let keys = params
                    .get("keys")
                    .or_else(|| params.get("combo"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                self.input.key_combo(keys).unwrap_or_else(|e| e)
            }
            "focus_window" => {
                let target = params.get("target").and_then(Value::as_str).unwrap_or("");
                if self.dry_run {
                    format!("[dry-run] Focused window '{target}'.")
                } else if focus_window(target) {
                    format!("Focused window matching '{target}'.")
                } else {
                    format!("No open window matched '{target}'.")
                }
            }
            "wait" => {
                let secs = params.get("seconds").and_then(Value::as_i64).unwrap_or(2).clamp(1, 15);
                if !self.dry_run {
                    thread::sleep(Duration::from_secs(secs as u64));
                }
                format!("Waited {secs} second(s).")
            }
            "web_search" => {
                let q = params.get("query").and_then(Value::as_str).unwrap_or("");
                if self.dry_run {
                    format!("[dry-run] Searched web for '{q}'.")
                } else {
                    live_web_search(q)
                }
            }
            "web_fetch" => {
                let url = params.get("url").and_then(Value::as_str).unwrap_or("");
                if self.dry_run {
                    format!("[dry-run] Fetched '{url}'.")
                } else {
                    live_web_fetch(url)
                }
            }
            "run_shell" => {
                let cmd = params.get("command").and_then(Value::as_str).unwrap_or("").trim();
                if cmd.is_empty() {
                    return "No shell command provided.".into();
                }
                if is_dangerous_command(cmd) {
                    return format!("Blocked destructive command '{cmd}' for safety.");
                }
                if self.dry_run {
                    return format!("[dry-run] Executed shell: {cmd}");
                }
                match Command::new("bash").args(["-lc", cmd]).output() {
                    Ok(o) => {
                        let rc = o.status.code().unwrap_or(-1);
                        if rc == 0 {
                            if let Some(p) = extract_shell_last_path(cmd) {
                                self.memory.set_context("last_path", &p);
                                if std::path::Path::new(&p).is_dir() {
                                    self.memory.set_context("last_folder", &p);
                                }
                            }
                        }
                        let stdout = String::from_utf8_lossy(&o.stdout);
                        let stderr = String::from_utf8_lossy(&o.stderr);
                        let combined = format!("exit_code={rc}\nSTDOUT:\n{}\nSTDERR:\n{}", stdout.trim(), stderr.trim());
                        truncate_str(&combined, 2500)
                    }
                    Err(e) => format!("Failed executing shell command: {e}"),
                }
            }
            "open_terminal_run" => {
                let cmd = params.get("command").and_then(Value::as_str).unwrap_or("").trim();
                if cmd.is_empty() {
                    return "No command provided for terminal.".into();
                }
                if is_dangerous_command(cmd) {
                    return format!("Blocked destructive terminal command '{cmd}' for safety.");
                }
                if self.dry_run {
                    return format!("[dry-run] Opened visible terminal running: {cmd}");
                }
                let wrapped = format!("{cmd}; echo ''; echo '[Gaza AI: command finished with exit '$?']'; exec bash");
                for (bin, args) in [
                    ("ptyxis", &["--", "bash", "-lc"][..]),
                    ("gnome-terminal", &["--", "bash", "-lc"][..]),
                    ("x-terminal-emulator", &["-e", "bash", "-lc"][..]),
                ] {
                    if command_exists(bin) {
                        if Command::new(bin)
                            .args(args)
                            .arg(&wrapped)
                            .stdout(Stdio::null())
                            .stderr(Stdio::null())
                            .spawn()
                            .is_ok()
                        {
                            return format!("Opened visible terminal ({bin}) executing: {cmd}");
                        }
                    }
                }
                "Could not launch a graphical terminal emulator.".into()
            }
            _ => {
                let res: ActionResult = self.controller.execute(action, params, false);
                res.message
            }
        }
    }
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    let mut out: String = s.chars().take(max_chars).collect();
    if s.chars().count() > max_chars {
        out.push_str("...");
    }
    out
}

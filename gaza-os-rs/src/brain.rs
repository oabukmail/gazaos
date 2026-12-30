//! Pluggable Multilingual Multi-Turn AI Brain — Claude 5.6, Gemini Helium / 4, OpenAI GPT-6.2, Ollama Gemma 4 / Qwen 4 & Offline NLU.

use std::collections::BTreeMap;
use std::io::Write;
use std::process::{Command, Stdio};

use crate::config::GazaAIConfig;
use crate::json::{self, Value};
use crate::memory::MemoryStore;
use crate::vision::{check_ollama_status, CapturedFrame};
use crate::voice::normalize_speech;

/// Message turn passed to the multimodal computer-use agent.
#[derive(Debug, Clone)]
pub struct AgentMessage {
    pub role: String, // "user" | "assistant"
    pub text: String,
    pub frame: Option<CapturedFrame>,
}

pub const SYSTEM_PROMPT: &str = r#"You are Gaza AI, the native Rust continuous-conversation voice operating system assistant built into GazaOS 26.04 LTS (Ubuntu 26.04 + GNOME 50).
MULTILINGUAL RULE: Understand requests in ANY human language (Arabic, English, French, Spanish, German, Turkish, Chinese, Japanese, Russian, Urdu, Hindi, etc.). Whenever you return a spoken "reply" text, ALWAYS reply in the SAME language the user spoke.
CONTINUOUS CONVERSATION RULE: You receive prior turns and session context (like last_folder, last_path, last_app) so you resolve follow-ups like "rename that folder to Test5", "close it", "make it louder", etc.
Convert the user's request into a single JSON object specifying an OS action:
- {"action": "open_app", "params": {"app": "<app name>"}}
- {"action": "close_app", "params": {"app": "<app name>"}}
- {"action": "create_folder", "params": {"name": "<folder name or path>", "location": "<optional: desktop|home|documents|downloads>"}}
- {"action": "rename_path", "params": {"from": "<old path or 'that'>", "to": "<new name or path>"}}
- {"action": "delete_path", "params": {"path": "<path or 'that'>"}}
- {"action": "set_volume", "params": {"mode": "up|down|mute|unmute"} or {"level": 0..100}}
- {"action": "media_control", "params": {"command": "play|pause|play-pause|next|previous|stop"}}
- {"action": "set_brightness", "params": {"mode": "up|down"} or {"level": 5..100}}
- {"action": "set_theme", "params": {"mode": "dark|light"}}
- {"action": "set_wifi", "params": {"state": "on|off"}}
- {"action": "set_bluetooth", "params": {"state": "on|off"}}
- {"action": "lock_screen", "params": {}}
- {"action": "take_screenshot", "params": {}}
- {"action": "web_search", "params": {"query": "<search query>"}}
- {"action": "open_url", "params": {"url": "<https://...>"}}
- {"action": "find_file", "params": {"query": "<filename>", "open_first": false}}
- {"action": "system_status", "params": {}}
- {"action": "tell_time", "params": {}}
- {"action": "power_action", "params": {"mode": "suspend|reboot|shutdown"}}
- {"action": "change_hotword", "params": {"hotword": "<new wake phrase>"}}
- {"action": "set_silence_timeout", "params": {"seconds": 10}}
- {"action": "set_language", "params": {"language": "auto|ar|en|fr|es|de|..."}}
- {"action": "set_provider", "params": {"provider": "auto|claude|gemini|openai|ollama|builtin"}}
- {"action": "remember_fact", "params": {"key": "<short_key>", "fact": "<fact to store>"}}
- {"action": "recall_facts", "params": {"query": "<topic>"}}
- {"action": "run_command", "params": {"command": "<safe bash command>"}}
- {"action": "reply", "params": {"text": "<concise spoken reply in the user's language>"}}

Return ONLY valid JSON with keys "action" and "params". No markdown fences."#;

#[derive(Debug, Clone)]
pub struct ParsedIntent {
    pub action: String,
    pub params: BTreeMap<String, Value>,
    pub source: String,
}

impl ParsedIntent {
    pub fn simple(action: &str, pairs: Vec<(&str, Value)>, source: &str) -> Self {
        let mut map = BTreeMap::new();
        for (k, v) in pairs {
            map.insert(k.to_string(), v);
        }
        Self {
            action: action.to_string(),
            params: map,
            source: source.to_string(),
        }
    }
}

pub struct GazaAIBrain {
    pub config: GazaAIConfig,
    pub memory: Option<MemoryStore>,
}

impl GazaAIBrain {
    pub fn new(config: GazaAIConfig, memory: Option<MemoryStore>) -> Self {
        Self { config, memory }
    }

    pub fn has_configured_llm(&self) -> bool {
        match self.config.ai_provider.to_lowercase().as_str() {
            "builtin" => false,
            "claude" => !self.config.effective_claude_key().is_empty(),
            "gemini" => !self.config.effective_gemini_key().is_empty(),
            "openai" => !self.config.effective_openai_key().is_empty(),
            "ollama" => true,
            _ => {
                !self.config.effective_claude_key().is_empty()
                    || !self.config.effective_gemini_key().is_empty()
                    || !self.config.effective_openai_key().is_empty()
                    || check_ollama_status(&self.config.ollama_url, &self.config.ollama_model).0
            }
        }
    }

    pub fn build_memory_context_block(&self) -> String {
        let mut extra = Vec::new();
        if self.config.speech_language != "auto" {
            extra.push(format!(
                "Preferred User Language: {} (still understand any language spoken).",
                self.config.speech_language
            ));
        }
        if let Some(ref mem) = self.memory {
            if let Some(p) = mem.get_context("last_path") {
                extra.push(format!("Most recent file/folder referenced: {p}"));
            }
            if let Some(f) = mem.get_context("last_folder") {
                extra.push(format!("Most recent folder created/modified: {f}"));
            }
            if let Some(a) = mem.get_context("last_app") {
                extra.push(format!("Most recent app opened: {a}"));
            }
            let facts = mem.list_facts(10);
            if !facts.is_empty() {
                extra.push("User Personal Knowledge:".to_string());
                for f in facts {
                    extra.push(format!("- {}: {}", f.key, f.value));
                }
            }
            let habits = mem.learn_time_habits(self.config.min_habit_occurrences);
            if !habits.is_empty() {
                extra.push("Learned User Habits:".to_string());
                for h in habits.into_iter().take(5) {
                    extra.push(format!("- {}", h.summary));
                }
            }
        }
        extra.join("\n")
    }

    pub fn build_system_prompt(&self) -> String {
        let ctx = self.build_memory_context_block();
        if ctx.is_empty() {
            SYSTEM_PROMPT.to_string()
        } else {
            format!("{SYSTEM_PROMPT}\n\n{ctx}")
        }
    }

    /// Build multi-turn Anthropic Claude Messages API JSON payload (supports Claude 5.6 / Opus 5.6 / Fable 5.2 / Haiku 5.5).
    pub fn build_claude_payload(&self, utterance: &str, history: &[(String, String)]) -> Value {
        let mut messages = Vec::new();
        for (u, a) in history {
            messages.push(json::obj(vec![
                ("role", Value::String("user".into())),
                ("content", Value::String(u.clone())),
            ]));
            messages.push(json::obj(vec![
                ("role", Value::String("assistant".into())),
                ("content", Value::String(a.clone())),
            ]));
        }
        messages.push(json::obj(vec![
            ("role", Value::String("user".into())),
            ("content", Value::String(utterance.to_string())),
        ]));

        json::obj(vec![
            ("model", Value::String(self.config.claude_model.clone())),
            ("max_tokens", Value::Number(1024.0)),
            ("system", Value::String(self.build_system_prompt())),
            ("messages", Value::Array(messages)),
        ])
    }

    /// Build multimodal Claude Messages API payload for the live-vision computer-use agent.
    pub fn build_claude_vision_payload(
        &self,
        system_prompt: &str,
        messages: &[AgentMessage],
    ) -> Value {
        let mut api_msgs = Vec::new();
        for m in messages {
            if let Some(ref frame) = m.frame {
                let blocks = vec![
                    json::obj(vec![
                        ("type", Value::String("image".into())),
                        (
                            "source",
                            json::obj(vec![
                                ("type", Value::String("base64".into())),
                                ("media_type", Value::String(frame.mime_type.clone())),
                                ("data", Value::String(frame.image_base64.clone())),
                            ]),
                        ),
                    ]),
                    json::obj(vec![
                        ("type", Value::String("text".into())),
                        ("text", Value::String(m.text.clone())),
                    ]),
                ];
                api_msgs.push(json::obj(vec![
                    ("role", Value::String(m.role.clone())),
                    ("content", Value::Array(blocks)),
                ]));
            } else {
                api_msgs.push(json::obj(vec![
                    ("role", Value::String(m.role.clone())),
                    ("content", Value::String(m.text.clone())),
                ]));
            }
        }
        json::obj(vec![
            ("model", Value::String(self.config.claude_model.clone())),
            ("max_tokens", Value::Number(1536.0)),
            ("system", Value::String(system_prompt.to_string())),
            ("messages", Value::Array(api_msgs)),
        ])
    }

    /// Build native Google Gemini `generateContent` payload (works cleanly with both `AQ.` Auth Keys & `AIza` keys,
    /// including native multimodal `inlineData` images for Gemini Helium / Gemini 4!).
    pub fn build_gemini_native_payload(
        &self,
        system_prompt: &str,
        messages: &[AgentMessage],
    ) -> Value {
        let mut contents = Vec::new();
        for m in messages {
            let role = if m.role == "assistant" { "model" } else { "user" };
            let mut parts = Vec::new();
            if let Some(ref frame) = m.frame {
                parts.push(json::obj(vec![(
                    "inlineData",
                    json::obj(vec![
                        ("mimeType", Value::String(frame.mime_type.clone())),
                        ("data", Value::String(frame.image_base64.clone())),
                    ]),
                )]));
            }
            parts.push(json::obj(vec![("text", Value::String(m.text.clone()))]));
            contents.push(json::obj(vec![
                ("role", Value::String(role.into())),
                ("parts", Value::Array(parts)),
            ]));
        }

        json::obj(vec![
            (
                "systemInstruction",
                json::obj(vec![(
                    "parts",
                    Value::Array(vec![json::obj(vec![(
                        "text",
                        Value::String(system_prompt.to_string()),
                    )])]),
                )]),
            ),
            ("contents", Value::Array(contents)),
            (
                "generationConfig",
                json::obj(vec![
                    ("temperature", Value::Number(0.2)),
                    ("responseMimeType", Value::String("application/json".into())),
                ]),
            ),
        ])
    }

    /// Build OpenAI / OpenAI-compatible vision chat completions payload.
    pub fn build_openai_vision_payload(
        &self,
        model: &str,
        system_prompt: &str,
        messages: &[AgentMessage],
    ) -> Value {
        let mut api_msgs = vec![json::obj(vec![
            ("role", Value::String("system".into())),
            ("content", Value::String(system_prompt.to_string())),
        ])];
        for m in messages {
            if let Some(ref frame) = m.frame {
                let data_uri = format!("data:{};base64,{}", frame.mime_type, frame.image_base64);
                let blocks = vec![
                    json::obj(vec![
                        ("type", Value::String("text".into())),
                        ("text", Value::String(m.text.clone())),
                    ]),
                    json::obj(vec![
                        ("type", Value::String("image_url".into())),
                        (
                            "image_url",
                            json::obj(vec![("url", Value::String(data_uri))]),
                        ),
                    ]),
                ];
                api_msgs.push(json::obj(vec![
                    ("role", Value::String(m.role.clone())),
                    ("content", Value::Array(blocks)),
                ]));
            } else {
                api_msgs.push(json::obj(vec![
                    ("role", Value::String(m.role.clone())),
                    ("content", Value::String(m.text.clone())),
                ]));
            }
        }
        json::obj(vec![
            ("model", Value::String(model.to_string())),
            ("temperature", Value::Number(0.2)),
            ("messages", Value::Array(api_msgs)),
        ])
    }

    /// Build Ollama `/api/chat` payload with native Gemma 4 Vision `images` array & `think: false` for fast CPU response.
    pub fn build_ollama_vision_payload(
        &self,
        system_prompt: &str,
        messages: &[AgentMessage],
    ) -> Value {
        let mut api_msgs = vec![json::obj(vec![
            ("role", Value::String("system".into())),
            ("content", Value::String(system_prompt.to_string())),
        ])];
        for m in messages {
            let mut fields = vec![
                ("role", Value::String(m.role.clone())),
                ("content", Value::String(m.text.clone())),
            ];
            if let Some(ref frame) = m.frame {
                fields.push((
                    "images",
                    Value::Array(vec![Value::String(frame.image_base64.clone())]),
                ));
            }
            api_msgs.push(json::obj(fields));
        }
        json::obj(vec![
            ("model", Value::String(self.config.ollama_model.clone())),
            ("stream", Value::Bool(false)),
            ("think", Value::Bool(false)),
            ("format", Value::String("json".into())),
            ("messages", Value::Array(api_msgs)),
        ])
    }

    pub fn parse_claude_response(&self, body: &str) -> Option<ParsedIntent> {
        let root = json::parse(body).ok()?;
        let blocks = root.get("content")?.as_array()?;
        // Skip thinking blocks (Claude 5.6 adaptive thinking) and extract JSON from text blocks
        for block in blocks {
            if block.get("type").and_then(Value::as_str) == Some("text") {
                if let Some(txt) = block.get("text").and_then(Value::as_str) {
                    if let Some(intent) = extract_json_intent(txt, "claude") {
                        return Some(intent);
                    }
                }
            }
        }
        None
    }

    pub fn parse_gemini_native_response(&self, body: &str) -> Option<ParsedIntent> {
        let root = json::parse(body).ok()?;
        let parts = root
            .get("candidates")?
            .as_array()?
            .first()?
            .get("content")?
            .get("parts")?
            .as_array()?;
        for part in parts {
            // Skip Gemini 4 thought parts if present
            if part.get("thought").and_then(Value::as_bool) == Some(true) {
                continue;
            }
            if let Some(txt) = part.get("text").and_then(Value::as_str) {
                if let Some(intent) = extract_json_intent(txt, "gemini") {
                    return Some(intent);
                }
            }
        }
        None
    }

    /// Execute one multimodal reasoning turn across the configured provider, returning rich diagnostics on failure.
    pub fn query_agent_step(
        &self,
        system_prompt: &str,
        messages: &[AgentMessage],
    ) -> Result<ParsedIntent, String> {
        let provider = self.config.ai_provider.to_lowercase();
        let mut errors: Vec<String> = Vec::new();

        if provider == "builtin" {
            return Err("Built-in offline mode selected (no LLM configured).".into());
        }

        if provider == "claude" || (provider == "auto" && !self.config.effective_claude_key().is_empty()) {
            let key = self.config.effective_claude_key();
            if key.is_empty() {
                return Err("Anthropic Claude is selected, but no Anthropic API key is configured in Gaza AI Settings → AI Models.".into());
            }
            let payload = self.build_claude_vision_payload(system_prompt, messages).to_json_string();
            match self.post_json_result(
                &self.config.claude_api_url,
                &[
                    ("content-type", "application/json".into()),
                    ("x-api-key", key.clone()),
                    ("Authorization", format!("Bearer {key}")),
                    ("anthropic-version", self.config.claude_api_version.clone()),
                ],
                &payload,
                45,
            ) {
                Ok(resp) => {
                    if let Some(intent) = self.parse_claude_response(&resp) {
                        return Ok(intent);
                    }
                    errors.push("Claude returned non-JSON response.".into());
                }
                Err(e) => errors.push(format!("Claude error: {e}")),
            }
            if provider == "claude" {
                return Err(errors.join(" | "));
            }
        }

        if provider == "gemini" || (provider == "auto" && !self.config.effective_gemini_key().is_empty()) {
            let key = self.config.effective_gemini_key();
            if key.is_empty() {
                return Err("Google Gemini is selected, but no Gemini API key is configured in Gaza AI Settings → AI Models.".into());
            }
            // Primary: Native Gemini generateContent (supports AQ. and AIza keys + native inlineData vision)
            let native_url = format!(
                "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent",
                self.config.gemini_model.trim()
            );
            let native_payload = self
                .build_gemini_native_payload(system_prompt, messages)
                .to_json_string();
            match self.post_json_result(
                &native_url,
                &[
                    ("content-type", "application/json".into()),
                    ("x-goog-api-key", key.clone()),
                ],
                &native_payload,
                45,
            ) {
                Ok(resp) => {
                    if let Some(intent) = self.parse_gemini_native_response(&resp) {
                        return Ok(intent);
                    }
                    errors.push("Gemini native returned non-JSON response.".into());
                }
                Err(native_err) => {
                    // Fallback: OpenAI-compatible Gemini endpoint
                    let compat_url = format!(
                        "{}/chat/completions",
                        self.config.gemini_api_url.trim_end_matches('/')
                    );
                    let compat_payload = self
                        .build_openai_vision_payload(
                            &self.config.gemini_model,
                            system_prompt,
                            messages,
                        )
                        .to_json_string();
                    match self.post_json_result(
                        &compat_url,
                        &[
                            ("content-type", "application/json".into()),
                            ("Authorization", format!("Bearer {key}")),
                        ],
                        &compat_payload,
                        45,
                    ) {
                        Ok(resp) => {
                            if let Some(intent) = parse_openai_response(&resp, "gemini") {
                                return Ok(intent);
                            }
                            errors.push(format!("Gemini error: {native_err}"));
                        }
                        Err(compat_err) => {
                            errors.push(format!("Gemini error: {native_err} (fallback: {compat_err})"));
                        }
                    }
                }
            }
            if provider == "gemini" {
                return Err(errors.join(" | "));
            }
        }

        if provider == "openai" || (provider == "auto" && !self.config.effective_openai_key().is_empty()) {
            let key = self.config.effective_openai_key();
            if key.is_empty() {
                return Err("OpenAI is selected, but no OpenAI API key is configured in Gaza AI Settings → AI Models.".into());
            }
            let url = format!(
                "{}/chat/completions",
                self.config.openai_api_url.trim_end_matches('/')
            );
            let payload = self
                .build_openai_vision_payload(&self.config.openai_model, system_prompt, messages)
                .to_json_string();
            match self.post_json_result(
                &url,
                &[
                    ("content-type", "application/json".into()),
                    ("Authorization", format!("Bearer {key}")),
                ],
                &payload,
                45,
            ) {
                Ok(resp) => {
                    if let Some(intent) = parse_openai_response(&resp, "openai") {
                        return Ok(intent);
                    }
                    errors.push("OpenAI returned non-JSON response.".into());
                }
                Err(e) => errors.push(format!("OpenAI error: {e}")),
            }
            if provider == "openai" {
                return Err(errors.join(" | "));
            }
        }

        if provider == "ollama" || provider == "auto" {
            let url = format!("{}/api/chat", self.config.ollama_url.trim_end_matches('/'));
            let payload = self
                .build_ollama_vision_payload(system_prompt, messages)
                .to_json_string();
            match self.post_json_result(
                &url,
                &[("content-type", "application/json".into())],
                &payload,
                90,
            ) {
                Ok(resp) => {
                    if let Ok(root) = json::parse(&resp) {
                        if let Some(content) = root
                            .get("message")
                            .and_then(|m| m.get("content"))
                            .and_then(Value::as_str)
                        {
                            if let Some(intent) = extract_json_intent(content, "ollama") {
                                return Ok(intent);
                            }
                            if !content.trim().is_empty() {
                                return Ok(ParsedIntent::simple(
                                    "reply",
                                    vec![("text", Value::String(content.trim().to_string()))],
                                    "ollama",
                                ));
                            }
                        }
                        if let Some(err_txt) = root.get("error").and_then(Value::as_str) {
                            errors.push(format!("Ollama error: {err_txt}"));
                        }
                    }
                }
                Err(e) => {
                    if provider == "ollama" {
                        let (_, diag) =
                            check_ollama_status(&self.config.ollama_url, &self.config.ollama_model);
                        return Err(format!("{diag} ({e})"));
                    }
                    errors.push(format!("Ollama unavailable: {e}"));
                }
            }
            if provider == "ollama" {
                return Err(errors.join(" | "));
            }
        }

        if errors.is_empty() {
            Err("No AI provider is configured or running. Configure Claude 5.6, Gemini Helium/4, OpenAI GPT-6.2, or click 'Install & Pull Model' under Local Ollama in AI Models.".into())
        } else {
            Err(errors.join(" | "))
        }
    }

    pub fn parse(&self, utterance: &str) -> ParsedIntent {
        self.parse_with_history(utterance, &[])
    }

    pub fn parse_with_history(&self, utterance: &str, history: &[(String, String)]) -> ParsedIntent {
        let text = utterance.trim();
        if text.is_empty() {
            return ParsedIntent::simple(
                "reply",
                vec![("text", Value::String("I'm listening — how can I help?".into()))],
                "builtin",
            );
        }

        let provider = self.config.ai_provider.to_lowercase();
        if provider == "builtin" {
            return parse_builtin(text);
        }

        let mut msgs = Vec::new();
        for (u, a) in history {
            msgs.push(AgentMessage {
                role: "user".into(),
                text: u.clone(),
                frame: None,
            });
            msgs.push(AgentMessage {
                role: "assistant".into(),
                text: a.clone(),
                frame: None,
            });
        }
        msgs.push(AgentMessage {
            role: "user".into(),
            text: text.to_string(),
            frame: None,
        });

        match self.query_agent_step(&self.build_system_prompt(), &msgs) {
            Ok(intent) => intent,
            Err(err_msg) => {
                // If the user explicitly picked a specific provider and it failed, show the real error
                // unless a local built-in OS command matches cleanly!
                let builtin = parse_builtin(text);
                if builtin.action != "reply" {
                    return builtin;
                }
                if matches!(provider.as_str(), "ollama" | "claude" | "gemini" | "openai") {
                    return ParsedIntent::simple(
                        "reply",
                        vec![("text", Value::String(err_msg))],
                        "error",
                    );
                }
                builtin
            }
        }
    }

    pub fn post_json_result(
        &self,
        url: &str,
        headers: &[(&str, String)],
        body: &str,
        timeout_sec: u64,
    ) -> Result<String, String> {
        let mut cmd = Command::new("curl");
        cmd.args([
            "-sS",
            "--max-time",
            &timeout_sec.to_string(),
            "-w",
            "\n__GAZA_HTTP_STATUS__:%{http_code}",
            "-X",
            "POST",
            url,
        ]);
        for (k, v) in headers {
            cmd.args(["-H", &format!("{k}: {v}")]);
        }
        cmd.args(["--data-binary", "@-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Failed invoking curl: {e}"))?;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(body.as_bytes());
        }
        let output = child
            .wait_with_output()
            .map_err(|e| format!("curl wait failed: {e}"))?;

        let raw_stdout = String::from_utf8_lossy(&output.stdout).to_string();
        let raw_stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();

        if let Some(marker) = raw_stdout.rfind("\n__GAZA_HTTP_STATUS__:") {
            let resp_body = raw_stdout[..marker].to_string();
            let code_str = raw_stdout[marker + "\n__GAZA_HTTP_STATUS__:".len()..].trim();
            let status_code = code_str.parse::<u16>().unwrap_or(0);
            if (200..300).contains(&status_code) {
                return Ok(resp_body);
            }
            if status_code == 0 {
                return Err(if raw_stderr.is_empty() {
                    format!("Connection failed to {url}")
                } else {
                    raw_stderr
                });
            }
            let snippet: String = resp_body.trim().chars().take(240).collect();
            return Err(format!("HTTP {status_code}: {snippet}"));
        }

        if !output.status.success() {
            return Err(if raw_stderr.is_empty() {
                format!("HTTP request failed to {url}")
            } else {
                raw_stderr
            });
        }
        Ok(raw_stdout)
    }
}

pub fn parse_openai_response(body: &str, source: &str) -> Option<ParsedIntent> {
    let root = json::parse(body).ok()?;
    let content = root
        .get("choices")?
        .as_array()?
        .first()?
        .get("message")?
        .get("content")?
        .as_str()?;
    extract_json_intent(content, source)
}

pub fn extract_json_intent(raw: &str, source: &str) -> Option<ParsedIntent> {
    let mut cleaned = raw.trim().to_string();
    if cleaned.starts_with("```") {
        if let Some(nl) = cleaned.find('\n') {
            cleaned = cleaned[nl + 1..].to_string();
        }
        if let Some(end) = cleaned.rfind("```") {
            cleaned = cleaned[..end].trim().to_string();
        }
    }
    let val = json::parse(&cleaned).ok().or_else(|| {
        let start = cleaned.find('{')?;
        let end = cleaned.rfind('}')?;
        if end > start {
            json::parse(&cleaned[start..=end]).ok()
        } else {
            None
        }
    })?;
    let action = val.get("action")?.as_str()?.to_string();
    let mut params = val
        .get("params")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    if let Some(thought) = val.get("thought").and_then(Value::as_str) {
        if !thought.trim().is_empty() {
            params.insert("_thought".into(), Value::String(thought.trim().to_string()));
        }
    }
    Some(ParsedIntent {
        action,
        params,
        source: source.to_string(),
    })
}

fn extract_first_number(s: &str) -> Option<i64> {
    let mut buf = String::new();
    for ch in s.chars() {
        let mapped = match ch {
            '٠' => Some('0'), '١' => Some('1'), '٢' => Some('2'), '٣' => Some('3'), '٤' => Some('4'),
            '٥' => Some('5'), '٦' => Some('6'), '٧' => Some('7'), '٨' => Some('8'), '٩' => Some('9'),
            c if c.is_ascii_digit() => Some(c),
            _ => None,
        };
        if let Some(d) = mapped {
            buf.push(d);
        } else if !buf.is_empty() {
            break;
        }
    }
    if buf.is_empty() {
        None
    } else {
        buf.parse::<i64>().ok()
    }
}

fn strip_filler_suffix(s: &str) -> String {
    let mut out = s.trim().trim_matches(|c: char| ".!?\"'،؟".contains(c)).to_string();
    let fillers = [
        " on the browser",
        " in the browser",
        " in firefox",
        " on firefox",
        " for me",
        " please",
        " now",
        " من فضلك",
    ];
    loop {
        let mut changed = false;
        for f in fillers {
            if out.ends_with(f) {
                out.truncate(out.len() - f.len());
                out = out.trim().to_string();
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    out
}

fn extract_domain_or_url(raw: &str) -> Option<String> {
    let low = raw.to_lowercase();
    for token in low.split_whitespace() {
        let clean = token.trim_matches(|c: char| ",.!?\"'()[]".contains(c));
        if clean.starts_with("http://") || clean.starts_with("https://") {
            return Some(clean.to_string());
        }
        if clean.contains('.')
            && !clean.starts_with('.')
            && !clean.ends_with('.')
            && (clean.ends_with(".com")
                || clean.ends_with(".org")
                || clean.ends_with(".net")
                || clean.ends_with(".io")
                || clean.ends_with(".dev")
                || clean.ends_with(".ai")
                || clean.ends_with(".edu")
                || clean.ends_with(".gov")
                || clean.contains(".com/")
                || clean.contains(".org/"))
        {
            return Some(format!("https://{clean}"));
        }
    }
    let known = match strip_filler_suffix(&low).as_str() {
        "youtube" | "يوتيوب" => Some("https://www.youtube.com"),
        "google" | "جوجل" => Some("https://www.google.com"),
        "github" => Some("https://github.com"),
        "gmail" => Some("https://mail.google.com"),
        "wikipedia" => Some("https://www.wikipedia.org"),
        "claude" => Some("https://claude.ai"),
        "chatgpt" => Some("https://chatgpt.com"),
        _ => None,
    };
    known.map(String::from)
}

fn strip_after_prefix<'a>(text: &'a str, prefixes: &[&str]) -> Option<&'a str> {
    for p in prefixes {
        if let Some(rest) = text.strip_prefix(p) {
            let trimmed = rest.trim().trim_matches(|c: char| ".!?\"'،؟".contains(c));
            if !trimmed.is_empty() {
                return Some(trimmed);
            }
        }
    }
    None
}

fn map_multilingual_app_name(raw: &str) -> String {
    let cleaned = strip_filler_suffix(raw);
    let cleaned = cleaned.strip_prefix("the ").unwrap_or(&cleaned).trim();
    let norm = normalize_speech(cleaned);
    match norm.as_str() {
        "فايرفوكس" | "المتصفح" | "متصفح" | "navegador" | "navigateur" => "firefox".into(),
        "تيرمينال" | "الطرفيه" | "طرفيه" => "terminal".into(),
        "الملفات" | "ملفات" | "archivos" | "fichiers" => "files".into(),
        "الاعدادات" | "اعدادات" | "ajustes" | "parametres" => "settings".into(),
        "الحاسبه" | "اله حاسبه" | "calculadora" | "calculatrice" => "calculator".into(),
        "في اس كود" | "كود" => "vs code".into(),
        _ => cleaned.to_string(),
    }
}

pub fn parse_builtin(text: &str) -> ParsedIntent {
    let low = text.trim().to_lowercase();
    let norm = normalize_speech(text);

    // 1. Hotword customization
    for pat in [
        "change hotword to ",
        "change the hotword to ",
        "set hotword to ",
        "set the hotword to ",
        "change wake word to ",
        "change the wake word to ",
        "set wake word to ",
        "set the wake word to ",
        "غير كلمه التنبيه الي ",
        "غير اسم المناداه الي ",
    ] {
        if let Some(idx) = norm.find(pat) {
            let phrase = norm[idx + pat.len()..].trim();
            if !phrase.is_empty() {
                return ParsedIntent::simple(
                    "change_hotword",
                    vec![("hotword", Value::String(phrase.to_string()))],
                    "builtin",
                );
            }
        }
    }

    // 2. Silence timeout customization
    if low.contains("silence timeout") || low.contains("conversation timeout") || norm.contains("مهله الصمت") {
        if let Some(secs) = extract_first_number(text) {
            return ParsedIntent::simple(
                "set_silence_timeout",
                vec![("seconds", Value::Number(secs as f64))],
                "builtin",
            );
        }
    }

    // 3. Language switching
    for (kw, code) in [
        ("all languages", "auto"),
        ("auto language", "auto"),
        ("arabic", "ar"),
        ("العربيه", "ar"),
        ("english", "en"),
        ("الانجليزيه", "en"),
        ("french", "fr"),
        ("spanish", "es"),
        ("german", "de"),
        ("turkish", "tr"),
    ] {
        if (low.contains("language") || norm.contains("اللغه")) && (low.contains(kw) || norm.contains(kw)) {
            return ParsedIntent::simple(
                "set_language",
                vec![("language", Value::String(code.into()))],
                "builtin",
            );
        }
    }

    // 4. Switch AI provider
    for (phrase, prov) in [
        ("use claude", "claude"),
        ("switch to claude", "claude"),
        ("استخدم كلود", "claude"),
        ("use gemini", "gemini"),
        ("switch to gemini", "gemini"),
        ("use openai", "openai"),
        ("switch to openai", "openai"),
        ("use gpt", "openai"),
        ("use ollama", "ollama"),
        ("switch to ollama", "ollama"),
        ("use offline mode", "builtin"),
    ] {
        if low.contains(phrase) || norm.contains(phrase) {
            return ParsedIntent::simple(
                "set_provider",
                vec![("provider", Value::String(prov.into()))],
                "builtin",
            );
        }
    }

    // 5. Recall BEFORE remember
    for pat in [
        "what do you remember about ",
        "what do you know about ",
        "what do you remember",
        "what do you know",
        "recall ",
        "ماذا تتذكر عن ",
        "ماذا تعرف عن ",
    ] {
        if let Some(idx) = norm.find(pat) {
            let q = norm[idx + pat.len()..].trim();
            return ParsedIntent::simple(
                "recall_facts",
                vec![("query", Value::String(q.to_string()))],
                "builtin",
            );
        }
    }
    for pat in ["please remember that ", "please remember ", "remember that ", "remember "] {
        if let Some(rest) = low.strip_prefix(pat) {
            let offset = text.len().saturating_sub(rest.len());
            let fact = text[offset..].trim();
            if !fact.is_empty() {
                return ParsedIntent::simple(
                    "remember_fact",
                    vec![("fact", Value::String(fact.to_string()))],
                    "builtin",
                );
            }
        }
    }
    for pat in ["تذكر ان ", "تذكر "] {
        if let Some(rest) = norm.strip_prefix(pat) {
            if !rest.trim().is_empty() {
                return ParsedIntent::simple(
                    "remember_fact",
                    vec![("fact", Value::String(rest.trim().to_string()))],
                    "builtin",
                );
            }
        }
    }

    // 5b. GazaOS Exclusive Superpowers (English + Arabic — instant even 100% offline!)
    // Sovereign Privacy Shield
    if low.contains("privacy shield") || norm.contains("درع الخصوصيه") || norm.contains("وضع الخصوصيه") {
        let enable = !(low.contains("off") || low.contains("disable") || low.contains("stop") || norm.contains("اطف") || norm.contains("ايقاف") || norm.contains("اغلاق"));
        return ParsedIntent::simple("privacy_shield", vec![("enable", Value::Bool(enable))], "builtin");
    }
    // Smart Context Modes (Coding, Design, Study, Focus, Normal)
    if low.contains("coding mode") || low.contains("dev mode") || norm.contains("وضع البرمجه") {
        return ParsedIntent::simple("smart_mode", vec![("mode", Value::String("coding".into()))], "builtin");
    }
    if low.contains("design mode") || norm.contains("وضع التصميم") {
        return ParsedIntent::simple("smart_mode", vec![("mode", Value::String("design".into()))], "builtin");
    }
    if low.contains("study mode") || norm.contains("وضع الدراسه") {
        return ParsedIntent::simple("smart_mode", vec![("mode", Value::String("study".into()))], "builtin");
    }
    if low.contains("focus mode") || low.contains("gaming mode") || norm.contains("وضع التركيز") || norm.contains("وضع الالعاب") {
        return ParsedIntent::simple("smart_mode", vec![("mode", Value::String("focus".into()))], "builtin");
    }
    if low.contains("normal mode") || norm.contains("الوضع العادي") {
        return ParsedIntent::simple("smart_mode", vec![("mode", Value::String("normal".into()))], "builtin");
    }
    // Self-Healing OS Doctor
    if low.contains("auto heal") || low.contains("fix system") || low.contains("repair system") || norm.contains("اصلح النظام") {
        return ParsedIntent::simple("os_doctor", vec![("heal", Value::Bool(true))], "builtin");
    }
    if low.contains("os doctor") || low.contains("system health") || low.contains("check health") || norm.contains("افحص النظام") || norm.contains("فحص النظام") {
        return ParsedIntent::simple("os_doctor", vec![("heal", Value::Bool(false))], "builtin");
    }
    // System-Wide Live Subtitles & Instant Screen Translate
    if low.contains("live subtitles") || low.contains("subtitles") || norm.contains("الترجمه الفوريه") || norm.contains("ترجمه فوريه") {
        let state = if low.contains("stop") || low.contains("off") || low.contains("hide") || norm.contains("ايقاف") || norm.contains("اطف") {
            "stop"
        } else {
            "start"
        };
        return ParsedIntent::simple("live_subtitles", vec![("state", Value::String(state.into()))], "builtin");
    }
    if low.contains("translate screen") || low.contains("translate this screen") || norm.contains("ترجم الشاشه") {
        return ParsedIntent::simple("translate_screen", vec![], "builtin");
    }
    // Teach-by-Demonstration Skills
    if low.contains("stop learning") || low.contains("stop teaching") || norm.contains("توقف عن التعلم") || norm.contains("انهاء التعلم") {
        return ParsedIntent::simple("teach_skill", vec![("mode", Value::String("stop".into()))], "builtin");
    }
    for pat in ["learn skill ", "teach skill ", "learn a skill called ", "learn a skill named ", "تعلم مهمه ", "تعلم مهاره "] {
        if let Some(idx) = norm.find(pat) {
            let name = norm[idx + pat.len()..].trim();
            if !name.is_empty() {
                return ParsedIntent::simple(
                    "teach_skill",
                    vec![("mode", Value::String("start".into())), ("name", Value::String(name.to_string()))],
                    "builtin",
                );
            }
        }
    }
    for pat in ["run skill ", "replay skill ", "execute skill ", "شغل مهمه ", "نفذ مهمه ", "شغل مهاره "] {
        if let Some(idx) = norm.find(pat) {
            let name = norm[idx + pat.len()..].trim();
            if !name.is_empty() {
                return ParsedIntent::simple("run_skill", vec![("name", Value::String(name.to_string()))], "builtin");
            }
        }
    }
    // Smart Downloads Organizer & Semantic Local File Search
    if low.contains("organize downloads") || low.contains("clean downloads") || norm.contains("رتب التنزيلات") {
        return ParsedIntent::simple("organize_downloads", vec![], "builtin");
    }
    for pat in ["search my files for ", "find document about ", "find file about ", "ابحث في ملفاتي عن ", "هات ملف "] {
        if let Some(idx) = norm.find(pat) {
            let q = norm[idx + pat.len()..].trim();
            if !q.is_empty() {
                return ParsedIntent::simple("semantic_search", vec![("query", Value::String(q.to_string()))], "builtin");
            }
        }
    }
    // Smart AI Clipboard
    if low.contains("clipboard") || low.contains("what did i copy") || norm.contains("الحافظه") || norm.contains("اللي نسخته") {
        return ParsedIntent::simple("analyze_clipboard", vec![], "builtin");
    }
    // Private Local Recall Timeline
    for pat in [
        "what was i working on",
        "what was i doing",
        "recall timeline ",
        "local recall ",
        "شو كنت فاتح",
        "وين كنت قبل",
        "الموقع اللي كنت فاتحه",
    ] {
        if let Some(idx) = norm.find(pat) {
            let q = norm[idx + pat.len()..].trim();
            return ParsedIntent::simple("query_recall", vec![("query", Value::String(q.to_string()))], "builtin");
        }
    }

    // 6. Current time
    if low.contains("what time") || low.contains("current time") || norm.contains("كم الساعه") {
        return ParsedIntent::simple("tell_time", vec![], "builtin");
    }

    // 7. Theme
    if low.contains("dark mode")
        || low.contains("night mode")
        || low.contains("dark theme")
        || low.contains("night theme")
        || low.contains("modo oscuro")
        || low.contains("mode sombre")
        || low.contains("dunkelmodus")
        || norm.contains("الوضع الليلي")
        || norm.contains("الوضع الداكن")
    {
        return ParsedIntent::simple("set_theme", vec![("mode", Value::String("dark".into()))], "builtin");
    }
    if low.contains("light mode")
        || low.contains("day mode")
        || low.contains("light theme")
        || low.contains("day theme")
        || low.contains("modo claro")
        || low.contains("mode clair")
        || norm.contains("الوضع النهاري")
        || norm.contains("الوضع الفاتح")
    {
        return ParsedIntent::simple("set_theme", vec![("mode", Value::String("light".into()))], "builtin");
    }

    // 8. Volume
    if low.contains("unmute") || norm.contains("الغاء الكتم") || norm.contains("فك الكتم") {
        return ParsedIntent::simple("set_volume", vec![("mode", Value::String("unmute".into()))], "builtin");
    }
    if low.contains("mute") || norm.contains("كتم الصوت") || norm == "اكتم" {
        return ParsedIntent::simple("set_volume", vec![("mode", Value::String("mute".into()))], "builtin");
    }
    if low.contains("volume") || norm.contains("الصوت") {
        if let Some(n) = extract_first_number(text) {
            return ParsedIntent::simple("set_volume", vec![("level", Value::Number(n as f64))], "builtin");
        }
        if low.contains("up") || low.contains("increase") || low.contains("higher") || norm.contains("ارفع") || norm.contains("زود") {
            return ParsedIntent::simple("set_volume", vec![("mode", Value::String("up".into()))], "builtin");
        }
        if low.contains("down") || low.contains("decrease") || low.contains("lower") || norm.contains("خفض") || norm.contains("وطي") {
            return ParsedIntent::simple("set_volume", vec![("mode", Value::String("down".into()))], "builtin");
        }
    }
    if low == "louder" {
        return ParsedIntent::simple("set_volume", vec![("mode", Value::String("up".into()))], "builtin");
    }
    if low == "quieter" {
        return ParsedIntent::simple("set_volume", vec![("mode", Value::String("down".into()))], "builtin");
    }

    // 9. Brightness
    if low.contains("brightness") || norm.contains("السطوع") || norm.contains("الاضاءه") {
        if let Some(n) = extract_first_number(text) {
            return ParsedIntent::simple("set_brightness", vec![("level", Value::Number(n as f64))], "builtin");
        }
        if low.contains("up") || low.contains("increase") || low.contains("higher") || norm.contains("ارفع") || norm.contains("زود") {
            return ParsedIntent::simple("set_brightness", vec![("mode", Value::String("up".into()))], "builtin");
        }
        if low.contains("down") || low.contains("decrease") || low.contains("lower") || norm.contains("خفض") || norm.contains("قلل") {
            return ParsedIntent::simple("set_brightness", vec![("mode", Value::String("down".into()))], "builtin");
        }
    }
    if low.contains("dim screen") || low == "dimmer" {
        return ParsedIntent::simple("set_brightness", vec![("mode", Value::String("down".into()))], "builtin");
    }
    if low == "brighter" {
        return ParsedIntent::simple("set_brightness", vec![("mode", Value::String("up".into()))], "builtin");
    }

    // 10. Media
    if low == "pause" || low == "play pause" || low.contains("pause music") || low.contains("pause media") || low.contains("pause video") {
        return ParsedIntent::simple("media_control", vec![("command", Value::String("play-pause".into()))], "builtin");
    }
    if low.contains("play music") || low.contains("resume music") || low.contains("resume media") {
        return ParsedIntent::simple("media_control", vec![("command", Value::String("play".into()))], "builtin");
    }
    if low.contains("next track") || low.contains("next song") || low == "skip" {
        return ParsedIntent::simple("media_control", vec![("command", Value::String("next".into()))], "builtin");
    }
    if low.contains("previous track") || low.contains("previous song") {
        return ParsedIntent::simple("media_control", vec![("command", Value::String("previous".into()))], "builtin");
    }

    // 11. Wi-Fi & Bluetooth
    if low.contains("wifi") || low.contains("wi-fi") || norm.contains("الواي فاي") || norm.contains("واي فاي") {
        let state = if low.contains("off") || low.contains("disable") || norm.contains("اطف") || norm.contains("اغلق") { "off" } else { "on" };
        return ParsedIntent::simple("set_wifi", vec![("state", Value::String(state.into()))], "builtin");
    }
    if low.contains("bluetooth") || norm.contains("البلوتوث") || norm.contains("بلوتوث") {
        let state = if low.contains("off") || low.contains("disable") || norm.contains("اطف") || norm.contains("اغلق") { "off" } else { "on" };
        return ParsedIntent::simple("set_bluetooth", vec![("state", Value::String(state.into()))], "builtin");
    }

    // 12. Screenshot & Lock
    if low.contains("screenshot") || norm.contains("لقطه شاشه") || norm.contains("صور الشاشه") {
        return ParsedIntent::simple("take_screenshot", vec![], "builtin");
    }
    if low.contains("lock screen") || low.contains("lock the screen") || norm.contains("قفل الشاشه") || norm.contains("اقفل الشاشه") {
        return ParsedIntent::simple("lock_screen", vec![], "builtin");
    }

    // 13. Power
    if low.contains("shutdown") || low.contains("shut down") || low.contains("power off") || norm.contains("اطفاء الجهاز") {
        return ParsedIntent::simple("power_action", vec![("mode", Value::String("shutdown".into()))], "builtin");
    }
    if low.contains("reboot") || low.contains("restart") || norm.contains("اعاده تشغيل") {
        return ParsedIntent::simple("power_action", vec![("mode", Value::String("reboot".into()))], "builtin");
    }
    if low.contains("suspend") || low.contains("sleep") {
        return ParsedIntent::simple("power_action", vec![("mode", Value::String("suspend".into()))], "builtin");
    }

    // 14. System status
    if low.contains("system status") || low.contains("battery") || low.contains("disk space") || low.contains("cpu") || norm.contains("حاله النظام") || norm.contains("البطاريه") {
        return ParsedIntent::simple("system_status", vec![], "builtin");
    }

    // 14b. Conversational Folder & File Management (works even 100% offline!)
    // Examples: "create a folder named Test1", "create a folder in home named Test1", "create folder Test1 on desktop", "rename that folder to Test5"
    for pat in [
        "create a new folder in ",
        "create a folder in ",
        "create folder in ",
        "create a new folder on ",
        "create a folder on ",
        "create folder on ",
        "create a new folder named ",
        "create a folder named ",
        "create folder named ",
        "create a new folder called ",
        "create a folder called ",
        "create folder called ",
        "make a folder named ",
        "make a directory named ",
        "create a directory named ",
        "create directory ",
        "create a folder ",
        "create folder ",
        "make folder ",
        "mkdir ",
    ] {
        if let Some(idx) = low.find(pat) {
            let raw_after = text[idx + pat.len()..].trim();
            let low_after = raw_after.to_lowercase();
            let (name_raw, location) = if pat.ends_with(" in ") || pat.ends_with(" on ") {
                // e.g. "home named Test1" or "the desktop called Test1"
                if let Some(npos) = low_after.find(" named ").or_else(|| low_after.find(" called ")) {
                    let loc = raw_after[..npos]
                        .trim()
                        .trim_start_matches("the ")
                        .trim();
                    let sep_len = if low_after[npos..].starts_with(" named ") { 7 } else { 8 };
                    (&raw_after[npos + sep_len..], loc)
                } else {
                    (raw_after, "")
                }
            } else if let Some(pos) = low_after.find(" on desktop").or_else(|| low_after.find(" on the desktop")).or_else(|| low_after.find(" in desktop")) {
                (&raw_after[..pos], "desktop")
            } else if let Some(pos) = low_after.find(" in documents") {
                (&raw_after[..pos], "documents")
            } else if let Some(pos) = low_after.find(" in downloads") {
                (&raw_after[..pos], "downloads")
            } else if let Some(pos) = low_after.find(" in home") {
                (&raw_after[..pos], "home")
            } else {
                (raw_after, "")
            };
            let clean_name = strip_filler_suffix(name_raw);
            if !clean_name.is_empty() && !clean_name.to_lowercase().contains(" and ") {
                return ParsedIntent::simple(
                    "create_folder",
                    vec![
                        ("name", Value::String(clean_name)),
                        ("location", Value::String(location.to_lowercase())),
                    ],
                    "builtin",
                );
            }
        }
    }
    for pat in ["انشئ مجلد باسم ", "انشئ مجلد ", "اعمل مجلد باسم ", "اعمل مجلد "] {
        if let Some(rest) = norm.strip_prefix(pat) {
            let name = strip_filler_suffix(rest);
            if !name.is_empty() {
                return ParsedIntent::simple(
                    "create_folder",
                    vec![("name", Value::String(name)), ("location", Value::String("".into()))],
                    "builtin",
                );
            }
        }
    }

    if low.starts_with("rename ") || norm.starts_with("غير اسم ") || norm.starts_with("اعد تسميه ") {
        let rest = if low.starts_with("rename ") {
            text[7..].trim()
        } else if let Some(r) = norm.strip_prefix("غير اسم ") {
            r.trim()
        } else {
            norm.strip_prefix("اعد تسميه ").unwrap_or("").trim()
        };
        let split_marker = if let Some(idx) = rest.to_lowercase().rfind(" to ") {
            Some((idx, 4usize))
        } else if let Some(idx) = rest.rfind(" الى ") {
            Some((idx, " الى ".len()))
        } else if let Some(idx) = rest.rfind(" إلى ") {
            Some((idx, " إلى ".len()))
        } else {
            None
        };
        if let Some((idx, sep_len)) = split_marker {
            let from_raw = rest[..idx].trim();
            let to_raw = strip_filler_suffix(&rest[idx + sep_len..]);
            let from_low = from_raw.to_lowercase();
            let from_val = if from_low.is_empty()
                || matches!(
                    from_low.as_str(),
                    "it" | "that" | "that folder" | "the folder" | "this folder" | "that file" | "the file" | "المجلد" | "الملف"
                )
            {
                "that".to_string()
            } else {
                from_raw
                    .trim_start_matches("folder ")
                    .trim_start_matches("the folder ")
                    .trim_start_matches("file ")
                    .trim_matches(|c: char| "\"'".contains(c))
                    .to_string()
            };
            if !to_raw.is_empty() {
                return ParsedIntent::simple(
                    "rename_path",
                    vec![
                        ("from", Value::String(from_val)),
                        ("to", Value::String(to_raw)),
                    ],
                    "builtin",
                );
            }
        }
    }

    if matches!(
        low.as_str(),
        "delete that folder" | "remove that folder" | "delete it" | "delete that file"
    ) {
        return ParsedIntent::simple("delete_path", vec![("path", Value::String("that".into()))], "builtin");
    }

    // 15. Web search (only simple single-step searches; multi-step "search for X and install it" goes to the autonomous agent!)
    if !low.contains("install") && !low.contains("download") && !low.contains(" and ") {
        for pat in ["search the web for ", "search web for ", "search for ", "google ", "ابحث عن "] {
            if let Some(idx) = low.find(pat) {
                let q = strip_filler_suffix(&text[idx + pat.len()..]);
                if !q.is_empty() {
                    return ParsedIntent::simple("web_search", vec![("query", Value::String(q))], "builtin");
                }
            }
        }
    }

    // 16. File search
    if let Some(q) = strip_after_prefix(&low, &["find file ", "find ", "locate ", "search files for "]) {
        return ParsedIntent::simple(
            "find_file",
            vec![("query", Value::String(strip_filler_suffix(q))), ("open_first", Value::Bool(false))],
            "builtin",
        );
    }

    // 17. Shell command
    for pat in ["run command ", "execute command ", "run shell "] {
        if let Some(rest) = low.strip_prefix(pat) {
            let offset = text.len().saturating_sub(rest.len());
            let cmd = text[offset..].trim();
            if !cmd.is_empty() {
                return ParsedIntent::simple("run_command", vec![("command", Value::String(cmd.to_string()))], "builtin");
            }
        }
    }

    // 18. Close app (supports "close it" via session_context)
    if let Some(app) = strip_after_prefix(&low, &["close ", "quit ", "exit ", "kill ", "cerrar ", "fermer "])
        .or_else(|| strip_after_prefix(&norm, &["اغلق ", "قفل "]))
    {
        return ParsedIntent::simple(
            "close_app",
            vec![("app", Value::String(map_multilingual_app_name(app)))],
            "builtin",
        );
    }

    // 19. Open URL or app (only simple single-step opens; multi-step "open blender and create a house" goes to the autonomous agent!)
    if !low.contains(" and ") {
        if let Some(raw_target) = strip_after_prefix(&low, &["open ", "launch ", "start ", "run ", "go to ", "visit ", "abrir ", "ouvrir ", "öffne "])
            .or_else(|| strip_after_prefix(&norm, &["افتح ", "شغل "]))
        {
            if let Some(url) = extract_domain_or_url(raw_target) {
                return ParsedIntent::simple("open_url", vec![("url", Value::String(url))], "builtin");
            }
            return ParsedIntent::simple(
                "open_app",
                vec![("app", Value::String(map_multilingual_app_name(raw_target)))],
                "builtin",
            );
        }
    }

    // 20. Friendly conversational offline greetings & help
    if matches!(
        low.as_str(),
        "hi" | "hello" | "hey" | "hey there" | "good morning" | "good evening" | "good afternoon"
    ) {
        return ParsedIntent::simple(
            "reply",
            vec![(
                "text",
                Value::String(
                    "Hello! I'm Gaza AI — your live GazaOS assistant. Tell me anything to do on your computer (like creating/renaming folders, installing apps, searching the web, or controlling apps on screen)."
                        .into(),
                ),
            )],
            "builtin",
        );
    }
    if matches!(norm.as_str(), "مرحبا" | "اهلا" | "السلام عليكم" | "هاي") {
        return ParsedIntent::simple(
            "reply",
            vec![(
                "text",
                Value::String(
                    "أهلاً بك! أنا مساعد غزة الذكي. أخبرني بأي شيء تريد تنفيذه على النظام وسأقوم به فوراً."
                        .into(),
                ),
            )],
            "builtin",
        );
    }
    if low == "help" || low.contains("what can you do") || low.contains("who are you") {
        return ParsedIntent::simple(
            "reply",
            vec![(
                "text",
                Value::String(
                    "I'm Gaza AI on GazaOS 26.04 LTS. I can see your live screen, move the mouse, type, install apps, manage files & folders conversationally (e.g. 'create a folder named Test1' then 'rename that folder to Test5'), search the web, and control any open application."
                        .into(),
                ),
            )],
            "builtin",
        );
    }

    ParsedIntent::simple(
        "reply",
        vec![(
            "text",
            Value::String(format!(
                "I heard '{text}'. Configure Claude 5.6, Gemini Helium/4, OpenAI GPT-6.2, or click 'Install & Pull Model' under Local Ollama in AI Models for full autonomous screen & conversational control."
            )),
        )],
        "builtin",
    )
}

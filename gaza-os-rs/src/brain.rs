//! Pluggable Multilingual Multi-Turn AI Brain — Claude 5.6, Gemini Helium / 4, OpenAI GPT-6.2, Ollama Gemma 4 / Qwen 4 & Offline NLU.

use std::collections::BTreeMap;
use std::io::Write;
use std::process::{Command, Stdio};

use crate::config::GazaAIConfig;
use crate::json::{self, Value};
use crate::memory::MemoryStore;
use crate::voice::normalize_speech;

pub const SYSTEM_PROMPT: &str = r#"You are Gaza AI, the native Rust continuous-conversation voice operating system assistant built into GazaOS 26.04 LTS (Ubuntu 26.04 + GNOME 50).
MULTILINGUAL RULE: Understand requests in ANY human language (Arabic, English, French, Spanish, German, Turkish, Chinese, Japanese, Russian, Urdu, Hindi, etc.). Whenever you return a spoken "reply" text, ALWAYS reply in the SAME language the user spoke.
CONTINUOUS CONVERSATION RULE: You receive prior turns from the active voice session so you can resolve follow-ups like "make it louder", "close it", "search for that", etc.
Convert the user's request into a single JSON object specifying an OS action:
- {"action": "open_app", "params": {"app": "<app name>"}}
- {"action": "close_app", "params": {"app": "<app name>"}}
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

    pub fn build_system_prompt(&self) -> String {
        let mut extra = Vec::new();
        if self.config.speech_language != "auto" {
            extra.push(format!(
                "Preferred User Language: {} (still understand any language spoken).",
                self.config.speech_language
            ));
        }
        if let Some(ref mem) = self.memory {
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
        if extra.is_empty() {
            SYSTEM_PROMPT.to_string()
        } else {
            format!("{SYSTEM_PROMPT}\n\n{}", extra.join("\n"))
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

        // Priority in "auto": Claude 5.6 -> Gemini 4/Helium -> OpenAI GPT-6.2 -> Local Ollama (Gemma 4 / Qwen 4) -> Built-in NLU
        if (provider == "claude" || provider == "auto") && !self.config.effective_claude_key().is_empty() {
            if let Some(intent) = self.query_claude(text, history) {
                return intent;
            }
        }

        if (provider == "gemini" || provider == "auto") && !self.config.effective_gemini_key().is_empty() {
            if let Some(intent) = self.query_chat_completions(
                &self.config.gemini_api_url,
                &self.config.gemini_model,
                &self.config.effective_gemini_key(),
                "gemini",
                text,
                history,
            ) {
                return intent;
            }
        }

        if (provider == "openai" || provider == "auto") && !self.config.effective_openai_key().is_empty() {
            if let Some(intent) = self.query_chat_completions(
                &self.config.openai_api_url,
                &self.config.openai_model,
                &self.config.effective_openai_key(),
                "openai",
                text,
                history,
            ) {
                return intent;
            }
        }

        if provider == "ollama" || provider == "auto" {
            if let Some(intent) = self.query_ollama(text, history) {
                return intent;
            }
        }

        parse_builtin(text)
    }

    fn post_json(&self, url: &str, headers: &[(&str, String)], body: &str, timeout_sec: u64) -> Option<String> {
        let mut cmd = Command::new("curl");
        cmd.args(["-fsS", "--max-time", &timeout_sec.to_string(), "-X", "POST", url]);
        for (k, v) in headers {
            cmd.args(["-H", &format!("{k}: {v}")]);
        }
        cmd.args(["--data-binary", "@-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());

        let mut child = cmd.spawn().ok()?;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(body.as_bytes());
        }
        let output = child.wait_with_output().ok()?;
        if !output.status.success() {
            return None;
        }
        String::from_utf8(output.stdout).ok()
    }

    fn query_claude(&self, utterance: &str, history: &[(String, String)]) -> Option<ParsedIntent> {
        let api_key = self.config.effective_claude_key();
        if api_key.is_empty() {
            return None;
        }
        let payload = self.build_claude_payload(utterance, history).to_json_string();
        let resp = self.post_json(
            &self.config.claude_api_url,
            &[
                ("content-type", "application/json".into()),
                ("x-api-key", api_key.clone()),
                ("Authorization", format!("Bearer {api_key}")),
                ("anthropic-version", self.config.claude_api_version.clone()),
            ],
            &payload,
            20,
        )?;
        self.parse_claude_response(&resp)
    }

    fn build_chat_messages(&self, utterance: &str, history: &[(String, String)]) -> Vec<Value> {
        let mut messages = vec![json::obj(vec![
            ("role", Value::String("system".into())),
            ("content", Value::String(self.build_system_prompt())),
        ])];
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
        messages
    }

    fn query_ollama(&self, utterance: &str, history: &[(String, String)]) -> Option<ParsedIntent> {
        let url = format!("{}/api/chat", self.config.ollama_url.trim_end_matches('/'));
        let payload = json::obj(vec![
            ("model", Value::String(self.config.ollama_model.clone())),
            ("stream", Value::Bool(false)),
            ("format", Value::String("json".into())),
            ("messages", Value::Array(self.build_chat_messages(utterance, history))),
        ])
        .to_json_string();

        let resp = self.post_json(&url, &[("content-type", "application/json".into())], &payload, 10)?;
        let root = json::parse(&resp).ok()?;
        let content = root.get("message")?.get("content")?.as_str()?;
        extract_json_intent(content, "ollama")
    }

    fn query_chat_completions(
        &self,
        base_url: &str,
        model: &str,
        api_key: &str,
        source: &str,
        utterance: &str,
        history: &[(String, String)],
    ) -> Option<ParsedIntent> {
        if api_key.is_empty() {
            return None;
        }
        let url = format!("{}/chat/completions", base_url.trim_end_matches('/'));
        let payload = json::obj(vec![
            ("model", Value::String(model.to_string())),
            ("temperature", Value::Number(0.1)),
            ("messages", Value::Array(self.build_chat_messages(utterance, history))),
        ])
        .to_json_string();

        let resp = self.post_json(
            &url,
            &[
                ("content-type", "application/json".into()),
                ("Authorization", format!("Bearer {api_key}")),
            ],
            &payload,
            20,
        )?;
        let root = json::parse(&resp).ok()?;
        let content = root
            .get("choices")?
            .as_array()?
            .first()?
            .get("message")?
            .get("content")?
            .as_str()?;
        extract_json_intent(content, source)
    }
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
    let params = val
        .get("params")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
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

    // 15. Web search
    for pat in ["search the web for ", "search web for ", "search for ", "google ", "ابحث عن "] {
        if let Some(idx) = low.find(pat) {
            let q = strip_filler_suffix(&text[idx + pat.len()..]);
            if !q.is_empty() {
                return ParsedIntent::simple("web_search", vec![("query", Value::String(q))], "builtin");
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

    // 18. Close app
    if let Some(app) = strip_after_prefix(&low, &["close ", "quit ", "exit ", "kill ", "cerrar ", "fermer "])
        .or_else(|| strip_after_prefix(&norm, &["اغلق ", "قفل "]))
    {
        return ParsedIntent::simple(
            "close_app",
            vec![("app", Value::String(map_multilingual_app_name(app)))],
            "builtin",
        );
    }

    // 19. Open URL or app (handles "open youtube.com on the browser", "open github", "open firefox", etc.)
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

    ParsedIntent::simple(
        "reply",
        vec![(
            "text",
            Value::String(format!(
                "I heard '{text}'. Configure Claude 5.6, Gemini Helium/4, OpenAI GPT-6.2, or local Ollama (Gemma 4) in Gaza AI Settings for full conversational control, or try commands like 'open firefox', 'close firefox', or 'dark mode'."
            )),
        )],
        "builtin",
    )
}

//! Persistent GazaOS AI configuration (customizable hotword, continuous conversation timeout, all languages, Claude/Ollama/Gemini).

use std::env;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use crate::json::{self, Value};

#[derive(Debug, Clone)]
pub struct GazaAIConfig {
    // Customizable wake hotword (default: "hey gaza")
    pub hotword: String,
    pub hotword_aliases: Vec<String>,
    pub hotword_sensitivity: f64,

    // Continuous conversation & multilingual voice I/O
    pub voice_enabled: bool,
    pub tts_enabled: bool,
    pub continuous_conversation: bool,
    pub conversation_silence_timeout_seconds: u64, // Default: 10 seconds (user-configurable)
    pub conversation_history_turns: usize,
    pub speech_language: String, // "auto" (all languages auto-detect) or ISO-639-1 code ("ar", "en", "fr", ...)
    pub whisper_bin: String,
    pub whisper_model_path: String, // Multilingual Whisper model (ggml-base.bin supports 99+ languages)
    pub listen_chunk_seconds: u64,
    pub command_timeout_seconds: u64,

    // AI Backend: "auto" | "claude" | "ollama" | "openai_compat" | "builtin"
    pub ai_provider: String,

    // Anthropic Claude Messages API
    pub claude_api_url: String,
    pub claude_model: String,
    pub claude_api_key: String,

    // Local Offline Ollama
    pub ollama_url: String,
    pub ollama_model: String,

    // OpenAI / Gemini-compatible API
    pub api_base_url: String,
    pub api_model: String,
    pub api_key: String,

    // Safety & execution
    pub allow_shell_commands: bool,
    pub confirm_destructive_actions: bool,

    // Behavior learning & proactive suggestion popups
    pub learning_enabled: bool,
    pub suggestions_enabled: bool,
    pub suggestion_check_interval_sec: u64,
    pub suggestion_cooldown_minutes: u64,
    pub min_habit_occurrences: usize,
    pub quiet_hours_start: u32,
    pub quiet_hours_end: u32,
}

impl Default for GazaAIConfig {
    fn default() -> Self {
        Self {
            hotword: "hey gaza".into(),
            hotword_aliases: vec![
                "hey gaza".into(),
                "hi gaza".into(),
                "okay gaza".into(),
                "يا غزة".into(),
                "هاي غزة".into(),
            ],
            hotword_sensitivity: 0.75,

            voice_enabled: true,
            tts_enabled: true,
            continuous_conversation: true,
            conversation_silence_timeout_seconds: 10,
            conversation_history_turns: 12,
            speech_language: "auto".into(),
            whisper_bin: "whisper-cli".into(),
            whisper_model_path: "/usr/share/gaza-ai/models/ggml-base.bin".into(),
            listen_chunk_seconds: 3,
            command_timeout_seconds: 6,

            ai_provider: "auto".into(),

            claude_api_url: "https://api.anthropic.com/v1/messages".into(),
            claude_model: "claude-sonnet-4-5".into(),
            claude_api_key: String::new(),

            ollama_url: "http://127.0.0.1:11434".into(),
            ollama_model: "llama3.2:3b".into(),

            api_base_url: "https://generativelanguage.googleapis.com/v1beta/openai".into(),
            api_model: "gemini-2.5-flash".into(),
            api_key: String::new(),

            allow_shell_commands: true,
            confirm_destructive_actions: true,

            learning_enabled: true,
            suggestions_enabled: true,
            suggestion_check_interval_sec: 120,
            suggestion_cooldown_minutes: 60,
            min_habit_occurrences: 3,
            quiet_hours_start: 23,
            quiet_hours_end: 7,
        }
    }
}

pub fn default_config_dir() -> PathBuf {
    if let Ok(xdg) = env::var("XDG_CONFIG_HOME") {
        if !xdg.trim().is_empty() {
            return PathBuf::from(xdg).join("gaza-ai");
        }
    }
    PathBuf::from(env::var("HOME").unwrap_or_else(|_| "/tmp".into()))
        .join(".config")
        .join("gaza-ai")
}

pub fn default_data_dir() -> PathBuf {
    if let Ok(xdg) = env::var("XDG_DATA_HOME") {
        if !xdg.trim().is_empty() {
            return PathBuf::from(xdg).join("gaza-ai");
        }
    }
    PathBuf::from(env::var("HOME").unwrap_or_else(|_| "/tmp".into()))
        .join(".local")
        .join("share")
        .join("gaza-ai")
}

impl GazaAIConfig {
    pub fn config_path(config_dir: Option<&Path>) -> PathBuf {
        config_dir
            .map(PathBuf::from)
            .unwrap_or_else(default_config_dir)
            .join("config.json")
    }

    pub fn load(config_dir: Option<&Path>) -> Self {
        let path = Self::config_path(config_dir);
        if !path.exists() {
            let cfg = Self::default();
            let _ = cfg.save(config_dir);
            return cfg;
        }
        let Ok(raw) = fs::read_to_string(&path) else {
            return Self::default();
        };
        let Ok(val) = json::parse(&raw) else {
            return Self::default();
        };
        Self::from_json(&val)
    }

    pub fn from_json(val: &Value) -> Self {
        let mut cfg = Self::default();
        if let Some(s) = val.get("hotword").and_then(Value::as_str) {
            cfg.hotword = s.to_string();
        }
        if let Some(arr) = val.get("hotword_aliases").and_then(Value::as_array) {
            let list: Vec<String> = arr
                .iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect();
            if !list.is_empty() {
                cfg.hotword_aliases = list;
            }
        }
        if let Some(n) = val.get("hotword_sensitivity").and_then(Value::as_f64) {
            cfg.hotword_sensitivity = n;
        }
        if let Some(b) = val.get("voice_enabled").and_then(Value::as_bool) {
            cfg.voice_enabled = b;
        }
        if let Some(b) = val.get("tts_enabled").and_then(Value::as_bool) {
            cfg.tts_enabled = b;
        }
        if let Some(b) = val.get("continuous_conversation").and_then(Value::as_bool) {
            cfg.continuous_conversation = b;
        }
        if let Some(n) = val
            .get("conversation_silence_timeout_seconds")
            .and_then(Value::as_i64)
        {
            cfg.conversation_silence_timeout_seconds = n.clamp(2, 600) as u64;
        }
        if let Some(n) = val.get("conversation_history_turns").and_then(Value::as_i64) {
            cfg.conversation_history_turns = n.clamp(2, 50) as usize;
        }
        if let Some(s) = val.get("speech_language").and_then(Value::as_str) {
            let trimmed = s.trim().to_lowercase();
            if !trimmed.is_empty() {
                cfg.speech_language = trimmed;
            }
        }
        if let Some(s) = val.get("whisper_bin").and_then(Value::as_str) {
            cfg.whisper_bin = s.to_string();
        }
        if let Some(s) = val.get("whisper_model_path").and_then(Value::as_str) {
            cfg.whisper_model_path = s.to_string();
        }
        if let Some(n) = val.get("listen_chunk_seconds").and_then(Value::as_i64) {
            cfg.listen_chunk_seconds = n.max(1) as u64;
        }
        if let Some(n) = val.get("command_timeout_seconds").and_then(Value::as_i64) {
            cfg.command_timeout_seconds = n.max(2) as u64;
        }
        if let Some(s) = val.get("ai_provider").and_then(Value::as_str) {
            cfg.ai_provider = s.to_string();
        }
        if let Some(s) = val.get("claude_api_url").and_then(Value::as_str) {
            cfg.claude_api_url = s.to_string();
        }
        if let Some(s) = val.get("claude_model").and_then(Value::as_str) {
            cfg.claude_model = s.to_string();
        }
        if let Some(s) = val.get("claude_api_key").and_then(Value::as_str) {
            cfg.claude_api_key = s.to_string();
        }
        if let Some(s) = val.get("ollama_url").and_then(Value::as_str) {
            cfg.ollama_url = s.to_string();
        }
        if let Some(s) = val.get("ollama_model").and_then(Value::as_str) {
            cfg.ollama_model = s.to_string();
        }
        if let Some(s) = val.get("api_base_url").and_then(Value::as_str) {
            cfg.api_base_url = s.to_string();
        }
        if let Some(s) = val.get("api_model").and_then(Value::as_str) {
            cfg.api_model = s.to_string();
        }
        if let Some(s) = val.get("api_key").and_then(Value::as_str) {
            cfg.api_key = s.to_string();
        }
        if let Some(b) = val.get("allow_shell_commands").and_then(Value::as_bool) {
            cfg.allow_shell_commands = b;
        }
        if let Some(b) = val.get("confirm_destructive_actions").and_then(Value::as_bool) {
            cfg.confirm_destructive_actions = b;
        }
        if let Some(b) = val.get("learning_enabled").and_then(Value::as_bool) {
            cfg.learning_enabled = b;
        }
        if let Some(b) = val.get("suggestions_enabled").and_then(Value::as_bool) {
            cfg.suggestions_enabled = b;
        }
        if let Some(n) = val
            .get("suggestion_check_interval_sec")
            .and_then(Value::as_i64)
        {
            cfg.suggestion_check_interval_sec = n.max(15) as u64;
        }
        if let Some(n) = val.get("suggestion_cooldown_minutes").and_then(Value::as_i64) {
            cfg.suggestion_cooldown_minutes = n.max(1) as u64;
        }
        if let Some(n) = val.get("min_habit_occurrences").and_then(Value::as_i64) {
            cfg.min_habit_occurrences = n.max(1) as usize;
        }
        if let Some(n) = val.get("quiet_hours_start").and_then(Value::as_i64) {
            cfg.quiet_hours_start = (n.rem_euclid(24)) as u32;
        }
        if let Some(n) = val.get("quiet_hours_end").and_then(Value::as_i64) {
            cfg.quiet_hours_end = (n.rem_euclid(24)) as u32;
        }
        cfg
    }

    pub fn to_json(&self) -> Value {
        json::obj(vec![
            ("hotword", Value::String(self.hotword.clone())),
            (
                "hotword_aliases",
                Value::Array(
                    self.hotword_aliases
                        .iter()
                        .cloned()
                        .map(Value::String)
                        .collect(),
                ),
            ),
            ("hotword_sensitivity", Value::Number(self.hotword_sensitivity)),
            ("voice_enabled", Value::Bool(self.voice_enabled)),
            ("tts_enabled", Value::Bool(self.tts_enabled)),
            ("continuous_conversation", Value::Bool(self.continuous_conversation)),
            (
                "conversation_silence_timeout_seconds",
                Value::Number(self.conversation_silence_timeout_seconds as f64),
            ),
            (
                "conversation_history_turns",
                Value::Number(self.conversation_history_turns as f64),
            ),
            ("speech_language", Value::String(self.speech_language.clone())),
            ("whisper_bin", Value::String(self.whisper_bin.clone())),
            (
                "whisper_model_path",
                Value::String(self.whisper_model_path.clone()),
            ),
            (
                "listen_chunk_seconds",
                Value::Number(self.listen_chunk_seconds as f64),
            ),
            (
                "command_timeout_seconds",
                Value::Number(self.command_timeout_seconds as f64),
            ),
            ("ai_provider", Value::String(self.ai_provider.clone())),
            ("claude_api_url", Value::String(self.claude_api_url.clone())),
            ("claude_model", Value::String(self.claude_model.clone())),
            ("claude_api_key", Value::String(self.claude_api_key.clone())),
            ("ollama_url", Value::String(self.ollama_url.clone())),
            ("ollama_model", Value::String(self.ollama_model.clone())),
            ("api_base_url", Value::String(self.api_base_url.clone())),
            ("api_model", Value::String(self.api_model.clone())),
            ("api_key", Value::String(self.api_key.clone())),
            ("allow_shell_commands", Value::Bool(self.allow_shell_commands)),
            (
                "confirm_destructive_actions",
                Value::Bool(self.confirm_destructive_actions),
            ),
            ("learning_enabled", Value::Bool(self.learning_enabled)),
            ("suggestions_enabled", Value::Bool(self.suggestions_enabled)),
            (
                "suggestion_check_interval_sec",
                Value::Number(self.suggestion_check_interval_sec as f64),
            ),
            (
                "suggestion_cooldown_minutes",
                Value::Number(self.suggestion_cooldown_minutes as f64),
            ),
            (
                "min_habit_occurrences",
                Value::Number(self.min_habit_occurrences as f64),
            ),
            ("quiet_hours_start", Value::Number(self.quiet_hours_start as f64)),
            ("quiet_hours_end", Value::Number(self.quiet_hours_end as f64)),
        ])
    }

    pub fn save(&self, config_dir: Option<&Path>) -> Result<PathBuf, String> {
        let path = Self::config_path(config_dir);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let body = format!("{}\n", self.to_json().to_json_pretty());
        fs::write(&path, body).map_err(|e| e.to_string())?;
        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
        Ok(path)
    }

    pub fn set_hotword(&mut self, new_hotword: &str, config_dir: Option<&Path>) -> Result<String, String> {
        let cleaned = new_hotword
            .trim()
            .to_lowercase()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if cleaned.chars().count() < 2 {
            return Err("Hotword must be at least 2 characters long.".into());
        }
        self.hotword = cleaned.clone();
        let mut aliases = vec![cleaned.clone()];
        if let Some(stem) = cleaned.strip_prefix("hey ") {
            let s = stem.trim();
            if !s.is_empty() {
                aliases.push(format!("hi {s}"));
                aliases.push(format!("okay {s}"));
            }
        }
        self.hotword_aliases = aliases;
        self.save(config_dir)?;
        Ok(cleaned)
    }

    pub fn set_silence_timeout(&mut self, seconds: u64, config_dir: Option<&Path>) -> Result<u64, String> {
        if !(2..=600).contains(&seconds) {
            return Err("Silence timeout must be between 2 and 600 seconds.".into());
        }
        self.conversation_silence_timeout_seconds = seconds;
        self.save(config_dir)?;
        Ok(seconds)
    }

    pub fn set_language(&mut self, lang: &str, config_dir: Option<&Path>) -> Result<String, String> {
        let cleaned = lang.trim().to_lowercase();
        if cleaned.is_empty() {
            return Err("Language cannot be empty (use 'auto' or an ISO code like 'ar', 'en', 'fr').".into());
        }
        self.speech_language = cleaned.clone();
        self.save(config_dir)?;
        Ok(cleaned)
    }

    pub fn effective_claude_key(&self) -> String {
        let k = self.claude_api_key.trim();
        if !k.is_empty() {
            return k.to_string();
        }
        env::var("ANTHROPIC_API_KEY").unwrap_or_default().trim().to_string()
    }

    pub fn effective_openai_key(&self) -> String {
        let k = self.api_key.trim();
        if !k.is_empty() {
            return k.to_string();
        }
        env::var("GAZA_AI_API_KEY")
            .or_else(|_| env::var("OPENAI_API_KEY"))
            .unwrap_or_default()
            .trim()
            .to_string()
    }
}

//! Persistent GazaOS AI configuration — latest verified Dec 2026 models (Claude 5.6, Gemini 4 / Helium, OpenAI GPT-6.2, Ollama Gemma 4 / Qwen 4).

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
    pub conversation_silence_timeout_seconds: u64,
    pub conversation_history_turns: usize,
    pub speech_language: String, // "auto" (all languages) or ISO-639-1 code
    pub whisper_bin: String,
    pub whisper_model_path: String,
    pub listen_chunk_seconds: u64,
    pub command_timeout_seconds: u64,

    // AI Backend: "auto" | "claude" | "gemini" | "openai" | "ollama" | "builtin"
    pub ai_provider: String,

    // Anthropic Claude Messages API (API version 2026-10-21; default claude-sonnet-5-6)
    pub claude_api_url: String,
    pub claude_api_version: String,
    pub claude_model: String,
    pub claude_api_key: String,

    // Google Gemini API (default gemini-helium; supports gemini-4-neon, gemini-4-carbon, gemini-3.5-flash-lite)
    pub gemini_api_url: String,
    pub gemini_model: String,
    pub gemini_api_key: String,
    // Google Gemini 3.8 Neural TTS (132 languages, GA Sept 2026: gemini-3.8-flash-lite-tts / gemini-3.8-flash-tts)
    pub gemini_tts_model: String,
    pub gemini_tts_voice: String,

    // OpenAI API (default gpt-6.2-sol; supports gpt-6.3-astra, gpt-6.1-terra; STT: gpt-transcribe)
    pub openai_api_url: String,
    pub openai_model: String,
    pub openai_stt_model: String,
    pub openai_api_key: String,

    // Local Offline Ollama (default gemma4:e4b — 140+ languages; supports gemma4:12b, qwen4:35b-a3b)
    pub ollama_url: String,
    pub ollama_model: String,

    // Safety, autonomous live-screen human control & execution
    pub allow_shell_commands: bool,
    pub confirm_destructive_actions: bool,
    pub computer_use_enabled: bool,
    pub agent_max_steps: usize,

    // Behavior learning & proactive suggestion popups
    pub learning_enabled: bool,
    pub suggestions_enabled: bool,
    pub suggestion_check_interval_sec: u64,
    pub suggestion_cooldown_minutes: u64,
    pub min_habit_occurrences: usize,
    pub quiet_hours_start: u32,
    pub quiet_hours_end: u32,

    // GazaOS Exclusive OS-Native Superpowers
    pub privacy_shield_active: bool,
    pub privacy_previous_provider: String,
    pub recall_enabled: bool,
    pub live_subtitles_target_lang: String,
    pub active_smart_mode: String,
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
            claude_api_version: "2026-10-21".into(),
            claude_model: "claude-sonnet-5-6".into(),
            claude_api_key: String::new(),

            gemini_api_url: "https://generativelanguage.googleapis.com/v1beta/openai".into(),
            gemini_model: "gemini-helium".into(),
            gemini_api_key: String::new(),
            gemini_tts_model: "gemini-3.8-flash-lite-tts".into(),
            gemini_tts_voice: "Kore".into(),

            openai_api_url: "https://api.openai.com/v1".into(),
            openai_model: "gpt-6.2-sol".into(),
            openai_stt_model: "gpt-transcribe".into(),
            openai_api_key: String::new(),

            ollama_url: "http://127.0.0.1:11434".into(),
            ollama_model: "gemma4:e4b".into(),

            allow_shell_commands: true,
            confirm_destructive_actions: true,
            computer_use_enabled: true,
            agent_max_steps: 25,

            learning_enabled: true,
            suggestions_enabled: true,
            suggestion_check_interval_sec: 120,
            suggestion_cooldown_minutes: 60,
            min_habit_occurrences: 3,
            quiet_hours_start: 23,
            quiet_hours_end: 7,

            privacy_shield_active: false,
            privacy_previous_provider: "auto".into(),
            recall_enabled: true,
            live_subtitles_target_lang: "ar".into(),
            active_smart_mode: "normal".into(),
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
        if let Some(s) = val.get("claude_api_version").and_then(Value::as_str) {
            cfg.claude_api_version = s.to_string();
        }
        if let Some(s) = val.get("claude_model").and_then(Value::as_str) {
            // Auto-migrate retired claude-sonnet-4-5 to latest claude-sonnet-5-6
            cfg.claude_model = if s == "claude-sonnet-4-5" {
                "claude-sonnet-5-6".into()
            } else {
                s.to_string()
            };
        }
        if let Some(s) = val.get("claude_api_key").and_then(Value::as_str) {
            cfg.claude_api_key = s.to_string();
        }
        if let Some(s) = val.get("gemini_api_url").and_then(Value::as_str) {
            cfg.gemini_api_url = s.to_string();
        }
        if let Some(s) = val.get("gemini_model").and_then(Value::as_str) {
            cfg.gemini_model = s.to_string();
        }
        if let Some(s) = val.get("gemini_api_key").and_then(Value::as_str) {
            cfg.gemini_api_key = s.to_string();
        }
        if let Some(s) = val.get("gemini_tts_model").and_then(Value::as_str) {
            if !s.trim().is_empty() {
                cfg.gemini_tts_model = s.trim().to_string();
            }
        }
        if let Some(s) = val.get("gemini_tts_voice").and_then(Value::as_str) {
            if !s.trim().is_empty() {
                cfg.gemini_tts_voice = s.trim().to_string();
            }
        }
        if let Some(s) = val.get("openai_api_url").and_then(Value::as_str) {
            cfg.openai_api_url = s.to_string();
        }
        if let Some(s) = val.get("openai_model").and_then(Value::as_str) {
            cfg.openai_model = s.to_string();
        }
        if let Some(s) = val.get("openai_stt_model").and_then(Value::as_str) {
            if !s.trim().is_empty() {
                cfg.openai_stt_model = s.trim().to_string();
            }
        }
        if let Some(s) = val.get("openai_api_key").and_then(Value::as_str) {
            cfg.openai_api_key = s.to_string();
        }
        if let Some(s) = val.get("ollama_url").and_then(Value::as_str) {
            cfg.ollama_url = s.to_string();
        }
        if let Some(s) = val.get("ollama_model").and_then(Value::as_str) {
            cfg.ollama_model = s.to_string();
        }
        if let Some(b) = val.get("allow_shell_commands").and_then(Value::as_bool) {
            cfg.allow_shell_commands = b;
        }
        if let Some(b) = val.get("confirm_destructive_actions").and_then(Value::as_bool) {
            cfg.confirm_destructive_actions = b;
        }
        if let Some(b) = val.get("computer_use_enabled").and_then(Value::as_bool) {
            cfg.computer_use_enabled = b;
        }
        if let Some(n) = val.get("agent_max_steps").and_then(Value::as_i64) {
            cfg.agent_max_steps = n.clamp(3, 60) as usize;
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
        if let Some(b) = val.get("privacy_shield_active").and_then(Value::as_bool) {
            cfg.privacy_shield_active = b;
        }
        if let Some(s) = val.get("privacy_previous_provider").and_then(Value::as_str) {
            if !s.trim().is_empty() {
                cfg.privacy_previous_provider = s.trim().to_string();
            }
        }
        if let Some(b) = val.get("recall_enabled").and_then(Value::as_bool) {
            cfg.recall_enabled = b;
        }
        if let Some(s) = val.get("live_subtitles_target_lang").and_then(Value::as_str) {
            if !s.trim().is_empty() {
                cfg.live_subtitles_target_lang = s.trim().to_lowercase();
            }
        }
        if let Some(s) = val.get("active_smart_mode").and_then(Value::as_str) {
            if !s.trim().is_empty() {
                cfg.active_smart_mode = s.trim().to_lowercase();
            }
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
            (
                "claude_api_version",
                Value::String(self.claude_api_version.clone()),
            ),
            ("claude_model", Value::String(self.claude_model.clone())),
            ("claude_api_key", Value::String(self.claude_api_key.clone())),
            ("gemini_api_url", Value::String(self.gemini_api_url.clone())),
            ("gemini_model", Value::String(self.gemini_model.clone())),
            ("gemini_api_key", Value::String(self.gemini_api_key.clone())),
            ("gemini_tts_model", Value::String(self.gemini_tts_model.clone())),
            ("gemini_tts_voice", Value::String(self.gemini_tts_voice.clone())),
            ("openai_api_url", Value::String(self.openai_api_url.clone())),
            ("openai_model", Value::String(self.openai_model.clone())),
            ("openai_stt_model", Value::String(self.openai_stt_model.clone())),
            ("openai_api_key", Value::String(self.openai_api_key.clone())),
            ("ollama_url", Value::String(self.ollama_url.clone())),
            ("ollama_model", Value::String(self.ollama_model.clone())),
            ("allow_shell_commands", Value::Bool(self.allow_shell_commands)),
            (
                "confirm_destructive_actions",
                Value::Bool(self.confirm_destructive_actions),
            ),
            ("computer_use_enabled", Value::Bool(self.computer_use_enabled)),
            ("agent_max_steps", Value::Number(self.agent_max_steps as f64)),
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
            ("privacy_shield_active", Value::Bool(self.privacy_shield_active)),
            (
                "privacy_previous_provider",
                Value::String(self.privacy_previous_provider.clone()),
            ),
            ("recall_enabled", Value::Bool(self.recall_enabled)),
            (
                "live_subtitles_target_lang",
                Value::String(self.live_subtitles_target_lang.clone()),
            ),
            (
                "active_smart_mode",
                Value::String(self.active_smart_mode.clone()),
            ),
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

    pub fn effective_gemini_key(&self) -> String {
        let k = self.gemini_api_key.trim();
        if !k.is_empty() {
            return k.to_string();
        }
        env::var("GEMINI_API_KEY")
            .or_else(|_| env::var("GOOGLE_API_KEY"))
            .unwrap_or_default()
            .trim()
            .to_string()
    }

    pub fn effective_openai_key(&self) -> String {
        let k = self.openai_api_key.trim();
        if !k.is_empty() {
            return k.to_string();
        }
        env::var("OPENAI_API_KEY").unwrap_or_default().trim().to_string()
    }
}

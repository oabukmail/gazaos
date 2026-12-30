//! Multilingual customizable hotword detector & PipeWire / Whisper (all languages) / TTS voice engine.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::config::GazaAIConfig;

/// Normalize Unicode speech text across all languages (strips punctuation & Arabic diacritics/tashkeel).
pub fn normalize_speech(text: &str) -> String {
    let mut cleaned = String::with_capacity(text.len());
    for ch in text.to_lowercase().chars() {
        // Strip Arabic diacritics (tashkeel) and tatweel
        if ('\u{064B}'..='\u{065F}').contains(&ch) || ch == '\u{0670}' || ch == '\u{0640}' {
            continue;
        }
        // Normalize common Arabic orthographic variants for reliable voice matching
        let mapped = match ch {
            'أ' | 'إ' | 'آ' | 'ٱ' => 'ا',
            'ة' => 'ه',
            'ى' => 'ي',
            c if c.is_alphanumeric() || c.is_whitespace() => c,
            _ => ' ',
        };
        cleaned.push(mapped);
    }
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Infer an espeak-ng / speech-dispatcher language code from Unicode script when speech_language == "auto".
pub fn detect_tts_lang(text: &str, configured_lang: &str) -> String {
    let cfg = configured_lang.trim().to_lowercase();
    if !cfg.is_empty() && cfg != "auto" {
        return cfg;
    }
    for ch in text.chars() {
        let cp = ch as u32;
        if (0x0600..=0x06FF).contains(&cp) || (0x0750..=0x077F).contains(&cp) {
            return "ar".into();
        }
        if (0x0400..=0x04FF).contains(&cp) {
            return "ru".into();
        }
        if (0x0370..=0x03FF).contains(&cp) {
            return "el".into();
        }
        if (0x0900..=0x097F).contains(&cp) {
            return "hi".into();
        }
        if (0x3040..=0x30FF).contains(&cp) {
            return "ja".into();
        }
        if (0xAC00..=0xD7AF).contains(&cp) {
            return "ko".into();
        }
        if (0x4E00..=0x9FFF).contains(&cp) {
            return "zh".into();
        }
    }
    "en".into()
}

fn similarity_ratio(a: &str, b: &str) -> f64 {
    if a == b {
        return 1.0;
    }
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    let max_len = a_chars.len().max(b_chars.len());
    if max_len == 0 {
        return 1.0;
    }
    let mut prev: Vec<usize> = (0..=b_chars.len()).collect();
    let mut curr = vec![0usize; b_chars.len() + 1];
    for (i, ac) in a_chars.iter().enumerate() {
        curr[0] = i + 1;
        for (j, bc) in b_chars.iter().enumerate() {
            let cost = if ac == bc { 0 } else { 1 };
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    let dist = prev[b_chars.len()];
    1.0 - (dist as f64 / max_len as f64)
}

#[derive(Debug, Clone)]
pub struct HotwordMatch {
    pub matched: bool,
    pub matched_phrase: String,
    pub remainder_command: String,
    pub score: f64,
}

pub struct HotwordDetector {
    config: GazaAIConfig,
}

impl HotwordDetector {
    pub fn new(config: GazaAIConfig) -> Self {
        Self { config }
    }

    pub fn reload(&mut self, config: GazaAIConfig) {
        self.config = config;
    }

    pub fn candidate_phrases(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut push_unique = |raw: &str| {
            let norm = normalize_speech(raw);
            if !norm.is_empty() && !out.contains(&norm) {
                out.push(norm);
            }
        };
        push_unique(&self.config.hotword);
        for alias in &self.config.hotword_aliases {
            push_unique(alias);
        }
        out
    }

    pub fn detect(&self, transcript: &str) -> HotwordMatch {
        let norm = normalize_speech(transcript);
        if norm.is_empty() {
            return HotwordMatch {
                matched: false,
                matched_phrase: String::new(),
                remainder_command: String::new(),
                score: 0.0,
            };
        }
        let words: Vec<&str> = norm.split_whitespace().collect();
        let threshold = self.config.hotword_sensitivity.clamp(0.50, 0.98);

        let mut best_score = 0.0_f64;
        let mut best_phrase = String::new();
        let mut best_end = 0usize;

        for phrase in self.candidate_phrases() {
            let p_words: Vec<&str> = phrase.split_whitespace().collect();
            let plen = p_words.len();
            if plen == 0 || words.len() < plen {
                continue;
            }
            for i in 0..=(words.len() - plen) {
                let window = words[i..i + plen].join(" ");
                if window == phrase {
                    let remainder = words[i + plen..].join(" ");
                    return HotwordMatch {
                        matched: true,
                        matched_phrase: phrase,
                        remainder_command: remainder,
                        score: 1.0,
                    };
                }
                let ratio = similarity_ratio(&window, &phrase);
                if ratio > best_score {
                    best_score = ratio;
                    best_phrase = phrase.clone();
                    best_end = i + plen;
                }
            }
        }

        if best_score >= threshold {
            let remainder = words[best_end..].join(" ");
            HotwordMatch {
                matched: true,
                matched_phrase: best_phrase,
                remainder_command: remainder,
                score: (best_score * 1000.0).round() / 1000.0,
            }
        } else {
            HotwordMatch {
                matched: false,
                matched_phrase: String::new(),
                remainder_command: String::new(),
                score: (best_score * 1000.0).round() / 1000.0,
            }
        }
    }
}

pub fn command_exists(bin: &str) -> bool {
    if Path::new(bin).is_file() {
        return true;
    }
    let Ok(path_var) = env::var("PATH") else {
        return false;
    };
    path_var
        .split(':')
        .any(|dir| Path::new(dir).join(bin).is_file())
}

pub struct SpeechEngine {
    pub config: GazaAIConfig,
}

impl SpeechEngine {
    pub fn new(config: GazaAIConfig) -> Self {
        Self { config }
    }

    pub fn record_wav(&self, duration_sec: u64) -> Option<PathBuf> {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = env::temp_dir().join(format!("gaza-ai-{nanos}.wav"));
        let sec = duration_sec.max(1).to_string();

        let _status = if command_exists("pw-record") {
            Command::new("timeout")
                .args([
                    &sec,
                    "pw-record",
                    "--rate=16000",
                    "--channels=1",
                    "--format=s16",
                    tmp.to_str()?,
                ])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .ok()
        } else if command_exists("arecord") {
            Command::new("arecord")
                .args([
                    "-q",
                    "-d",
                    &sec,
                    "-f",
                    "S16_LE",
                    "-r",
                    "16000",
                    "-c",
                    "1",
                    tmp.to_str()?,
                ])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .ok()
        } else {
            None
        };

        if let Ok(meta) = fs::metadata(&tmp) {
            if meta.len() > 1024 {
                return Some(tmp);
            }
        }
        let _ = fs::remove_file(&tmp);
        None
    }

    pub fn transcribe_file(&self, wav_path: &Path) -> String {
        // Multilingual whisper.cpp CLI: passes `-l auto` (or user's ISO language) for 99+ languages
        if command_exists(&self.config.whisper_bin)
            && Path::new(&self.config.whisper_model_path).is_file()
        {
            let lang = if self.config.speech_language.trim().is_empty() {
                "auto"
            } else {
                self.config.speech_language.trim()
            };
            if let Ok(out) = Command::new(&self.config.whisper_bin)
                .args([
                    "-m",
                    &self.config.whisper_model_path,
                    "-l",
                    lang,
                    "-f",
                    wav_path.to_str().unwrap_or_default(),
                    "--no-timestamps",
                    "-nt",
                ])
                .output()
            {
                if out.status.success() {
                    return String::from_utf8_lossy(&out.stdout)
                        .lines()
                        .map(str::trim)
                        .filter(|l| !l.is_empty() && !l.starts_with('['))
                        .collect::<Vec<_>>()
                        .join(" ");
                }
            }
        }
        String::new()
    }

    pub fn listen_once(&self, duration_sec: Option<u64>) -> String {
        let Some(wav) = self.record_wav(duration_sec.unwrap_or(self.config.listen_chunk_seconds))
        else {
            return String::new();
        };
        let text = self.transcribe_file(&wav);
        let _ = fs::remove_file(&wav);
        text
    }

    pub fn speak(&self, text: &str) {
        let msg = text.trim();
        if !self.config.tts_enabled || msg.is_empty() {
            return;
        }
        let lang = detect_tts_lang(msg, &self.config.speech_language);
        if command_exists("spd-say") {
            let _ = Command::new("spd-say")
                .args(["-l", &lang, "-w", msg])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
        } else if command_exists("espeak-ng") {
            let _ = Command::new("espeak-ng")
                .args(["-v", &lang, "-s", "165", msg])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
        }
    }
}

//! Customizable Rust hotword detector (default "hey gaza") & PipeWire/whisper.cpp/espeak-ng voice I/O.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::config::GazaAIConfig;

pub fn normalize_speech(text: &str) -> String {
    let cleaned: String = text
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() || c.is_whitespace() { c } else { ' ' })
        .collect();
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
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
    // Levenshtein distance
    let mut prev: Vec<usize> = (0..=b_chars.len()).collect();
    let mut curr = vec![0usize; b_chars.len() + 1];
    for (i, ac) in a_chars.iter().enumerate() {
        curr[0] = i + 1;
        for (j, bc) in b_chars.iter().enumerate() {
            let cost = if ac == bc { 0 } else { 1 };
            curr[j + 1] = (prev[j + 1] + 1)
                .min(curr[j] + 1)
                .min(prev[j] + cost);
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

        let status = if command_exists("pw-record") {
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

        let _ = status;
        if let Ok(meta) = fs::metadata(&tmp) {
            if meta.len() > 1024 {
                return Some(tmp);
            }
        }
        let _ = fs::remove_file(&tmp);
        None
    }

    pub fn transcribe_file(&self, wav_path: &Path) -> String {
        // Native C++/Rust whisper.cpp CLI (offline, zero Python!)
        if command_exists(&self.config.whisper_bin)
            && Path::new(&self.config.whisper_model_path).is_file()
        {
            if let Ok(out) = Command::new(&self.config.whisper_bin)
                .args([
                    "-m",
                    &self.config.whisper_model_path,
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
        if command_exists("spd-say") {
            let _ = Command::new("spd-say")
                .args(["-w", msg])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
        } else if command_exists("espeak-ng") {
            let _ = Command::new("espeak-ng")
                .args(["-s", "165", msg])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
        }
    }
}

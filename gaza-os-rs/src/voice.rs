//! Multilingual customizable hotword detector, VAD recorder, Gemini/OpenAI/Whisper STT,
//! Gemini 3.8 Flash-Lite neural TTS & offline espeak-ng fallback with strict Speech-to-Speech vs Text-to-Text gating.

use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::config::GazaAIConfig;
use crate::json::{self, Value};
use crate::vision::base64_encode;

/// Strict modality enforcement:
/// - `InteractionMode::Speech` (voice input) -> responds in speech (+ text log).
/// - `InteractionMode::Text` (typed text input) -> responds in text ONLY (never speaks aloud).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InteractionMode {
    Text,
    Speech,
}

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

/// Clean an assistant reply so it sounds natural when spoken aloud (strips internal action logs & markdown).
pub fn sanitize_for_speech(text: &str) -> String {
    let base = text.split(" [Actions:").next().unwrap_or(text);
    let mut out = String::with_capacity(base.len());
    for ch in base.chars() {
        match ch {
            '*' | '`' | '#' | '_' | '~' => out.push(' '),
            '\n' | '\r' | '\t' => out.push(' '),
            _ => out.push(ch),
        }
    }
    let collapsed = out.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = collapsed.trim();
    if trimmed.chars().count() <= 600 {
        trimmed.to_string()
    } else {
        let short: String = trimmed.chars().take(597).collect();
        format!("{short}...")
    }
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

/// Pure-Rust base64 decoder (ignores ASCII whitespace).
pub fn base64_decode(input: &str) -> Option<Vec<u8>> {
    fn val(b: u8) -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' | b'-' => Some(62),
            b'/' | b'_' => Some(63),
            _ => None,
        }
    }
    let clean: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if clean.is_empty() {
        return Some(Vec::new());
    }
    let mut out = Vec::with_capacity((clean.len() * 3) / 4);
    let mut i = 0;
    while i < clean.len() {
        let a = val(*clean.get(i)?)?;
        let b = val(*clean.get(i + 1)?)?;
        out.push((a << 2) | (b >> 4));
        if i + 2 < clean.len() && clean[i + 2] != b'=' {
            let c = val(clean[i + 2])?;
            out.push((b << 4) | (c >> 2));
            if i + 3 < clean.len() && clean[i + 3] != b'=' {
                let d = val(clean[i + 3])?;
                out.push((c << 6) | d);
            }
        }
        i += 4;
    }
    Some(out)
}

/// Wrap raw 16-bit signed little-endian PCM bytes in a standard 44-byte RIFF/WAVE header.
pub fn pcm16_to_wav(pcm: &[u8], sample_rate: u32, channels: u16) -> Vec<u8> {
    let data_len = pcm.len() as u32;
    let byte_rate = sample_rate * (channels as u32) * 2;
    let block_align = channels * 2;
    let mut wav = Vec::with_capacity(44 + pcm.len());
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36u32.saturating_add(data_len)).to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes()); // PCM fmt chunk size
    wav.extend_from_slice(&1u16.to_le_bytes()); // AudioFormat = 1 (PCM)
    wav.extend_from_slice(&channels.to_le_bytes());
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&byte_rate.to_le_bytes());
    wav.extend_from_slice(&block_align.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes()); // BitsPerSample = 16
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    wav.extend_from_slice(pcm);
    wav
}

/// Return complete WAV bytes from Gemini TTS audio output:
/// Gemini 3.8 Flash/Flash-Lite TTS unary responses default to complete RIFF WAV (`audio/wav`);
/// only prepend a 24 kHz mono RIFF header if headerless PCM (`audio/l16`) is returned.
pub fn ensure_wav_bytes(raw_audio: &[u8], mime_type: &str) -> Vec<u8> {
    if raw_audio.len() >= 12 && &raw_audio[0..4] == b"RIFF" && &raw_audio[8..12] == b"WAVE" {
        return raw_audio.to_vec();
    }
    let rate = parse_rate_from_mime(mime_type).unwrap_or(24_000);
    pcm16_to_wav(raw_audio, rate, 1)
}

fn parse_rate_from_mime(mime: &str) -> Option<u32> {
    let low = mime.to_lowercase();
    let idx = low.find("rate=")?;
    let digits: String = low[idx + 5..]
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse::<u32>().ok()
}

/// Extract raw PCM payload slice from a RIFF/WAVE file (scans chunks safely, falls back to offset 44).
pub fn wav_pcm_payload(wav_bytes: &[u8]) -> &[u8] {
    if wav_bytes.len() >= 12 && &wav_bytes[0..4] == b"RIFF" && &wav_bytes[8..12] == b"WAVE" {
        let mut pos = 12usize;
        while pos + 8 <= wav_bytes.len() {
            let chunk_id = &wav_bytes[pos..pos + 4];
            let chunk_size = u32::from_le_bytes([
                wav_bytes[pos + 4],
                wav_bytes[pos + 5],
                wav_bytes[pos + 6],
                wav_bytes[pos + 7],
            ]) as usize;
            let data_start = pos + 8;
            if chunk_id == b"data" {
                let end = data_start.saturating_add(chunk_size).min(wav_bytes.len());
                // PipeWire/arecord sometimes writes 0xFFFFFFFF or 0 in streaming headers when terminated via timeout
                if chunk_size == 0 || end <= data_start {
                    return &wav_bytes[data_start..];
                }
                return &wav_bytes[data_start..end];
            }
            let step = 8usize.saturating_add(chunk_size + (chunk_size & 1));
            if step == 0 {
                break;
            }
            pos = pos.saturating_add(step);
        }
    }
    if wav_bytes.len() > 44 {
        &wav_bytes[44..]
    } else {
        &[]
    }
}

/// Compute normalized RMS amplitude (0.0..=1.0) for 16-bit signed little-endian PCM WAV data.
pub fn wav_rms_energy(wav_bytes: &[u8]) -> f64 {
    let pcm = wav_pcm_payload(wav_bytes);
    let n_samples = pcm.len() / 2;
    if n_samples == 0 {
        return 0.0;
    }
    let mut sum_sq = 0.0_f64;
    for chunk in pcm.chunks_exact(2) {
        let sample = i16::from_le_bytes([chunk[0], chunk[1]]) as f64 / 32768.0;
        sum_sq += sample * sample;
    }
    (sum_sq / n_samples as f64).sqrt()
}

/// Simple Voice Activity Detection (VAD) gate so silent recordings don't waste cloud STT calls.
pub fn wav_has_speech(wav_bytes: &[u8]) -> bool {
    wav_rms_energy(wav_bytes) >= 0.008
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

fn unique_tmp_path(prefix: &str, ext: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    env::temp_dir().join(format!("{prefix}-{nanos}.{ext}"))
}

fn curl_post_json(url: &str, headers: &[(&str, String)], body: &Value, timeout_sec: u64) -> Option<String> {
    if !command_exists("curl") {
        return None;
    }
    let body_str = body.to_json_string();
    let mut cmd = Command::new("curl");
    cmd.args([
        "-sS",
        "--max-time",
        &timeout_sec.to_string(),
        "-X",
        "POST",
        url,
        "-H",
        "Content-Type: application/json",
    ]);
    for (k, v) in headers {
        cmd.arg("-H").arg(format!("{k}: {v}"));
    }
    cmd.args(["--data-binary", "@-"]);
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());

    let mut child = cmd.spawn().ok()?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(body_str.as_bytes());
    }
    let out = child.wait_with_output().ok()?;
    if out.status.success() {
        Some(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        None
    }
}

pub struct SpeechEngine {
    pub config: GazaAIConfig,
}

impl SpeechEngine {
    pub fn new(config: GazaAIConfig) -> Self {
        Self { config }
    }

    /// True ONLY when user spoke (`InteractionMode::Speech`) AND `tts_enabled` is on.
    /// Text input (`InteractionMode::Text`) NEVER triggers speech output (strict Text-to-Text).
    pub fn should_speak(&self, mode: InteractionMode) -> bool {
        mode == InteractionMode::Speech && self.config.tts_enabled
    }

    /// Record a fixed-duration 16 kHz mono 16-bit PCM WAV clip via PipeWire (`pw-record`) or ALSA (`arecord`).
    pub fn record_wav(&self, duration_sec: u64) -> Option<PathBuf> {
        let tmp = unique_tmp_path("gaza-ai-rec", "wav");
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

    /// Smart VAD utterance recorder for natural Speech-to-Speech conversation:
    /// waits up to `max_wait_sec` for the user to start speaking, records continuously while talking,
    /// and stops cleanly after ~2s of trailing silence (or `max_record_sec`).
    pub fn record_utterance_vad<F>(&self, max_wait_sec: u64, max_record_sec: u64, is_stopped: F) -> Option<PathBuf>
    where
        F: Fn() -> bool,
    {
        let mut combined_pcm: Vec<u8> = Vec::new();
        let mut started = false;
        let mut waited = 0u64;
        let mut recorded = 0u64;
        let mut trailing_silence = 0u64;

        while !is_stopped() {
            if !started && waited >= max_wait_sec.max(1) {
                break;
            }
            if started && (trailing_silence >= 2 || recorded >= max_record_sec.max(3)) {
                break;
            }
            let Some(slice_path) = self.record_wav(1) else {
                break;
            };
            let bytes = fs::read(&slice_path).unwrap_or_default();
            let _ = fs::remove_file(&slice_path);
            let active = wav_has_speech(&bytes);
            if active {
                if !started {
                    started = true;
                }
                trailing_silence = 0;
                combined_pcm.extend_from_slice(wav_pcm_payload(&bytes));
                recorded += 1;
            } else if started {
                trailing_silence += 1;
                combined_pcm.extend_from_slice(wav_pcm_payload(&bytes));
                recorded += 1;
            } else {
                waited += 1;
            }
        }

        if !started || combined_pcm.len() < 1600 {
            return None;
        }
        let out_wav = unique_tmp_path("gaza-ai-utt", "wav");
        let wav_data = pcm16_to_wav(&combined_pcm, 16_000, 1);
        fs::write(&out_wav, wav_data).ok()?;
        Some(out_wav)
    }

    /// Build a Gemini native audio transcription payload (`generateContent` with `inlineData: audio/wav`).
    pub fn build_gemini_stt_payload(&self, wav_bytes: &[u8]) -> Value {
        let lang_hint = if self.config.speech_language == "auto" {
            "in its original spoken language (Arabic, English, or any language)"
        } else {
            &self.config.speech_language
        };
        let prompt = format!(
            "Transcribe the spoken audio verbatim {lang_hint}. Return ONLY the exact spoken words with no quotes, markdown, or commentary. If there is only silence or background noise, return an empty string."
        );
        let b64 = base64_encode(wav_bytes);
        json::obj(vec![
            (
                "contents",
                Value::Array(vec![json::obj(vec![
                    ("role", Value::String("user".into())),
                    (
                        "parts",
                        Value::Array(vec![
                            json::obj(vec![("text", Value::String(prompt))]),
                            json::obj(vec![(
                                "inlineData",
                                json::obj(vec![
                                    ("mimeType", Value::String("audio/wav".into())),
                                    ("data", Value::String(b64)),
                                ]),
                            )]),
                        ]),
                    ),
                ])]),
            ),
            (
                "generationConfig",
                json::obj(vec![
                    ("temperature", Value::Number(0.0)),
                    ("maxOutputTokens", Value::Number(256.0)),
                ]),
            ),
        ])
    }

    fn transcribe_via_gemini(&self, wav_bytes: &[u8]) -> Option<String> {
        let key = self.config.effective_gemini_key();
        if key.is_empty() {
            return None;
        }
        let payload = self.build_gemini_stt_payload(wav_bytes);
        // Prefer fast low-latency gemini-3.5-flash-lite first, then configured gemini_model
        let mut models = vec!["gemini-3.5-flash-lite".to_string()];
        let cfg_model = self.config.gemini_model.trim();
        if !cfg_model.is_empty() && !models.iter().any(|m| m == cfg_model) {
            models.push(cfg_model.to_string());
        }
        for model in models {
            let url = format!(
                "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent"
            );
            let headers = vec![("x-goog-api-key", key.clone())];
            if let Some(raw) = curl_post_json(&url, &headers, &payload, 25) {
                if let Ok(v) = json::parse(&raw) {
                    if v.get("error").is_some() {
                        continue;
                    }
                    if let Some(parts) = v
                        .get("candidates")
                        .and_then(Value::as_array)
                        .and_then(|c| c.first())
                        .and_then(|c| c.get("content"))
                        .and_then(|c| c.get("parts"))
                        .and_then(Value::as_array)
                    {
                        let mut text = String::new();
                        for p in parts {
                            if p.get("thought").and_then(Value::as_bool) == Some(true) {
                                continue;
                            }
                            if let Some(t) = p.get("text").and_then(Value::as_str) {
                                text.push_str(t);
                            }
                        }
                        let cleaned = text.trim().trim_matches('"').trim().to_string();
                        if !cleaned.is_empty() {
                            return Some(cleaned);
                        }
                    }
                }
            }
        }
        None
    }

    fn transcribe_via_openai(&self, wav_path: &Path) -> Option<String> {
        let key = self.config.effective_openai_key();
        if key.is_empty() || !command_exists("curl") {
            return None;
        }
        let base = self.config.openai_api_url.trim_end_matches('/');
        let url = format!("{base}/audio/transcriptions");
        let model = if self.config.openai_stt_model.trim().is_empty() {
            "gpt-transcribe"
        } else {
            self.config.openai_stt_model.trim()
        };
        let mut cmd = Command::new("curl");
        cmd.args([
            "-sS",
            "--max-time",
            "25",
            "-X",
            "POST",
            &url,
            "-H",
            &format!("Authorization: Bearer {key}"),
            "-F",
            &format!("file=@{}", wav_path.display()),
            "-F",
            &format!("model={model}"),
        ]);
        if self.config.speech_language != "auto" && !self.config.speech_language.is_empty() {
            cmd.args(["-F", &format!("language={}", self.config.speech_language)]);
        }
        let out = cmd.output().ok()?;
        if !out.status.success() {
            return None;
        }
        let raw = String::from_utf8_lossy(&out.stdout);
        let parsed = json::parse(&raw).ok()?;
        let txt = parsed.get("text").and_then(Value::as_str)?.trim();
        if txt.is_empty() {
            None
        } else {
            Some(txt.to_string())
        }
    }

    /// Transcribe a WAV recording across 90+ languages:
    /// 1. Fast RMS VAD gate (skips silent background audio)
    /// 2. Local offline `whisper-cli` (when installed & model exists)
    /// 3. Google Gemini native audio understanding (when Gemini API key is configured)
    /// 4. OpenAI latest `gpt-transcribe` (when OpenAI API key is configured)
    pub fn transcribe_file(&self, wav_path: &Path) -> String {
        let wav_bytes = match fs::read(wav_path) {
            Ok(b) if b.len() > 128 => b,
            _ => return String::new(),
        };
        if !wav_has_speech(&wav_bytes) {
            return String::new();
        }

        // 1. Local offline whisper.cpp CLI (`-l auto` or configured ISO language)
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
                    let txt = String::from_utf8_lossy(&out.stdout)
                        .lines()
                        .map(str::trim)
                        .filter(|l| !l.is_empty() && !l.starts_with('['))
                        .collect::<Vec<_>>()
                        .join(" ");
                    if !txt.is_empty() {
                        return txt;
                    }
                }
            }
        }

        // 2. Google Gemini native audio understanding (supports AQ. & AIza keys, 93+ languages)
        if let Some(txt) = self.transcribe_via_gemini(&wav_bytes) {
            return txt;
        }

        // 3. OpenAI latest gpt-transcribe
        if let Some(txt) = self.transcribe_via_openai(wav_path) {
            return txt;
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

    /// Record a complete spoken utterance with VAD silence-end detection and transcribe it.
    pub fn listen_utterance_vad<F>(&self, max_wait_sec: u64, max_record_sec: u64, is_stopped: F) -> String
    where
        F: Fn() -> bool,
    {
        let Some(wav) = self.record_utterance_vad(max_wait_sec, max_record_sec, is_stopped) else {
            return String::new();
        };
        let text = self.transcribe_file(&wav);
        let _ = fs::remove_file(&wav);
        text
    }

    /// Build Google Gemini 3.8 Flash-Lite / Flash TTS native `generateContent` payload (`responseModalities: ["AUDIO"]`).
    pub fn build_gemini_tts_payload(&self, spoken_text: &str) -> Value {
        let voice = if self.config.gemini_tts_voice.trim().is_empty() {
            "Kore"
        } else {
            self.config.gemini_tts_voice.trim()
        };
        json::obj(vec![
            (
                "contents",
                Value::Array(vec![json::obj(vec![
                    ("role", Value::String("user".into())),
                    (
                        "parts",
                        Value::Array(vec![json::obj(vec![(
                            "text",
                            Value::String(spoken_text.to_string()),
                        )])]),
                    ),
                ])]),
            ),
            (
                "generationConfig",
                json::obj(vec![
                    (
                        "responseModalities",
                        Value::Array(vec![Value::String("AUDIO".into())]),
                    ),
                    (
                        "speechConfig",
                        json::obj(vec![(
                            "voiceConfig",
                            json::obj(vec![(
                                "prebuiltVoiceConfig",
                                json::obj(vec![("voiceName", Value::String(voice.into()))]),
                            )]),
                        )]),
                    ),
                ]),
            ),
        ])
    }

    /// Parse WAV bytes from a Gemini 3.8 TTS `generateContent` JSON response.
    pub fn parse_gemini_tts_audio(&self, raw_json: &str) -> Option<Vec<u8>> {
        let v = json::parse(raw_json).ok()?;
        let parts = v
            .get("candidates")?
            .as_array()?
            .first()?
            .get("content")?
            .get("parts")?
            .as_array()?;
        for p in parts {
            if let Some(inline) = p.get("inlineData") {
                if let Some(b64) = inline.get("data").and_then(Value::as_str) {
                    let mime = inline
                        .get("mimeType")
                        .and_then(Value::as_str)
                        .unwrap_or("audio/wav");
                    if let Some(raw_bytes) = base64_decode(b64) {
                        if !raw_bytes.is_empty() {
                            return Some(ensure_wav_bytes(&raw_bytes, mime));
                        }
                    }
                }
            }
        }
        None
    }

    fn synthesize_gemini_tts(&self, spoken_text: &str) -> Option<Vec<u8>> {
        let key = self.config.effective_gemini_key();
        if key.is_empty() {
            return None;
        }
        let model = if self.config.gemini_tts_model.trim().is_empty() {
            "gemini-3.8-flash-lite-tts"
        } else {
            self.config.gemini_tts_model.trim()
        };
        let url = format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent"
        );
        let payload = self.build_gemini_tts_payload(spoken_text);
        let headers = vec![("x-goog-api-key", key)];
        let raw = curl_post_json(&url, &headers, &payload, 25)?;
        self.parse_gemini_tts_audio(&raw)
    }

    /// Synchronously play a WAV file through PipeWire (`pw-play`), PulseAudio (`paplay`), or ALSA (`aplay`).
    pub fn play_wav_blocking(wav_path: &Path) -> bool {
        let Some(p) = wav_path.to_str() else {
            return false;
        };
        if command_exists("pw-play") {
            if let Ok(st) = Command::new("pw-play")
                .arg(p)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
            {
                if st.success() {
                    return true;
                }
            }
        }
        if command_exists("paplay") {
            if let Ok(st) = Command::new("paplay")
                .arg(p)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
            {
                if st.success() {
                    return true;
                }
            }
        }
        if command_exists("aplay") {
            if let Ok(st) = Command::new("aplay")
                .args(["-q", p])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
            {
                if st.success() {
                    return true;
                }
            }
        }
        false
    }

    /// Speak text aloud synchronously (blocking until playback finishes so the mic never hears its own echo).
    /// Tries Google Gemini 3.8 Flash-Lite Neural TTS (132 languages) first when Gemini key is configured,
    /// then falls back immediately to local offline `espeak-ng` / `spd-say`.
    pub fn speak(&self, text: &str) {
        let msg = sanitize_for_speech(text);
        if !self.config.tts_enabled || msg.is_empty() {
            return;
        }

        // 1. Studio-grade multilingual neural TTS via Gemini 3.8 Flash-Lite TTS (132 languages, free tier)
        if let Some(wav_bytes) = self.synthesize_gemini_tts(&msg) {
            let tmp = unique_tmp_path("gaza-ai-tts", "wav");
            if fs::write(&tmp, wav_bytes).is_ok() {
                let played = Self::play_wav_blocking(&tmp);
                let _ = fs::remove_file(&tmp);
                if played {
                    return;
                }
            }
        }

        // 2. Instant 100% offline multilingual fallback (`espeak-ng` or `spd-say -w`) — blocking to avoid echo!
        let lang = detect_tts_lang(&msg, &self.config.speech_language);
        if command_exists("espeak-ng") {
            let ok = Command::new("espeak-ng")
                .args(["-v", &lang, "-s", "165", &msg])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if ok {
                return;
            }
        }
        if command_exists("spd-say") {
            let _ = Command::new("spd-say")
                .args(["-l", &lang, "-w", &msg])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }

    /// Strict modality-aware speech output:
    /// - `InteractionMode::Speech` -> speaks reply aloud (Speech-to-Speech).
    /// - `InteractionMode::Text` -> silent no-op (Text-to-Text).
    pub fn speak_for_mode(&self, text: &str, mode: InteractionMode) -> bool {
        if !self.should_speak(mode) {
            return false;
        }
        self.speak(text);
        true
    }
}

"""Customizable hotword detector & local voice I/O (STT + TTS) for GazaOS AI."""

from __future__ import annotations

import difflib
import re
import shutil
import subprocess
import tempfile
from dataclasses import dataclass
from pathlib import Path
from typing import Optional

from .config import GazaAIConfig

_PUNCT_RE = re.compile(r"[^\w\s]", re.UNICODE)


def normalize_speech(text: str) -> str:
    cleaned = _PUNCT_RE.sub(" ", text.lower())
    return " ".join(cleaned.split())


@dataclass
class HotwordMatch:
    matched: bool
    matched_phrase: str = ""
    remainder_command: str = ""
    score: float = 0.0


class HotwordDetector:
    """Matches the user's configured hotword (default: 'hey gaza') with fuzzy phonetic tolerance."""

    def __init__(self, config: GazaAIConfig) -> None:
        self.config = config

    def reload(self, config: GazaAIConfig) -> None:
        self.config = config

    def candidate_phrases(self) -> list[str]:
        phrases = [self.config.hotword, *self.config.hotword_aliases]
        normed = [normalize_speech(p) for p in phrases if p and p.strip()]
        return list(dict.fromkeys(normed))

    def detect(self, transcript: str) -> HotwordMatch:
        norm = normalize_speech(transcript)
        if not norm:
            return HotwordMatch(matched=False)

        words = norm.split()
        threshold = max(0.50, min(0.98, float(self.config.hotword_sensitivity)))

        best_score = 0.0
        best_phrase = ""
        best_end_idx = 0

        for phrase in self.candidate_phrases():
            p_words = phrase.split()
            plen = len(p_words)
            if plen == 0 or len(words) < plen:
                continue

            # Exact phrase search first
            for i in range(0, len(words) - plen + 1):
                window = " ".join(words[i : i + plen])
                if window == phrase:
                    remainder = " ".join(words[i + plen :]).strip()
                    return HotwordMatch(
                        matched=True,
                        matched_phrase=phrase,
                        remainder_command=remainder,
                        score=1.0,
                    )
                ratio = difflib.SequenceMatcher(None, window, phrase).ratio()
                if ratio > best_score:
                    best_score = ratio
                    best_phrase = phrase
                    best_end_idx = i + plen

        if best_score >= threshold:
            remainder = " ".join(words[best_end_idx:]).strip()
            return HotwordMatch(
                matched=True,
                matched_phrase=best_phrase,
                remainder_command=remainder,
                score=round(best_score, 3),
            )
        return HotwordMatch(matched=False, score=round(best_score, 3))


class SpeechEngine:
    """Offline-capable microphone capture, Speech-to-Text (faster-whisper / vosk), and TTS."""

    def __init__(self, config: GazaAIConfig) -> None:
        self.config = config
        self._whisper_model = None

    def _load_whisper(self):
        if self._whisper_model is not None:
            return self._whisper_model
        try:
            from faster_whisper import WhisperModel  # type: ignore
            self._whisper_model = WhisperModel(
                self.config.whisper_model,
                device="cpu",
                compute_type="int8",
            )
            return self._whisper_model
        except Exception:
            return None

    def record_wav(self, duration_sec: float) -> Optional[Path]:
        """Record mono 16kHz WAV from default PipeWire / ALSA input."""
        tmp = Path(tempfile.mkstemp(prefix="gaza-ai-", suffix=".wav")[1])
        sec = max(1, int(round(duration_sec)))
        try:
            if shutil.which("pw-record"):
                subprocess.run(
                    ["timeout", str(sec), "pw-record", "--rate=16000", "--channels=1", "--format=s16", str(tmp)],
                    stdout=subprocess.DEVNULL,
                    stderr=subprocess.DEVNULL,
                    check=False,
                )
            elif shutil.which("arecord"):
                subprocess.run(
                    ["arecord", "-q", "-d", str(sec), "-f", "S16_LE", "-r", "16000", "-c", "1", str(tmp)],
                    stdout=subprocess.DEVNULL,
                    stderr=subprocess.DEVNULL,
                    check=False,
                )
            else:
                tmp.unlink(missing_ok=True)
                return None

            if tmp.exists() and tmp.stat().st_size > 1024:
                return tmp
            tmp.unlink(missing_ok=True)
            return None
        except OSError:
            tmp.unlink(missing_ok=True)
            return None

    def transcribe_file(self, wav_path: Path) -> str:
        model = self._load_whisper()
        if model is None:
            return ""
        try:
            segments, _info = model.transcribe(str(wav_path), vad_filter=True, beam_size=1)
            return " ".join(seg.text.strip() for seg in segments).strip()
        except Exception:
            return ""

    def listen_once(self, duration_sec: Optional[float] = None) -> str:
        wav = self.record_wav(duration_sec or self.config.listen_chunk_seconds)
        if not wav:
            return ""
        try:
            return self.transcribe_file(wav)
        finally:
            wav.unlink(missing_ok=True)

    def speak(self, text: str) -> None:
        if not self.config.tts_enabled or not text.strip():
            return
        msg = text.strip()
        try:
            if shutil.which("spd-say"):
                subprocess.Popen(
                    ["spd-say", "-w", msg],
                    stdout=subprocess.DEVNULL,
                    stderr=subprocess.DEVNULL,
                )
            elif shutil.which("espeak-ng"):
                subprocess.Popen(
                    ["espeak-ng", "-s", "165", msg],
                    stdout=subprocess.DEVNULL,
                    stderr=subprocess.DEVNULL,
                )
        except OSError:
            pass

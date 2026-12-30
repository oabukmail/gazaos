"""Persistent user configuration for GazaOS Voice AI (hotword, LLM backend, privacy, popups)."""

from __future__ import annotations

import json
import os
from dataclasses import asdict, dataclass, field
from pathlib import Path
from typing import Any

DEFAULT_CONFIG_DIR = Path(os.environ.get("XDG_CONFIG_HOME", Path.home() / ".config")) / "gaza-ai"
DEFAULT_DATA_DIR = Path(os.environ.get("XDG_DATA_HOME", Path.home() / ".local" / "share")) / "gaza-ai"


@dataclass
class GazaAIConfig:
    # Hotword settings — default "hey gaza", user can change to any phrase anytime
    hotword: str = "hey gaza"
    hotword_aliases: list[str] = field(default_factory=lambda: ["hey gaza", "hi gaza", "okay gaza"])
    hotword_sensitivity: float = 0.78  # 0.50 (loose) .. 0.95 (strict)

    # Voice I/O
    voice_enabled: bool = True
    tts_enabled: bool = True
    stt_engine: str = "faster-whisper"  # faster-whisper | vosk | auto
    whisper_model: str = "tiny.en"
    listen_chunk_seconds: float = 3.0
    command_timeout_seconds: float = 6.0

    # Pluggable AI reasoning backend
    # "ollama" (local offline), "openai_compat" (OpenAI/Gemini/Groq/etc.), or "builtin" (offline rule engine)
    ai_provider: str = "auto"
    ollama_url: str = "http://127.0.0.1:11434"
    ollama_model: str = "llama3.2:3b"
    api_base_url: str = "https://generativelanguage.googleapis.com/v1beta/openai"
    api_model: str = "gemini-2.5-flash"
    api_key_env: str = "GAZA_AI_API_KEY"
    api_key: str = ""

    # Safety & execution policy
    allow_shell_commands: bool = True
    confirm_destructive_actions: bool = True

    # Behavior learning & proactive suggestion popups
    learning_enabled: bool = True
    suggestions_enabled: bool = True
    suggestion_check_interval_sec: int = 120
    suggestion_cooldown_minutes: int = 60
    min_habit_occurrences: int = 3
    quiet_hours_start: int = 23  # 23:00
    quiet_hours_end: int = 7     # 07:00

    @classmethod
    def config_path(cls, config_dir: Path | None = None) -> Path:
        base = config_dir or DEFAULT_CONFIG_DIR
        return base / "config.json"

    @classmethod
    def load(cls, config_dir: Path | None = None) -> "GazaAIConfig":
        path = cls.config_path(config_dir)
        if not path.exists():
            cfg = cls()
            cfg.save(config_dir)
            return cfg
        try:
            raw: dict[str, Any] = json.loads(path.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError):
            return cls()
        valid_fields = cls.__dataclass_fields__.keys()
        filtered = {k: v for k, v in raw.items() if k in valid_fields}
        return cls(**filtered)

    def save(self, config_dir: Path | None = None) -> Path:
        path = self.config_path(config_dir)
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps(asdict(self), indent=2) + "\n", encoding="utf-8")
        try:
            os.chmod(path, 0o600)
        except OSError:
            pass
        return path

    def set_hotword(self, new_hotword: str, config_dir: Path | None = None) -> str:
        cleaned = " ".join(new_hotword.strip().lower().split())
        if not cleaned or len(cleaned) < 2:
            raise ValueError("Hotword must be at least 2 characters long.")
        self.hotword = cleaned
        # Keep the primary hotword at the front of aliases and regenerate helpful variations
        aliases = [cleaned]
        if cleaned.startswith("hey "):
            stem = cleaned[4:].strip()
            if stem:
                aliases.extend([f"hi {stem}", f"okay {stem}"])
        self.hotword_aliases = list(dict.fromkeys(aliases))
        self.save(config_dir)
        return self.hotword

    def effective_api_key(self) -> str:
        return self.api_key.strip() or os.environ.get(self.api_key_env, "").strip()

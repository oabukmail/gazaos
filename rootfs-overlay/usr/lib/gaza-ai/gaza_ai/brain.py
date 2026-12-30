"""Pluggable AI Intent Brain (Ollama local LLM, OpenAI/Gemini-compatible API, & offline NLU fallback)."""

from __future__ import annotations

import json
import re
import urllib.error
import urllib.request
from dataclasses import dataclass, field
from typing import Any, Optional

from .config import GazaAIConfig

SYSTEM_PROMPT = """You are Gaza AI, the built-in voice operating system assistant for GazaOS 26.04 LTS (Ubuntu 26.04 + GNOME 50).
You convert the user's spoken request into a single JSON object specifying an OS action.
Available actions:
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
- {"action": "find_file", "params": {"query": "<filename>", "open_first": true|false}}
- {"action": "system_status", "params": {}}
- {"action": "power_action", "params": {"mode": "suspend|reboot|shutdown"}}
- {"action": "change_hotword", "params": {"hotword": "<new wake phrase>"}}
- {"action": "remember_fact", "params": {"key": "<short_key>", "fact": "<fact to store>"}}
- {"action": "recall_facts", "params": {"query": "<topic>"}}
- {"action": "run_command", "params": {"command": "<safe bash command>"}}
- {"action": "reply", "params": {"text": "<concise spoken reply>"}}

Return ONLY valid JSON with keys "action" and "params". No markdown fences."""


@dataclass
class ParsedIntent:
    action: str
    params: dict[str, Any] = field(default_factory=dict)
    source: str = "builtin"


class GazaAIBrain:
    """Translates natural language into structured OS actions using local LLM, cloud API, or offline NLU."""

    def __init__(self, config: GazaAIConfig, memory: Any = None) -> None:
        self.config = config
        self.memory = memory

    def _memory_context(self) -> str:
        if self.memory is None:
            return ""
        try:
            facts = self.memory.list_facts(limit=10)
            habits = self.memory.get_top_habits(limit=5)
            lines = []
            if facts:
                lines.append("User Knowledge:")
                for f in facts:
                    lines.append(f"- {f['key']}: {f['value']}")
            if habits:
                lines.append("Learned User Habits:")
                for h in habits:
                    lines.append(f"- {h['summary']}")
            return "\n".join(lines)
        except Exception:
            return ""

    def parse(self, utterance: str) -> ParsedIntent:
        text = utterance.strip()
        if not text:
            return ParsedIntent(action="reply", params={"text": "I'm listening — how can I help?"})

        # Fast-path deterministic checks for core hotword/memory/instant controls
        provider = self.config.ai_provider.lower()
        if provider == "builtin":
            return self._parse_builtin(text)

        # Try configured LLM first when explicitly selected or in auto mode for complex requests
        if provider in {"ollama", "auto"}:
            llm_intent = self._query_ollama(text)
            if llm_intent is not None:
                return llm_intent

        if provider in {"openai_compat", "auto"} and self.config.effective_api_key():
            api_intent = self._query_openai_compat(text)
            if api_intent is not None:
                return api_intent

        return self._parse_builtin(text)

    def _extract_json_intent(self, raw_content: str, source: str) -> Optional[ParsedIntent]:
        cleaned = raw_content.strip()
        if cleaned.startswith("```"):
            cleaned = re.sub(r"^```(?:json)?\s*|\s*```$", "", cleaned, flags=re.DOTALL).strip()
        try:
            data = json.loads(cleaned)
            if isinstance(data, dict) and isinstance(data.get("action"), str):
                params = data.get("params") if isinstance(data.get("params"), dict) else {}
                return ParsedIntent(action=data["action"], params=params, source=source)
        except json.JSONDecodeError:
            match = re.search(r"\{.*\}", cleaned, flags=re.DOTALL)
            if match:
                try:
                    data = json.loads(match.group(0))
                    if isinstance(data, dict) and isinstance(data.get("action"), str):
                        params = data.get("params") if isinstance(data.get("params"), dict) else {}
                        return ParsedIntent(action=data["action"], params=params, source=source)
                except json.JSONDecodeError:
                    pass
        return None

    def _query_ollama(self, utterance: str) -> Optional[ParsedIntent]:
        url = self.config.ollama_url.rstrip("/") + "/api/chat"
        ctx = self._memory_context()
        sys_prompt = SYSTEM_PROMPT + (f"\n\n{ctx}" if ctx else "")
        payload = json.dumps(
            {
                "model": self.config.ollama_model,
                "stream": False,
                "format": "json",
                "messages": [
                    {"role": "system", "content": sys_prompt},
                    {"role": "user", "content": utterance},
                ],
            }
        ).encode("utf-8")
        req = urllib.request.Request(url, data=payload, headers={"Content-Type": "application/json"}, method="POST")
        try:
            with urllib.request.urlopen(req, timeout=8) as resp:
                body = json.loads(resp.read().decode("utf-8"))
                content = body.get("message", {}).get("content", "")
                return self._extract_json_intent(content, source="ollama")
        except (OSError, urllib.error.URLError, json.JSONDecodeError):
            return None

    def _query_openai_compat(self, utterance: str) -> Optional[ParsedIntent]:
        api_key = self.config.effective_api_key()
        if not api_key:
            return None
        url = self.config.api_base_url.rstrip("/") + "/chat/completions"
        ctx = self._memory_context()
        sys_prompt = SYSTEM_PROMPT + (f"\n\n{ctx}" if ctx else "")
        payload = json.dumps(
            {
                "model": self.config.api_model,
                "temperature": 0.1,
                "messages": [
                    {"role": "system", "content": sys_prompt},
                    {"role": "user", "content": utterance},
                ],
            }
        ).encode("utf-8")
        req = urllib.request.Request(
            url,
            data=payload,
            headers={
                "Content-Type": "application/json",
                "Authorization": f"Bearer {api_key}",
            },
            method="POST",
        )
        try:
            with urllib.request.urlopen(req, timeout=12) as resp:
                body = json.loads(resp.read().decode("utf-8"))
                content = body["choices"][0]["message"]["content"]
                return self._extract_json_intent(content, source="openai_compat")
        except (OSError, urllib.error.URLError, KeyError, IndexError, json.JSONDecodeError):
            return None

    def _parse_builtin(self, text: str) -> ParsedIntent:
        low = text.lower().strip()

        # Hotword customization by voice
        m = re.search(r"(?:change|set)\s+(?:the\s+)?(?:hot\s*word|wake\s*word)\s+to\s+(.+)", low)
        if m:
            return ParsedIntent("change_hotword", {"hotword": m.group(1).strip(" .!?\"'")})

        # Knowledge recall & storage (check recall questions BEFORE 'remember <fact>')
        m = re.search(r"(?:what\s+do\s+you\s+(?:know|remember)|recall)\s*(?:about\s+)?(.*)", low)
        if m:
            return ParsedIntent("recall_facts", {"query": m.group(1).strip(" ?.")})
        m = re.search(r"^(?:please\s+)?remember\s+(?:that\s+)?(.+)", low)
        if m:
            fact = text[m.start(1) :].strip()
            return ParsedIntent("remember_fact", {"fact": fact})

        # Theme light/dark
        if re.search(r"\b(dark|night)\s*(mode|theme)\b", low):
            return ParsedIntent("set_theme", {"mode": "dark"})
        if re.search(r"\b(light|day)\s*(mode|theme)\b", low):
            return ParsedIntent("set_theme", {"mode": "light"})

        # Volume
        if re.search(r"\bunmute\b", low):
            return ParsedIntent("set_volume", {"mode": "unmute"})
        if re.search(r"\bmute\b", low):
            return ParsedIntent("set_volume", {"mode": "mute"})
        m = re.search(r"volume\s+(?:to\s+)?(\d{1,3})", low)
        if m:
            return ParsedIntent("set_volume", {"level": int(m.group(1))})
        if re.search(r"(volume\s+up|turn\s+up\s+(?:the\s+)?volume|louder|increase\s+volume)", low):
            return ParsedIntent("set_volume", {"mode": "up"})
        if re.search(r"(volume\s+down|turn\s+down\s+(?:the\s+)?volume|quieter|lower\s+volume|decrease\s+volume)", low):
            return ParsedIntent("set_volume", {"mode": "down"})

        # Brightness
        m = re.search(r"brightness\s+(?:to\s+)?(\d{1,3})", low)
        if m:
            return ParsedIntent("set_brightness", {"level": int(m.group(1))})
        if re.search(r"(brightness\s+up|brighter|increase\s+brightness)", low):
            return ParsedIntent("set_brightness", {"mode": "up"})
        if re.search(r"(brightness\s+down|dimmer|dim\s+screen|lower\s+brightness|decrease\s+brightness)", low):
            return ParsedIntent("set_brightness", {"mode": "down"})

        # Media
        if re.search(r"\b(pause|stop)\s+(music|media|video|playback)\b", low) or low in {"pause", "play pause"}:
            return ParsedIntent("media_control", {"command": "play-pause"})
        if re.search(r"\b(play|resume)\s+(music|media|video)\b", low):
            return ParsedIntent("media_control", {"command": "play"})
        if re.search(r"\b(next\s+track|next\s+song|skip)\b", low):
            return ParsedIntent("media_control", {"command": "next"})
        if re.search(r"\b(previous\s+track|previous\s+song)\b", low):
            return ParsedIntent("media_control", {"command": "previous"})

        # Network & Bluetooth
        m = re.search(r"(?:turn|switch)\s+(on|off)\s+(?:the\s+)?wi-?fi|wi-?fi\s+(on|off)", low)
        if m:
            return ParsedIntent("set_wifi", {"state": m.group(1) or m.group(2)})
        m = re.search(r"(?:turn|switch)\s+(on|off)\s+(?:the\s+)?bluetooth|bluetooth\s+(on|off)", low)
        if m:
            return ParsedIntent("set_bluetooth", {"state": m.group(1) or m.group(2)})

        # Screenshot & Lock
        if re.search(r"\bscreenshot\b", low):
            return ParsedIntent("take_screenshot", {})
        if re.search(r"\block\s+(?:the\s+)?screen\b", low):
            return ParsedIntent("lock_screen", {})

        # Power
        if re.search(r"\b(shut\s*down|power\s*off)\b", low):
            return ParsedIntent("power_action", {"mode": "shutdown"})
        if re.search(r"\b(reboot|restart)\b", low):
            return ParsedIntent("power_action", {"mode": "reboot"})
        if re.search(r"\b(sleep|suspend)\b", low):
            return ParsedIntent("power_action", {"mode": "suspend"})

        # System status
        if re.search(r"\b(system\s+status|battery|cpu|disk\s+space|how\s+is\s+the\s+system)\b", low):
            return ParsedIntent("system_status", {})

        # Web search & URL
        m = re.search(r"(?:search\s+(?:the\s+)?web\s+for|google|search\s+for)\s+(.+)", low)
        if m:
            return ParsedIntent("web_search", {"query": text[m.start(1) :].strip()})
        m = re.search(r"open\s+(https?://\S+|\S+\.(?:com|org|net|io|dev)\S*)", low)
        if m:
            return ParsedIntent("open_url", {"url": m.group(1)})

        # File finder
        m = re.search(r"(?:find|locate|search\s+files\s+for)\s+(?:file\s+)?(.+)", low)
        if m:
            return ParsedIntent("find_file", {"query": m.group(1).strip(" .?"), "open_first": False})

        # Shell command
        m = re.search(r"(?:run\s+command|execute\s+command|run\s+shell)\s+(.+)", low)
        if m:
            return ParsedIntent("run_command", {"command": text[m.start(1) :].strip()})

        # Close app
        m = re.search(r"^(?:close|quit|exit|kill)\s+(.+)", low)
        if m:
            return ParsedIntent("close_app", {"app": m.group(1).strip(" .!?")})

        # Open / launch app
        m = re.search(r"^(?:open|launch|start|run)\s+(.+)", low)
        if m:
            return ParsedIntent("open_app", {"app": m.group(1).strip(" .!?")})

        return ParsedIntent(
            "reply",
            {
                "text": (
                    f"I heard '{text}'. Connect a local Ollama model or API key in Gaza AI Settings "
                    "for full conversational reasoning, or give a direct command like 'open firefox' or 'dark mode'."
                )
            },
        )

"""Gaza AI Background Daemon — continuous hotword listener, behavior observer, and proactive suggester."""

from __future__ import annotations

import os
import signal
import subprocess
import threading
import time
from datetime import datetime
from pathlib import Path
from typing import Optional

from .brain import GazaAIBrain
from .config import GazaAIConfig
from .memory import MemoryStore
from .os_controller import APP_ALIASES, ActionResult, OSController
from .proactive import ProactiveEngine
from .voice import HotwordDetector, SpeechEngine

# Process names mapped back to friendly app names for privacy-friendly local observation
TRACKED_PROCESSES: dict[str, str] = {
    "firefox": "firefox",
    "code": "vs code",
    "ptyxis": "terminal",
    "nautilus": "files",
    "vlc": "vlc",
    "gimp": "gimp",
    "soffice.bin": "libreoffice",
    "gnome-text-edit": "text editor",
    "gnome-software": "software",
}


class GazaAIDaemon:
    def __init__(self, config_dir: Optional[Path] = None, db_path: Optional[Path] = None) -> None:
        self.config_dir = config_dir
        self.config = GazaAIConfig.load(config_dir)
        self.memory = MemoryStore(db_path=db_path)
        self.detector = HotwordDetector(self.config)
        self.speech = SpeechEngine(self.config)
        self.brain = GazaAIBrain(self.config, memory=self.memory)
        self.controller = OSController(self.config, memory=self.memory, config_dir=config_dir)
        self.proactive = ProactiveEngine(self.config, memory=self.memory)
        self._stop_event = threading.Event()
        self._pending_action: Optional[dict] = None
        self._last_cfg_mtime: float = 0.0
        self._seen_apps: set[str] = set()

    def reload_config_if_changed(self) -> None:
        cfg_path = GazaAIConfig.config_path(self.config_dir)
        if not cfg_path.exists():
            return
        mtime = cfg_path.stat().st_mtime
        if mtime != self._last_cfg_mtime:
            self._last_cfg_mtime = mtime
            self.config = GazaAIConfig.load(self.config_dir)
            self.detector.reload(self.config)
            self.speech.config = self.config
            self.brain.config = self.config
            self.controller.config = self.config
            self.proactive.config = self.config

    def handle_utterance(self, command_text: str, confirmed: bool = False) -> ActionResult:
        self.reload_config_if_changed()
        low = command_text.strip().lower()

        # Handle pending confirmation for destructive actions
        if self._pending_action is not None:
            if low in {"yes", "confirm", "do it", "proceed", "ok", "okay"}:
                pending = self._pending_action
                self._pending_action = None
                return self.controller.execute(pending["action"], pending["params"], confirmed=True)
            if low in {"no", "cancel", "stop", "abort"}:
                self._pending_action = None
                return ActionResult(ok=True, message="Cancelled.", action="cancel")

        intent = self.brain.parse(command_text)
        result = self.controller.execute(intent.action, intent.params, confirmed=confirmed)
        if result.needs_confirmation and result.pending_action:
            self._pending_action = result.pending_action
        return result

    def process_transcript(self, transcript: str) -> Optional[ActionResult]:
        """Check transcript for the active hotword (default 'hey gaza') and dispatch any command."""
        self.reload_config_if_changed()
        match = self.detector.detect(transcript)
        if not match.matched:
            return None

        command = match.remainder_command
        if not command:
            self.speech.speak("Yes?")
            command = self.speech.listen_once(self.config.command_timeout_seconds)
            if not command:
                return ActionResult(ok=False, message="I didn't catch a command.", action="timeout")

        result = self.handle_utterance(command)
        self.speech.speak(result.message)
        return result

    def _detect_running_apps(self) -> list[str]:
        found: set[str] = set()
        uid = os.getuid()
        try:
            for entry in Path("/proc").iterdir():
                if not entry.name.isdigit():
                    continue
                try:
                    if entry.stat().st_uid != uid:
                        continue
                    comm = (entry / "comm").read_text(encoding="utf-8", errors="ignore").strip().lower()
                    if comm in TRACKED_PROCESSES:
                        found.add(TRACKED_PROCESSES[comm])
                except OSError:
                    continue
        except OSError:
            pass
        return sorted(found)

    def _read_battery_pct(self) -> Optional[int]:
        for bat in Path("/sys/class/power_supply").glob("BAT*"):
            cap = bat / "capacity"
            if cap.exists():
                try:
                    return int(cap.read_text(encoding="utf-8").strip())
                except ValueError:
                    pass
        return None

    def _read_current_theme(self) -> Optional[str]:
        try:
            proc = subprocess.run(
                ["gsettings", "get", "org.gnome.desktop.interface", "color-scheme"],
                capture_output=True,
                text=True,
                timeout=3,
                check=False,
            )
            if "dark" in proc.stdout.lower():
                return "dark"
            return "light"
        except OSError:
            return None

    def _observer_loop(self) -> None:
        last_synth = 0.0
        while not self._stop_event.is_set():
            self.reload_config_if_changed()
            running = set(self._detect_running_apps())
            newly_opened = sorted(running - self._seen_apps)
            self._seen_apps = running

            recent_app: Optional[str] = None
            if self.config.learning_enabled:
                for app in newly_opened:
                    self.memory.record_event("action:open_app", app, {"source": "observer"})
                    recent_app = app

            now_ts = time.time()
            if self.config.learning_enabled and (now_ts - last_synth) > 600:
                self.memory.synthesize_knowledge(min_occurrences=self.config.min_habit_occurrences)
                last_synth = now_ts

            if self.config.suggestions_enabled:
                suggestions = self.proactive.generate_suggestions(
                    now=datetime.now(),
                    active_apps=list(running),
                    recent_app=recent_app,
                    battery_pct=self._read_battery_pct(),
                    current_theme=self._read_current_theme(),
                )
                if suggestions:
                    self.proactive.present_popup(suggestions[0])

            interval = max(15, int(self.config.suggestion_check_interval_sec))
            self._stop_event.wait(interval)

    def run_forever(self) -> None:
        def _handle_stop(_sig, _frame):
            self._stop_event.set()

        def _handle_reload(_sig, _frame):
            self._last_cfg_mtime = 0.0
            self.reload_config_if_changed()

        signal.signal(signal.SIGINT, _handle_stop)
        signal.signal(signal.SIGTERM, _handle_stop)
        if hasattr(signal, "SIGHUP"):
            signal.signal(signal.SIGHUP, _handle_reload)

        observer = threading.Thread(target=self._observer_loop, name="gaza-ai-observer", daemon=True)
        observer.start()

        while not self._stop_event.is_set():
            self.reload_config_if_changed()
            if not self.config.voice_enabled:
                self._stop_event.wait(2.0)
                continue
            transcript = self.speech.listen_once(self.config.listen_chunk_seconds)
            if transcript:
                self.process_transcript(transcript)
            else:
                self._stop_event.wait(0.3)

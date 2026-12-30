"""Proactive Suggestion Engine — turns learned behavior & context into helpful, non-intrusive popups."""

from __future__ import annotations

import json
import shutil
import subprocess
from dataclasses import asdict, dataclass
from datetime import datetime
from typing import Any, Optional

from .config import GazaAIConfig
from .memory import MemoryStore


@dataclass
class Suggestion:
    rule_id: str
    title: str
    body: str
    action: str
    params: dict[str, Any]
    accept_label: str = "Yes, Do It"
    confidence: float = 0.7


class ProactiveEngine:
    """Evaluates learned user habits and system state to propose timely, respectful popup suggestions."""

    def __init__(self, config: GazaAIConfig, memory: MemoryStore) -> None:
        self.config = config
        self.memory = memory

    def _in_quiet_hours(self, dt: datetime) -> bool:
        start = int(self.config.quiet_hours_start) % 24
        end = int(self.config.quiet_hours_end) % 24
        if start == end:
            return False
        if start < end:
            return start <= dt.hour < end
        return dt.hour >= start or dt.hour < end

    def _is_eligible(self, rule_id: str, now_ts: float) -> bool:
        fb = self.memory.get_feedback(rule_id)
        if fb["muted"]:
            return False
        # Exponential backoff when previously dismissed so suggestions stay polite
        dismissed = int(fb["dismissed_count"])
        cooldown_sec = self.config.suggestion_cooldown_minutes * 60 * (2 ** min(dismissed, 3))
        if fb["last_shown_ts"] and (now_ts - float(fb["last_shown_ts"])) < cooldown_sec:
            return False
        return True

    def generate_suggestions(
        self,
        now: Optional[datetime] = None,
        active_apps: Optional[list[str]] = None,
        recent_app: Optional[str] = None,
        battery_pct: Optional[int] = None,
        current_theme: Optional[str] = None,
    ) -> list[Suggestion]:
        if not self.config.suggestions_enabled:
            return []

        dt = now or datetime.now()
        if self._in_quiet_hours(dt):
            return []

        now_ts = dt.timestamp()
        running = {a.lower() for a in (active_apps or [])}
        suggestions: list[Suggestion] = []

        # 1. Co-occurrence suggestions ("You often open Terminal after VS Code")
        if recent_app:
            ra = recent_app.lower()
            for habit in self.memory.learn_cooccurrence_habits(min_occurrences=self.config.min_habit_occurrences):
                if habit["trigger_app"] == ra and habit["follow_app"] not in running:
                    if self._is_eligible(habit["rule_id"], now_ts):
                        follow = habit["follow_app"]
                        suggestions.append(
                            Suggestion(
                                rule_id=habit["rule_id"],
                                title=f"Open {follow.title()}?",
                                body=f"You usually open {follow} shortly after {ra}. Launch it now?",
                                action="open_app",
                                params={"app": follow},
                                accept_label=f"Open {follow.title()}",
                                confidence=habit["confidence"],
                            )
                        )

        # 2. Time-of-day learned habits
        for habit in self.memory.learn_time_habits(min_occurrences=self.config.min_habit_occurrences):
            if habit["weekday_only"] and dt.weekday() >= 5:
                continue
            if abs(dt.hour - int(habit["hour"])) > 1:
                continue
            if not self._is_eligible(habit["rule_id"], now_ts):
                continue

            etype = habit["event_type"]
            target = habit["target"]
            if etype == "action:open_app" and target not in running:
                suggestions.append(
                    Suggestion(
                        rule_id=habit["rule_id"],
                        title=f"Ready for {target.title()}?",
                        body=f"You usually open {target} around {habit['hour']:02d}:00. Launch it?",
                        action="open_app",
                        params={"app": target},
                        accept_label=f"Open {target.title()}",
                        confidence=habit["confidence"],
                    )
                )
            elif etype == "action:set_theme" and current_theme != target:
                mode_label = "Night (Dark)" if target == "dark" else "Day (Light)"
                suggestions.append(
                    Suggestion(
                        rule_id=habit["rule_id"],
                        title=f"Switch to {mode_label} Mode?",
                        body=f"You typically switch to {mode_label} mode around {habit['hour']:02d}:00.",
                        action="set_theme",
                        params={"mode": target},
                        accept_label=f"Use {mode_label}",
                        confidence=habit["confidence"],
                    )
                )

        # 3. Low-battery context suggestion
        if battery_pct is not None and battery_pct <= 20:
            rule_id = "ctx:low_battery_dim"
            if self._is_eligible(rule_id, now_ts):
                suggestions.append(
                    Suggestion(
                        rule_id=rule_id,
                        title=f"Battery at {battery_pct}%",
                        body="Lower screen brightness to save battery?",
                        action="set_brightness",
                        params={"level": 35},
                        accept_label="Dim Screen",
                        confidence=0.9,
                    )
                )

        suggestions.sort(key=lambda s: s.confidence, reverse=True)
        return suggestions

    def present_popup(self, suggestion: Suggestion) -> None:
        """Show a non-intrusive floating popup window (or libnotify fallback)."""
        self.memory.mark_suggestion_shown(suggestion.rule_id)
        payload = json.dumps(asdict(suggestion))
        popup_bin = shutil.which("gaza-ai-popup") or "/usr/local/bin/gaza-ai-popup"
        try:
            if shutil.which("gaza-ai-popup") or (popup_bin and subprocess.run(["test", "-x", popup_bin], check=False).returncode == 0):
                subprocess.Popen(
                    [popup_bin, "--payload", payload],
                    stdout=subprocess.DEVNULL,
                    stderr=subprocess.DEVNULL,
                    start_new_session=True,
                )
                return
            if shutil.which("notify-send"):
                subprocess.Popen(
                    ["notify-send", "-a", "Gaza AI", "-i", "gazaos-logo", suggestion.title, suggestion.body],
                    stdout=subprocess.DEVNULL,
                    stderr=subprocess.DEVNULL,
                )
        except OSError:
            pass

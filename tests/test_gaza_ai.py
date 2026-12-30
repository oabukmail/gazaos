"""Comprehensive unit & integration tests for GazaOS Voice AI (hotword, OS control, learning, popups)."""

from __future__ import annotations

import sys
import tempfile
import unittest
from datetime import datetime, timedelta
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "rootfs-overlay" / "usr" / "lib" / "gaza-ai"))

from gaza_ai.brain import GazaAIBrain
from gaza_ai.config import GazaAIConfig
from gaza_ai.daemon import GazaAIDaemon
from gaza_ai.memory import MemoryStore
from gaza_ai.os_controller import OSController, is_dangerous_command
from gaza_ai.proactive import ProactiveEngine
from gaza_ai.voice import HotwordDetector


class TestGazaAIVoiceAndHotword(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.cfg_dir = Path(self.tmp.name) / "cfg"
        self.cfg = GazaAIConfig.load(self.cfg_dir)

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def test_default_hotword_hey_gaza(self) -> None:
        self.assertEqual(self.cfg.hotword, "hey gaza")
        det = HotwordDetector(self.cfg)
        m = det.detect("Hey Gaza, open Firefox please")
        self.assertTrue(m.matched)
        self.assertEqual(m.remainder_command, "open firefox please")

    def test_fuzzy_hotword_and_non_match(self) -> None:
        det = HotwordDetector(self.cfg)
        self.assertFalse(det.detect("the weather is lovely today").matched)
        m_fuzzy = det.detect("hey gassa turn on dark mode")
        self.assertTrue(m_fuzzy.matched)
        self.assertIn("dark mode", m_fuzzy.remainder_command)

    def test_user_can_change_hotword_and_persist(self) -> None:
        updated = self.cfg.set_hotword("Hey Olive", config_dir=self.cfg_dir)
        self.assertEqual(updated, "hey olive")

        reloaded = GazaAIConfig.load(self.cfg_dir)
        self.assertEqual(reloaded.hotword, "hey olive")
        det = HotwordDetector(reloaded)
        self.assertFalse(det.detect("hey gaza open terminal").matched)
        m = det.detect("Hey Olive, set volume to 50")
        self.assertTrue(m.matched)
        self.assertEqual(m.remainder_command, "set volume to 50")


class TestGazaAIBrainAndOSController(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.cfg_dir = Path(self.tmp.name) / "cfg"
        self.db_path = Path(self.tmp.name) / "memory.db"
        self.cfg = GazaAIConfig.load(self.cfg_dir)
        self.cfg.ai_provider = "builtin"
        self.mem = MemoryStore(db_path=self.db_path)
        self.brain = GazaAIBrain(self.cfg, memory=self.mem)
        self.ctrl = OSController(self.cfg, memory=self.mem, config_dir=self.cfg_dir, dry_run=True)

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def test_core_os_control_intents(self) -> None:
        cases = [
            ("open firefox", "open_app"),
            ("set volume to 75", "set_volume"),
            ("mute", "set_volume"),
            ("switch to dark mode", "set_theme"),
            ("turn off wifi", "set_wifi"),
            ("turn on bluetooth", "set_bluetooth"),
            ("lower brightness", "set_brightness"),
            ("take a screenshot", "take_screenshot"),
            ("lock the screen", "lock_screen"),
            ("next track", "media_control"),
            ("system status", "system_status"),
            ("search web for ubuntu 26.04", "web_search"),
        ]
        for text, expected_action in cases:
            intent = self.brain.parse(text)
            self.assertEqual(intent.action, expected_action, msg=f"Failed for: {text}")
            res = self.ctrl.execute(intent.action, intent.params)
            self.assertTrue(res.ok, msg=f"Execution failed for {text}: {res.message}")

    def test_change_hotword_by_voice_command(self) -> None:
        intent = self.brain.parse("change hotword to hey horizon")
        self.assertEqual(intent.action, "change_hotword")
        res = self.ctrl.execute(intent.action, intent.params)
        self.assertTrue(res.ok)
        self.assertEqual(GazaAIConfig.load(self.cfg_dir).hotword, "hey horizon")

    def test_remember_and_recall_personal_knowledge(self) -> None:
        i1 = self.brain.parse("remember that my coding workspace is in ~/dev/gazaos")
        r1 = self.ctrl.execute(i1.action, i1.params)
        self.assertTrue(r1.ok)

        i2 = self.brain.parse("what do you remember about coding workspace")
        r2 = self.ctrl.execute(i2.action, i2.params)
        self.assertTrue(r2.ok)
        self.assertIn("gazaos", r2.message.lower())

    def test_destructive_action_requires_confirmation(self) -> None:
        self.assertTrue(is_dangerous_command("rm -rf /tmp/test"))
        self.assertFalse(is_dangerous_command("ls -la"))

        daemon = GazaAIDaemon(config_dir=self.cfg_dir, db_path=self.db_path)
        daemon.config.ai_provider = "builtin"
        daemon.controller.dry_run = True

        res1 = daemon.handle_utterance("shutdown the computer")
        self.assertFalse(res1.ok)
        self.assertTrue(res1.needs_confirmation)

        res2 = daemon.handle_utterance("confirm")
        self.assertTrue(res2.ok)
        self.assertEqual(res2.action, "power_action")


class TestBehaviorLearningAndProactivePopups(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.cfg_dir = Path(self.tmp.name) / "cfg"
        self.db_path = Path(self.tmp.name) / "memory.db"
        self.cfg = GazaAIConfig.load(self.cfg_dir)
        self.mem = MemoryStore(db_path=self.db_path)
        self.proactive = ProactiveEngine(self.cfg, self.mem)

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def test_learns_time_habits_cooccurrence_and_suggests_popups(self) -> None:
        # Simulate 4 weekdays where the user opens VS Code around 09:05 and then Terminal 3 minutes later
        base_monday = datetime(2026, 12, 21, 9, 5)
        for day_offset in range(4):
            t_code = base_monday + timedelta(days=day_offset)
            t_term = t_code + timedelta(minutes=3)
            self.mem.record_event("action:open_app", "vs code", at=t_code)
            self.mem.record_event("action:open_app", "terminal", at=t_term)

        time_habits = self.mem.learn_time_habits(min_occurrences=3)
        self.assertTrue(any(h["target"] == "vs code" and h["hour"] == 9 for h in time_habits))

        pair_habits = self.mem.learn_cooccurrence_habits(min_occurrences=3)
        self.assertTrue(any(h["trigger_app"] == "vs code" and h["follow_app"] == "terminal" for h in pair_habits))

        # Knowledge synthesis populates inspectable learned facts
        added = self.mem.synthesize_knowledge(min_occurrences=3)
        self.assertGreaterEqual(added, 2)
        facts = self.mem.list_facts()
        self.assertTrue(any(f["source"] == "learned" for f in facts))

        # Proactive popup on Friday at 09:10 when VS Code isn't open yet
        friday_morning = datetime(2026, 12, 25, 9, 10)
        suggestions = self.proactive.generate_suggestions(now=friday_morning, active_apps=[])
        self.assertTrue(any(s.action == "open_app" and s.params.get("app") == "vs code" for s in suggestions))

        # Proactive co-occurrence popup right after opening VS Code
        pair_suggestions = self.proactive.generate_suggestions(
            now=friday_morning, active_apps=["vs code"], recent_app="vs code"
        )
        self.assertTrue(any(s.params.get("app") == "terminal" for s in pair_suggestions))

        # Respects quiet hours (02:00 AM -> zero popups)
        late_night = datetime(2026, 12, 25, 2, 0)
        self.assertEqual(self.proactive.generate_suggestions(now=late_night, battery_pct=15), [])

        # Respects 'Don't Ask Again' mute feedback
        low_bat = self.proactive.generate_suggestions(now=friday_morning, battery_pct=15)
        bat_sugg = next(s for s in low_bat if s.rule_id == "ctx:low_battery_dim")
        self.mem.record_suggestion_feedback(bat_sugg.rule_id, "muted", now_ts=friday_morning.timestamp())
        after_mute = self.proactive.generate_suggestions(now=friday_morning, battery_pct=15)
        self.assertFalse(any(s.rule_id == "ctx:low_battery_dim" for s in after_mute))


if __name__ == "__main__":
    unittest.main()

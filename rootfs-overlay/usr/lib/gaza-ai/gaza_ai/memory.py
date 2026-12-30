"""Local SQLite behavior memory, habit learner, and personal knowledge store for GazaOS AI."""

from __future__ import annotations

import json
import sqlite3
import time
from collections import Counter, defaultdict
from datetime import datetime
from pathlib import Path
from typing import Any, Optional

from .config import DEFAULT_DATA_DIR


class MemoryStore:
    """Privacy-first local SQLite store that learns user routines over time and stores knowledge."""

    def __init__(self, db_path: Optional[Path] = None) -> None:
        self.db_path = db_path or (DEFAULT_DATA_DIR / "memory.db")
        self.db_path.parent.mkdir(parents=True, exist_ok=True)
        self._init_db()

    def _connect(self) -> sqlite3.Connection:
        conn = sqlite3.connect(str(self.db_path))
        conn.row_factory = sqlite3.Row
        return conn

    def _init_db(self) -> None:
        with self._connect() as conn:
            conn.executescript(
                """
                CREATE TABLE IF NOT EXISTS activity_events (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    ts REAL NOT NULL,
                    hour INTEGER NOT NULL,
                    weekday INTEGER NOT NULL,
                    event_type TEXT NOT NULL,
                    target TEXT NOT NULL,
                    metadata_json TEXT NOT NULL DEFAULT '{}'
                );
                CREATE INDEX IF NOT EXISTS idx_events_ts ON activity_events(ts);
                CREATE INDEX IF NOT EXISTS idx_events_type_target ON activity_events(event_type, target);

                CREATE TABLE IF NOT EXISTS knowledge_facts (
                    key TEXT PRIMARY KEY,
                    value TEXT NOT NULL,
                    source TEXT NOT NULL DEFAULT 'user',
                    confidence REAL NOT NULL DEFAULT 1.0,
                    updated_at REAL NOT NULL
                );

                CREATE TABLE IF NOT EXISTS suggestion_feedback (
                    rule_id TEXT PRIMARY KEY,
                    accepted_count INTEGER NOT NULL DEFAULT 0,
                    dismissed_count INTEGER NOT NULL DEFAULT 0,
                    muted INTEGER NOT NULL DEFAULT 0,
                    last_shown_ts REAL NOT NULL DEFAULT 0
                );
                """
            )

    def record_event(
        self,
        event_type: str,
        target: str,
        metadata: Optional[dict[str, Any]] = None,
        at: Optional[datetime] = None,
    ) -> None:
        dt = at or datetime.now()
        with self._connect() as conn:
            conn.execute(
                """
                INSERT INTO activity_events (ts, hour, weekday, event_type, target, metadata_json)
                VALUES (?, ?, ?, ?, ?, ?)
                """,
                (
                    dt.timestamp(),
                    dt.hour,
                    dt.weekday(),
                    event_type.strip(),
                    target.strip().lower(),
                    json.dumps(metadata or {}),
                ),
            )

    def set_fact(self, key: str, value: str, source: str = "user", confidence: float = 1.0) -> None:
        with self._connect() as conn:
            conn.execute(
                """
                INSERT INTO knowledge_facts (key, value, source, confidence, updated_at)
                VALUES (?, ?, ?, ?, ?)
                ON CONFLICT(key) DO UPDATE SET
                    value = excluded.value,
                    source = excluded.source,
                    confidence = excluded.confidence,
                    updated_at = excluded.updated_at
                """,
                (key.strip(), value.strip(), source, float(confidence), time.time()),
            )

    def delete_fact(self, key: str) -> None:
        with self._connect() as conn:
            conn.execute("DELETE FROM knowledge_facts WHERE key = ?", (key,))

    def list_facts(self, limit: int = 50) -> list[dict[str, Any]]:
        with self._connect() as conn:
            rows = conn.execute(
                "SELECT key, value, source, confidence, updated_at FROM knowledge_facts ORDER BY updated_at DESC LIMIT ?",
                (limit,),
            ).fetchall()
        return [dict(r) for r in rows]

    def search_facts(self, query: str) -> list[dict[str, Any]]:
        q = query.strip().lower()
        facts = self.list_facts(limit=200)
        if not q:
            return facts
        return [f for f in facts if q in f["key"].lower() or q in f["value"].lower()]

    def learn_time_habits(self, min_occurrences: int = 3) -> list[dict[str, Any]]:
        """Discover recurring time-of-day routines from recorded activity."""
        with self._connect() as conn:
            rows = conn.execute(
                "SELECT event_type, target, hour, weekday, ts FROM activity_events ORDER BY ts ASC"
            ).fetchall()

        buckets: dict[tuple[str, str, int], list[sqlite3.Row]] = defaultdict(list)
        for r in rows:
            # Group into 2-hour windows for natural human schedule tolerance
            hour_bucket = (int(r["hour"]) // 2) * 2
            buckets[(r["event_type"], r["target"], hour_bucket)].append(r)

        habits: list[dict[str, Any]] = []
        for (event_type, target, hour_bucket), items in buckets.items():
            count = len(items)
            if count < min_occurrences:
                continue
            avg_hour = round(sum(int(i["hour"]) for i in items) / count)
            weekdays = Counter(int(i["weekday"]) for i in items)
            weekday_only = all(d < 5 for d in weekdays.keys())
            confidence = min(0.98, 0.45 + 0.12 * count)
            rule_id = f"time:{event_type}:{target}:{hour_bucket}"
            label = f"{avg_hour:02d}:00"
            if event_type == "action:open_app":
                summary = f"Usually opens {target} around {label}" + (" on weekdays" if weekday_only else "")
            elif event_type == "action:set_theme":
                summary = f"Usually switches to {target} mode around {label}"
            else:
                summary = f"Usually runs {event_type} ({target}) around {label}"
            habits.append(
                {
                    "rule_id": rule_id,
                    "kind": "time",
                    "event_type": event_type,
                    "target": target,
                    "hour": avg_hour,
                    "hour_bucket": hour_bucket,
                    "weekday_only": weekday_only,
                    "occurrences": count,
                    "confidence": round(confidence, 2),
                    "summary": summary,
                }
            )
        habits.sort(key=lambda h: (h["occurrences"], h["confidence"]), reverse=True)
        return habits

    def learn_cooccurrence_habits(self, window_minutes: int = 15, min_occurrences: int = 3) -> list[dict[str, Any]]:
        """Detect routines where action/app A is repeatedly followed by action/app B within window_minutes."""
        with self._connect() as conn:
            rows = conn.execute(
                "SELECT ts, event_type, target FROM activity_events WHERE event_type = 'action:open_app' ORDER BY ts ASC"
            ).fetchall()

        pair_counts: Counter[tuple[str, str]] = Counter()
        window_sec = window_minutes * 60
        for i, first in enumerate(rows):
            seen_next: set[str] = set()
            for j in range(i + 1, len(rows)):
                dt = float(rows[j]["ts"]) - float(first["ts"])
                if dt > window_sec:
                    break
                nxt = str(rows[j]["target"])
                cur = str(first["target"])
                if nxt != cur and nxt not in seen_next:
                    pair_counts[(cur, nxt)] += 1
                    seen_next.add(nxt)

        habits: list[dict[str, Any]] = []
        for (a, b), count in pair_counts.most_common():
            if count < min_occurrences:
                continue
            habits.append(
                {
                    "rule_id": f"pair:{a}->{b}",
                    "kind": "cooccurrence",
                    "trigger_app": a,
                    "follow_app": b,
                    "occurrences": count,
                    "confidence": round(min(0.95, 0.40 + 0.12 * count), 2),
                    "summary": f"Often opens {b} shortly after opening {a}",
                }
            )
        return habits

    def get_top_habits(self, min_occurrences: int = 3, limit: int = 10) -> list[dict[str, Any]]:
        combined = self.learn_time_habits(min_occurrences=min_occurrences) + self.learn_cooccurrence_habits(
            min_occurrences=min_occurrences
        )
        combined.sort(key=lambda h: (h["occurrences"], h["confidence"]), reverse=True)
        return combined[:limit]

    def synthesize_knowledge(self, min_occurrences: int = 3) -> int:
        """Promote high-confidence learned habits into inspectable personal knowledge entries."""
        habits = self.get_top_habits(min_occurrences=min_occurrences, limit=20)
        count = 0
        for h in habits:
            self.set_fact(
                key=f"habit:{h['rule_id']}",
                value=h["summary"],
                source="learned",
                confidence=h["confidence"],
            )
            count += 1
        return count

    def get_feedback(self, rule_id: str) -> dict[str, Any]:
        with self._connect() as conn:
            row = conn.execute(
                "SELECT rule_id, accepted_count, dismissed_count, muted, last_shown_ts FROM suggestion_feedback WHERE rule_id = ?",
                (rule_id,),
            ).fetchone()
        if not row:
            return {"rule_id": rule_id, "accepted_count": 0, "dismissed_count": 0, "muted": 0, "last_shown_ts": 0.0}
        return dict(row)

    def mark_suggestion_shown(self, rule_id: str, now_ts: Optional[float] = None) -> None:
        ts = now_ts if now_ts is not None else time.time()
        with self._connect() as conn:
            conn.execute(
                """
                INSERT INTO suggestion_feedback (rule_id, last_shown_ts) VALUES (?, ?)
                ON CONFLICT(rule_id) DO UPDATE SET last_shown_ts = excluded.last_shown_ts
                """,
                (rule_id, ts),
            )

    def record_suggestion_feedback(self, rule_id: str, outcome: str, now_ts: Optional[float] = None) -> None:
        ts = now_ts if now_ts is not None else time.time()
        fb = self.get_feedback(rule_id)
        accepted = int(fb["accepted_count"]) + (1 if outcome == "accepted" else 0)
        dismissed = int(fb["dismissed_count"]) + (1 if outcome == "dismissed" else 0)
        muted = 1 if (outcome == "muted" or dismissed >= 4) else int(fb["muted"])
        with self._connect() as conn:
            conn.execute(
                """
                INSERT INTO suggestion_feedback (rule_id, accepted_count, dismissed_count, muted, last_shown_ts)
                VALUES (?, ?, ?, ?, ?)
                ON CONFLICT(rule_id) DO UPDATE SET
                    accepted_count = excluded.accepted_count,
                    dismissed_count = excluded.dismissed_count,
                    muted = excluded.muted,
                    last_shown_ts = excluded.last_shown_ts
                """,
                (rule_id, accepted, dismissed, muted, ts),
            )

    def clear_all(self) -> None:
        with self._connect() as conn:
            conn.executescript(
                "DELETE FROM activity_events; DELETE FROM knowledge_facts; DELETE FROM suggestion_feedback;"
            )

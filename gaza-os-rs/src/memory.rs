//! Local SQLite behavior memory, time/co-occurrence habit learner, and personal knowledge store.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::config::default_data_dir;
use crate::json::{self, Value};

#[derive(Debug, Clone)]
pub struct KnowledgeFact {
    pub key: String,
    pub value: String,
    pub source: String,
    pub confidence: f64,
    pub updated_at: f64,
}

#[derive(Debug, Clone)]
pub struct TimeHabit {
    pub rule_id: String,
    pub event_type: String,
    pub target: String,
    pub hour: u32,
    pub hour_bucket: u32,
    pub weekday_only: bool,
    pub occurrences: usize,
    pub confidence: f64,
    pub summary: String,
}

#[derive(Debug, Clone)]
pub struct CooccurrenceHabit {
    pub rule_id: String,
    pub trigger_app: String,
    pub follow_app: String,
    pub occurrences: usize,
    pub confidence: f64,
    pub summary: String,
}

#[derive(Debug, Clone)]
pub struct SuggestionFeedback {
    pub rule_id: String,
    pub accepted_count: i64,
    pub dismissed_count: i64,
    pub muted: bool,
    pub last_shown_ts: f64,
}

#[derive(Debug, Clone)]
pub struct MemoryStore {
    pub db_path: PathBuf,
}

fn sql_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

pub fn now_unix_sec() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

/// Convert UNIX timestamp (seconds) to local (hour 0..23, weekday 0=Mon..6=Sun) using `date` or UTC math.
pub fn local_hour_and_weekday(ts_sec: i64) -> (u32, u32) {
    // Pure-Rust fast UTC/local fallback via `date -d @ts +%H,%u` when available, else UTC calculation
    if let Ok(out) = Command::new("date")
        .args(["-d", &format!("@{ts_sec}"), "+%H,%u"])
        .output()
    {
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout);
            let parts: Vec<&str> = s.trim().split(',').collect();
            if parts.len() == 2 {
                if let (Ok(h), Ok(u)) = (parts[0].parse::<u32>(), parts[1].parse::<u32>()) {
                    return (h % 24, u.saturating_sub(1) % 7);
                }
            }
        }
    }
    let secs_in_day = ts_sec.rem_euclid(86400);
    let hour = (secs_in_day / 3600) as u32;
    let days_since_epoch = ts_sec.div_euclid(86400);
    // 1970-01-01 was Thursday (3 in Mon=0..Sun=6)
    let weekday = (days_since_epoch + 3).rem_euclid(7) as u32;
    (hour, weekday)
}

impl MemoryStore {
    pub fn new(db_path: Option<PathBuf>) -> Self {
        let path = db_path.unwrap_or_else(|| default_data_dir().join("memory.db"));
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let store = Self { db_path: path };
        store.init_db();
        store
    }

    fn exec_sql(&self, sql: &str) -> Result<String, String> {
        let out = Command::new("sqlite3")
            .args([self.db_path.to_str().unwrap_or_default(), sql])
            .output()
            .map_err(|e| format!("sqlite3 invocation failed: {e}"))?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    }

    fn query_json(&self, sql: &str) -> Vec<Value> {
        let Ok(out) = Command::new("sqlite3")
            .args(["-json", self.db_path.to_str().unwrap_or_default(), sql])
            .output()
        else {
            return Vec::new();
        };
        if !out.status.success() {
            return Vec::new();
        }
        let raw = String::from_utf8_lossy(&out.stdout);
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Vec::new();
        }
        match json::parse(trimmed) {
            Ok(Value::Array(rows)) => rows,
            _ => Vec::new(),
        }
    }

    fn init_db(&self) {
        let schema = r#"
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

            CREATE TABLE IF NOT EXISTS conversation_turns (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                ts REAL NOT NULL,
                user_text TEXT NOT NULL,
                assistant_text TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS session_context (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL,
                updated_at REAL NOT NULL
            );
        "#;
        let _ = self.exec_sql(schema);
    }

    pub fn record_event_at(
        &self,
        event_type: &str,
        target: &str,
        metadata_json: &str,
        ts: f64,
        hour: u32,
        weekday: u32,
    ) {
        let sql = format!(
            "INSERT INTO activity_events (ts, hour, weekday, event_type, target, metadata_json) VALUES ({ts}, {hour}, {weekday}, {}, {}, {});",
            sql_quote(event_type.trim()),
            sql_quote(&target.trim().to_lowercase()),
            sql_quote(metadata_json),
        );
        let _ = self.exec_sql(&sql);
    }

    pub fn record_event(&self, event_type: &str, target: &str, metadata_json: &str) {
        let ts = now_unix_sec();
        let (hour, weekday) = local_hour_and_weekday(ts as i64);
        self.record_event_at(event_type, target, metadata_json, ts, hour, weekday);
    }

    pub fn set_fact(&self, key: &str, value: &str, source: &str, confidence: f64) {
        let ts = now_unix_sec();
        let sql = format!(
            "INSERT INTO knowledge_facts (key, value, source, confidence, updated_at) VALUES ({}, {}, {}, {confidence}, {ts}) \
             ON CONFLICT(key) DO UPDATE SET value=excluded.value, source=excluded.source, confidence=excluded.confidence, updated_at=excluded.updated_at;",
            sql_quote(key.trim()),
            sql_quote(value.trim()),
            sql_quote(source.trim()),
        );
        let _ = self.exec_sql(&sql);
    }

    pub fn delete_fact(&self, key: &str) {
        let sql = format!("DELETE FROM knowledge_facts WHERE key = {};", sql_quote(key));
        let _ = self.exec_sql(&sql);
    }

    pub fn list_facts(&self, limit: usize) -> Vec<KnowledgeFact> {
        let sql = format!(
            "SELECT key, value, source, confidence, updated_at FROM knowledge_facts ORDER BY updated_at DESC LIMIT {limit};"
        );
        self.query_json(&sql)
            .into_iter()
            .filter_map(|row| {
                Some(KnowledgeFact {
                    key: row.get("key")?.as_str()?.to_string(),
                    value: row.get("value")?.as_str()?.to_string(),
                    source: row.get("source")?.as_str()?.to_string(),
                    confidence: row.get("confidence")?.as_f64().unwrap_or(1.0),
                    updated_at: row.get("updated_at")?.as_f64().unwrap_or(0.0),
                })
            })
            .collect()
    }

    pub fn search_facts(&self, query: &str) -> Vec<KnowledgeFact> {
        let q = query.trim().to_lowercase();
        let all = self.list_facts(200);
        if q.is_empty() {
            return all;
        }
        all.into_iter()
            .filter(|f| f.key.to_lowercase().contains(&q) || f.value.to_lowercase().contains(&q))
            .collect()
    }

    pub fn learn_time_habits(&self, min_occurrences: usize) -> Vec<TimeHabit> {
        let rows = self.query_json(
            "SELECT event_type, target, hour, weekday, ts FROM activity_events ORDER BY ts ASC;",
        );
        let mut buckets: BTreeMap<(String, String, u32), Vec<(u32, u32)>> = BTreeMap::new();
        for row in rows {
            let Some(etype) = row.get("event_type").and_then(Value::as_str) else {
                continue;
            };
            let Some(target) = row.get("target").and_then(Value::as_str) else {
                continue;
            };
            let hour = row.get("hour").and_then(Value::as_i64).unwrap_or(0).clamp(0, 23) as u32;
            let weekday = row.get("weekday").and_then(Value::as_i64).unwrap_or(0).clamp(0, 6) as u32;
            let hour_bucket = (hour / 2) * 2;
            buckets
                .entry((etype.to_string(), target.to_string(), hour_bucket))
                .or_default()
                .push((hour, weekday));
        }

        let mut habits = Vec::new();
        for ((etype, target, hour_bucket), items) in buckets {
            let count = items.len();
            if count < min_occurrences {
                continue;
            }
            let sum_h: u32 = items.iter().map(|(h, _)| *h).sum();
            let avg_hour = ((sum_h as f64) / (count as f64)).round() as u32 % 24;
            let weekday_only = items.iter().all(|(_, wd)| *wd < 5);
            let confidence = ((0.45 + 0.12 * (count as f64)).min(0.98) * 100.0).round() / 100.0;
            let rule_id = format!("time:{etype}:{target}:{hour_bucket}");
            let label = format!("{avg_hour:02}:00");
            let summary = if etype == "action:open_app" {
                format!(
                    "Usually opens {target} around {label}{}",
                    if weekday_only { " on weekdays" } else { "" }
                )
            } else if etype == "action:set_theme" {
                format!("Usually switches to {target} mode around {label}")
            } else {
                format!("Usually runs {etype} ({target}) around {label}")
            };
            habits.push(TimeHabit {
                rule_id,
                event_type: etype,
                target,
                hour: avg_hour,
                hour_bucket,
                weekday_only,
                occurrences: count,
                confidence,
                summary,
            });
        }
        habits.sort_by(|a, b| {
            b.occurrences
                .cmp(&a.occurrences)
                .then_with(|| b.confidence.partial_cmp(&a.confidence).unwrap_or(std::cmp::Ordering::Equal))
        });
        habits
    }

    pub fn learn_cooccurrence_habits(
        &self,
        window_minutes: u64,
        min_occurrences: usize,
    ) -> Vec<CooccurrenceHabit> {
        let rows = self.query_json(
            "SELECT ts, target FROM activity_events WHERE event_type = 'action:open_app' ORDER BY ts ASC;",
        );
        let events: Vec<(f64, String)> = rows
            .into_iter()
            .filter_map(|r| {
                Some((
                    r.get("ts")?.as_f64()?,
                    r.get("target")?.as_str()?.to_string(),
                ))
            })
            .collect();

        let window_sec = (window_minutes * 60) as f64;
        let mut pair_counts: HashMap<(String, String), usize> = HashMap::new();
        for i in 0..events.len() {
            let (ts_i, ref cur) = events[i];
            let mut seen_next: HashSet<&str> = HashSet::new();
            for j in (i + 1)..events.len() {
                let (ts_j, ref nxt) = events[j];
                if (ts_j - ts_i) > window_sec {
                    break;
                }
                if nxt != cur && seen_next.insert(nxt.as_str()) {
                    *pair_counts.entry((cur.clone(), nxt.clone())).or_insert(0) += 1;
                }
            }
        }

        let mut habits: Vec<CooccurrenceHabit> = pair_counts
            .into_iter()
            .filter(|(_, c)| *c >= min_occurrences)
            .map(|((a, b), count)| {
                let conf = ((0.40 + 0.12 * (count as f64)).min(0.95) * 100.0).round() / 100.0;
                CooccurrenceHabit {
                    rule_id: format!("pair:{a}->{b}"),
                    summary: format!("Often opens {b} shortly after opening {a}"),
                    trigger_app: a,
                    follow_app: b,
                    occurrences: count,
                    confidence: conf,
                }
            })
            .collect();

        habits.sort_by(|a, b| b.occurrences.cmp(&a.occurrences));
        habits
    }

    pub fn synthesize_knowledge(&self, min_occurrences: usize) -> usize {
        let mut count = 0usize;
        for h in self.learn_time_habits(min_occurrences).into_iter().take(12) {
            self.set_fact(&format!("habit:{}", h.rule_id), &h.summary, "learned", h.confidence);
            count += 1;
        }
        for h in self.learn_cooccurrence_habits(15, min_occurrences).into_iter().take(8) {
            self.set_fact(&format!("habit:{}", h.rule_id), &h.summary, "learned", h.confidence);
            count += 1;
        }
        count
    }

    pub fn get_feedback(&self, rule_id: &str) -> SuggestionFeedback {
        let sql = format!(
            "SELECT rule_id, accepted_count, dismissed_count, muted, last_shown_ts FROM suggestion_feedback WHERE rule_id = {};",
            sql_quote(rule_id)
        );
        if let Some(row) = self.query_json(&sql).into_iter().next() {
            return SuggestionFeedback {
                rule_id: rule_id.to_string(),
                accepted_count: row.get("accepted_count").and_then(Value::as_i64).unwrap_or(0),
                dismissed_count: row.get("dismissed_count").and_then(Value::as_i64).unwrap_or(0),
                muted: row.get("muted").and_then(Value::as_i64).unwrap_or(0) != 0,
                last_shown_ts: row.get("last_shown_ts").and_then(Value::as_f64).unwrap_or(0.0),
            };
        }
        SuggestionFeedback {
            rule_id: rule_id.to_string(),
            accepted_count: 0,
            dismissed_count: 0,
            muted: false,
            last_shown_ts: 0.0,
        }
    }

    pub fn mark_suggestion_shown(&self, rule_id: &str, now_ts: Option<f64>) {
        let ts = now_ts.unwrap_or_else(now_unix_sec);
        let sql = format!(
            "INSERT INTO suggestion_feedback (rule_id, last_shown_ts) VALUES ({}, {ts}) \
             ON CONFLICT(rule_id) DO UPDATE SET last_shown_ts=excluded.last_shown_ts;",
            sql_quote(rule_id)
        );
        let _ = self.exec_sql(&sql);
    }

    pub fn record_suggestion_feedback(&self, rule_id: &str, outcome: &str, now_ts: Option<f64>) {
        let ts = now_ts.unwrap_or_else(now_unix_sec);
        let fb = self.get_feedback(rule_id);
        let accepted = fb.accepted_count + if outcome == "accepted" { 1 } else { 0 };
        let dismissed = fb.dismissed_count + if outcome == "dismissed" { 1 } else { 0 };
        let muted = if outcome == "muted" || dismissed >= 4 || fb.muted { 1 } else { 0 };
        let sql = format!(
            "INSERT INTO suggestion_feedback (rule_id, accepted_count, dismissed_count, muted, last_shown_ts) \
             VALUES ({}, {accepted}, {dismissed}, {muted}, {ts}) \
             ON CONFLICT(rule_id) DO UPDATE SET \
             accepted_count=excluded.accepted_count, dismissed_count=excluded.dismissed_count, \
             muted=excluded.muted, last_shown_ts=excluded.last_shown_ts;",
            sql_quote(rule_id)
        );
        let _ = self.exec_sql(&sql);
    }

    pub fn record_conversation_turn(&self, user_text: &str, assistant_text: &str) {
        let ts = now_unix_sec();
        let sql = format!(
            "INSERT INTO conversation_turns (ts, user_text, assistant_text) VALUES ({ts}, {}, {});\
             DELETE FROM conversation_turns WHERE id NOT IN (SELECT id FROM conversation_turns ORDER BY id DESC LIMIT 40);",
            sql_quote(user_text.trim()),
            sql_quote(assistant_text.trim()),
        );
        let _ = self.exec_sql(&sql);
    }

    pub fn recent_conversation_turns(&self, limit: usize) -> Vec<(String, String)> {
        let sql = format!(
            "SELECT user_text, assistant_text FROM (SELECT id, user_text, assistant_text FROM conversation_turns ORDER BY id DESC LIMIT {limit}) ORDER BY id ASC;"
        );
        self.query_json(&sql)
            .into_iter()
            .filter_map(|row| {
                let u = row.get("user_text")?.as_str()?.to_string();
                let a = row.get("assistant_text")?.as_str()?.to_string();
                Some((u, a))
            })
            .collect()
    }

    pub fn set_context(&self, key: &str, value: &str) {
        let ts = now_unix_sec();
        let sql = format!(
            "INSERT INTO session_context (key, value, updated_at) VALUES ({}, {}, {ts}) \
             ON CONFLICT(key) DO UPDATE SET value=excluded.value, updated_at=excluded.updated_at;",
            sql_quote(key.trim()),
            sql_quote(value.trim()),
        );
        let _ = self.exec_sql(&sql);
    }

    pub fn get_context(&self, key: &str) -> Option<String> {
        let sql = format!(
            "SELECT value FROM session_context WHERE key = {} LIMIT 1;",
            sql_quote(key.trim())
        );
        self.query_json(&sql)
            .into_iter()
            .next()
            .and_then(|r| r.get("value").and_then(Value::as_str).map(String::from))
    }

    pub fn clear_conversation(&self) {
        let _ = self.exec_sql("DELETE FROM conversation_turns; DELETE FROM session_context;");
    }

    pub fn clear_all(&self) {
        let _ = self.exec_sql(
            "DELETE FROM activity_events; DELETE FROM knowledge_facts; DELETE FROM suggestion_feedback; DELETE FROM conversation_turns; DELETE FROM session_context;",
        );
    }

    pub fn db_exists(&self) -> bool {
        Path::new(&self.db_path).exists()
    }
}

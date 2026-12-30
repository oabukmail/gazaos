//! Proactive Suggestion Engine — converts learned behavior & system context into polite popup cards.

use std::collections::{BTreeMap, HashSet};
use std::process::{Command, Stdio};

use crate::config::GazaAIConfig;
use crate::json::{self, Value};
use crate::memory::{local_hour_and_weekday, now_unix_sec, MemoryStore};
use crate::os_controller::title_case;
use crate::voice::command_exists;

#[derive(Debug, Clone)]
pub struct Suggestion {
    pub rule_id: String,
    pub title: String,
    pub body: String,
    pub action: String,
    pub params: BTreeMap<String, Value>,
    pub accept_label: String,
    pub confidence: f64,
}

impl Suggestion {
    pub fn to_json(&self) -> Value {
        json::obj(vec![
            ("rule_id", Value::String(self.rule_id.clone())),
            ("title", Value::String(self.title.clone())),
            ("body", Value::String(self.body.clone())),
            ("action", Value::String(self.action.clone())),
            ("params", Value::Object(self.params.clone())),
            ("accept_label", Value::String(self.accept_label.clone())),
            ("confidence", Value::Number(self.confidence)),
        ])
    }
}

pub struct ProactiveEngine {
    pub config: GazaAIConfig,
    pub memory: MemoryStore,
}

impl ProactiveEngine {
    pub fn new(config: GazaAIConfig, memory: MemoryStore) -> Self {
        Self { config, memory }
    }

    fn in_quiet_hours(&self, hour: u32) -> bool {
        let start = self.config.quiet_hours_start % 24;
        let end = self.config.quiet_hours_end % 24;
        if start == end {
            return false;
        }
        if start < end {
            hour >= start && hour < end
        } else {
            hour >= start || hour < end
        }
    }

    fn is_eligible(&self, rule_id: &str, now_ts: f64) -> bool {
        let fb = self.memory.get_feedback(rule_id);
        if fb.muted {
            return false;
        }
        let mult = 1u64 << (fb.dismissed_count.clamp(0, 3) as u32);
        let cooldown_sec = (self.config.suggestion_cooldown_minutes * 60 * mult) as f64;
        if fb.last_shown_ts > 0.0 && (now_ts - fb.last_shown_ts) < cooldown_sec {
            return false;
        }
        true
    }

    pub fn generate_suggestions(
        &self,
        now_ts: Option<f64>,
        hour_override: Option<u32>,
        weekday_override: Option<u32>,
        active_apps: &[String],
        recent_app: Option<&str>,
        battery_pct: Option<u32>,
        current_theme: Option<&str>,
    ) -> Vec<Suggestion> {
        if !self.config.suggestions_enabled {
            return Vec::new();
        }
        let ts = now_ts.unwrap_or_else(now_unix_sec);
        let (calc_hour, calc_wd) = local_hour_and_weekday(ts as i64);
        let hour = hour_override.unwrap_or(calc_hour);
        let weekday = weekday_override.unwrap_or(calc_wd);

        if self.in_quiet_hours(hour) {
            return Vec::new();
        }

        let running: HashSet<String> = active_apps.iter().map(|s| s.to_lowercase()).collect();
        let mut suggestions = Vec::new();

        // 1. Learned co-occurrence workflow suggestions
        if let Some(ra) = recent_app {
            let ra_low = ra.to_lowercase();
            for h in self
                .memory
                .learn_cooccurrence_habits(15, self.config.min_habit_occurrences)
            {
                if h.trigger_app == ra_low
                    && !running.contains(&h.follow_app)
                    && self.is_eligible(&h.rule_id, ts)
                {
                    let mut p = BTreeMap::new();
                    p.insert("app".into(), Value::String(h.follow_app.clone()));
                    let pretty = title_case(&h.follow_app);
                    suggestions.push(Suggestion {
                        rule_id: h.rule_id,
                        title: format!("Open {pretty}?"),
                        body: format!(
                            "You usually open {} shortly after {}. Launch it now?",
                            h.follow_app, ra_low
                        ),
                        action: "open_app".into(),
                        params: p,
                        accept_label: format!("Open {pretty}"),
                        confidence: h.confidence,
                    });
                }
            }
        }

        // 2. Learned time-of-day habits
        for h in self.memory.learn_time_habits(self.config.min_habit_occurrences) {
            if h.weekday_only && weekday >= 5 {
                continue;
            }
            if hour.abs_diff(h.hour) > 1 {
                continue;
            }
            if !self.is_eligible(&h.rule_id, ts) {
                continue;
            }
            if h.event_type == "action:open_app" && !running.contains(&h.target) {
                let mut p = BTreeMap::new();
                p.insert("app".into(), Value::String(h.target.clone()));
                let pretty = title_case(&h.target);
                suggestions.push(Suggestion {
                    rule_id: h.rule_id,
                    title: format!("Ready for {pretty}?"),
                    body: format!("You usually open {} around {:02}:00. Launch it?", h.target, h.hour),
                    action: "open_app".into(),
                    params: p,
                    accept_label: format!("Open {pretty}"),
                    confidence: h.confidence,
                });
            } else if h.event_type == "action:set_theme" && current_theme != Some(h.target.as_str()) {
                let mut p = BTreeMap::new();
                p.insert("mode".into(), Value::String(h.target.clone()));
                let label = if h.target == "dark" { "Night (Dark)" } else { "Day (Light)" };
                suggestions.push(Suggestion {
                    rule_id: h.rule_id,
                    title: format!("Switch to {label} Mode?"),
                    body: format!("You typically switch to {label} mode around {:02}:00.", h.hour),
                    action: "set_theme".into(),
                    params: p,
                    accept_label: format!("Use {label}"),
                    confidence: h.confidence,
                });
            }
        }

        // 3. Low-battery context suggestion
        if let Some(pct) = battery_pct {
            if pct <= 20 {
                let rule_id = "ctx:low_battery_dim";
                if self.is_eligible(rule_id, ts) {
                    let mut p = BTreeMap::new();
                    p.insert("level".into(), Value::Number(35.0));
                    suggestions.push(Suggestion {
                        rule_id: rule_id.into(),
                        title: format!("Battery at {pct}%"),
                        body: "Lower screen brightness to save battery?".into(),
                        action: "set_brightness".into(),
                        params: p,
                        accept_label: "Dim Screen".into(),
                        confidence: 0.90,
                    });
                }
            }
        }

        suggestions.sort_by(|a, b| {
            b.confidence
                .partial_cmp(&a.confidence)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        suggestions
    }

    pub fn present_popup(&self, suggestion: &Suggestion) {
        self.memory.mark_suggestion_shown(&suggestion.rule_id, None);
        let payload = suggestion.to_json().to_json_string();
        if command_exists("gaza-ai-popup") {
            let _ = Command::new("gaza-ai-popup")
                .args(["--payload", &payload])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
        } else if command_exists("notify-send") {
            let _ = Command::new("notify-send")
                .args(["-a", "Gaza AI", "-i", "gazaos-logo", &suggestion.title, &suggestion.body])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
        }
    }
}

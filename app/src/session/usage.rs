//! Read-only quota information. A missing field never stands in for zero
//! usage, and a reset timestamp is not authorization to submit a request.
use super::*;
use crate::i18n::{UiLanguage, current, message, tr};
use chrono::{DateTime, Local, NaiveDate};
use std::collections::BTreeMap;
#[derive(Clone, Debug, PartialEq)]
pub struct WindowLimit {
    pub minutes: i64,
    pub left: u8,
    pub reset: Option<i64>,
}
impl WindowLimit {
    fn parse(v: &Value) -> Option<Self> {
        let used = v["usedPercent"].as_i64()?.clamp(0, 100) as u8;
        Some(Self {
            minutes: v["windowDurationMins"].as_i64().unwrap_or(0),
            left: 100 - used,
            reset: v["resetsAt"].as_i64(),
        })
    }
    pub fn label(&self) -> String {
        match self.minutes {
            10080 => tr("Weekly").into(),
            1440 => if current() == UiLanguage::Ru {
                tr("Daily quota")
            } else {
                "Daily"
            }
            .into(),
            n if n > 0 && n % 60 == 0 => message("{}-hour", n / 60),
            n if n > 0 => message("{}-minute", n),
            _ => tr("Usage").into(),
        }
    }
    pub fn summary(&self) -> String {
        format!("{} · {}", self.label(), message("{}% left", self.left))
    }
    pub fn reset_label(&self) -> Option<String> {
        let date = DateTime::from_timestamp(self.reset?, 0)?.with_timezone(&Local);
        Some(message(
            "Resets {}",
            date.format(if current() == UiLanguage::Ru {
                "%d.%m, %H:%M"
            } else {
                "%b %-d, %-I:%M %p"
            }),
        ))
    }
}
#[derive(Default, Debug)]
pub struct Activity {
    pub days: Vec<(NaiveDate, u64)>,
    pub lifetime: Option<u64>,
    pub current: Option<u64>,
    pub longest: Option<u64>,
    pub peak: Option<u64>,
}
impl Activity {
    fn read(r: &Value) -> Self {
        let s = &r["summary"];
        let days = list(r, "dailyUsageBuckets")
            .iter()
            .filter_map(|v| {
                let date =
                    NaiveDate::parse_from_str(super::s(v, "startDate").get(..10)?, "%Y-%m-%d")
                        .ok()?;
                Some((date, v["tokens"].as_u64()?))
            })
            .collect::<BTreeMap<_, _>>();
        Self {
            days: days
                .into_iter()
                .rev()
                .take(366)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect(),
            lifetime: s["lifetimeTokens"].as_u64(),
            current: s["currentStreakDays"].as_u64(),
            longest: s["longestStreakDays"].as_u64(),
            peak: s["peakDailyTokens"].as_u64(),
        }
    }
}
#[derive(Default, Debug)]
pub struct Usage {
    pub windows: [Option<WindowLimit>; 2],
    pub activity: Option<Activity>,
    pub checking: bool,
    pub issue: bool,
    pub loading_activity: bool,
    pub other: Vec<(String, WindowLimit)>,
    pub server_allowed: Option<bool>,
    rate_revision: u64,
    token_revision: u64,
}
#[derive(Clone, Debug)]
pub(super) enum Read {
    Windows(u64),
    Activity(u64),
}
impl Usage {
    pub fn summaries(&self) -> Vec<String> {
        let mut items = self
            .windows
            .iter()
            .flatten()
            .map(WindowLimit::summary)
            .collect::<Vec<_>>();
        if self.issue {
            items.push(tr("Usage unavailable").into())
        } else if items.is_empty() {
            items.push(
                tr(if self.checking {
                    "Checking usage…"
                } else {
                    "No usage limits reported"
                })
                .into(),
            )
        }
        items
    }
    pub fn parse(&mut self, v: &Value, partial: bool) {
        let single = &v["rateLimits"];
        let by = &v["rateLimitsByLimitId"];
        let primary = if by["codex"].is_object() {
            &by["codex"]
        } else {
            single
        };
        let id = s(primary, "limitId");
        if partial && !id.is_empty() && id != "codex" {
            return;
        }
        for (i, key) in ["primary", "secondary"].into_iter().enumerate() {
            let next = WindowLimit::parse(&primary[key]);
            if !partial || next.is_some() {
                self.windows[i] = next
            }
        }
        if !partial {
            self.server_allowed = v["ordinaryUsageAllowed"].as_bool();
            self.other.clear();
            if let Some(by) = by.as_object() {
                for (other, rl) in by
                    .iter()
                    .filter(|(key, _)| key.as_str() != "codex" && key.as_str() != id)
                    .take(24)
                {
                    for k in ["primary", "secondary"] {
                        let Some(window) = WindowLimit::parse(&rl[k]) else {
                            continue;
                        };
                        self.other.push((
                            rl["limitName"]
                                .as_str()
                                .filter(|v| !v.is_empty())
                                .unwrap_or(other)
                                .to_string(),
                            window,
                        ))
                    }
                }
            }
        }
        self.issue = false;
    }
    pub(super) fn response(&mut self, request: Read, data: Option<&Value>) {
        match request {
            Read::Windows(rev) if rev == self.rate_revision => {
                self.checking = false;
                if let Some(payload) = data {
                    self.parse(payload, false)
                } else {
                    self.issue = true;
                    self.windows = [None, None];
                    self.server_allowed = None;
                    self.other.clear()
                }
            }
            Read::Activity(rev) if rev == self.token_revision => {
                self.loading_activity = false;
                self.activity = data.map(Activity::read)
            }
            _ => {}
        }
    }
    #[cfg(debug_assertions)]
    pub fn fixture(&mut self) {
        self.parse(&json!({"rateLimits":{"primary":{"usedPercent":7,"windowDurationMins":300},"secondary":{"usedPercent":24,"windowDurationMins":10080}}}),false);
        self.activity = Some(Activity {
            days: (0..30)
                .map(|i| {
                    (
                        chrono::Local::now().date_naive() - chrono::Days::new(29 - i),
                        (i * 73 % 31 + i * 51 % 17 + 2) * 32500,
                    )
                })
                .collect(),
            lifetime: Some(245180000),
            current: Some(7),
            longest: Some(19),
            peak: Some(2175240),
        });
        self.checking = false;
        self.loading_activity = false
    }
}
impl Session {
    pub fn limits(&mut self) {
        if !self.ready || self.usage.checking {
            return;
        }
        #[cfg(debug_assertions)]
        if std::env::args().any(|a| a == "--qa") {
            self.usage.fixture();
            return;
        }
        self.usage.checking = true;
        self.usage.rate_revision += 1;
        self.ask(
            Request::Usage(Read::Windows(self.usage.rate_revision)),
            "account/rateLimits/read",
            json!({}),
        )
    }
    pub fn load_activity(&mut self) {
        self.limits();
        if !self.ready || self.usage.loading_activity {
            return;
        }
        #[cfg(debug_assertions)]
        if std::env::args().any(|a| a == "--qa") {
            return;
        }
        self.usage.loading_activity = true;
        self.usage.token_revision += 1;
        self.ask(
            Request::Usage(Read::Activity(self.usage.token_revision)),
            "account/usage/read",
            json!({}),
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn absent_quota_windows_do_not_erase_known_windows_on_sparse_updates() {
        let mut u = Usage::default();
        u.parse(&json!({"ordinaryUsageAllowed":false,"rateLimits":{"primary":{"usedPercent":12,"windowDurationMins":300,"resetsAt":1780123456},"secondary":{"usedPercent":164,"windowDurationMins":10080}}}),false);
        assert_eq!(
            u.windows
                .iter()
                .flatten()
                .map(|limit| limit.left)
                .collect::<Vec<_>>(),
            [88, 0],
        );
        assert!(u.windows[0].as_ref().unwrap().reset_label().is_some());
        u.parse(
            &json!({"rateLimits":{"secondary":{"usedPercent":20,"windowDurationMins":10080}}}),
            true,
        );
        assert_eq!(
            u.windows
                .iter()
                .flatten()
                .map(|limit| limit.left)
                .collect::<Vec<_>>(),
            [88, 80],
        );
        assert_eq!(u.server_allowed, Some(false));
        u.parse(&json!({"rateLimitsByLimitId":{"codex":{"primary":{"usedPercent":13,"windowDurationMins":1440}},"review":{"limitName":"Code review","secondary":{"usedPercent":10,"windowDurationMins":10080}}}}),false);
        assert_eq!(u.windows[0].as_ref().unwrap().left, 87);
        assert!(u.windows[1].is_none());
        assert_eq!(u.other[0].0, "Code review");
        assert_eq!(u.server_allowed, None);
        u.parse(
            &json!({"rateLimits":{"limitId":"other","primary":{"usedPercent":100}}}),
            true,
        );
        assert_eq!(u.windows[0].as_ref().unwrap().left, 87);
    }
    #[test]
    fn chart_handles_missing_days_and_ignores_late_results() {
        let mut u = Usage {
            token_revision: 3,
            loading_activity: true,
            ..Default::default()
        };
        u.response(Read::Activity(3),Some(&json!({"summary":{"currentStreakDays":2},
            "dailyUsageBuckets":[{"startDate":"2026-12-12","tokens":123},{"startDate":"2026-12-08T00:00:00Z","tokens":50},
            {"startDate":"not a date","tokens":6},{"startDate":"2026-12-08","tokens":10}]})));
        u.response(Read::Activity(1), None);
        let a = u.activity.as_ref().unwrap();
        assert!(!u.loading_activity && a.lifetime.is_none() && a.current == Some(2));
        assert_eq!(a.days.len(), 2);
        assert_eq!(a.days[0].1, 10);
        assert_eq!(a.days[1].1, 123);
    }
}

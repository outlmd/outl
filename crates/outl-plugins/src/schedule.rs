//! Timer scheduling for plugins that declare `contributes.timers`.
//!
//! Pure time arithmetic, no engine and no clock: a client passes `Instant`s in,
//! so tests need no sleeping. The host only *lists* timers; the client owns the
//! loop and runs each due command itself.

use std::time::{Duration, Instant};

/// Shortest interval a timer may declare. Guards the user's network quota and
/// battery from a plugin that polls every second.
pub const MIN_TIMER_INTERVAL: Duration = Duration::from_secs(60);

/// Parse a timer `every` string (`90s`, `5m`, `1h`).
///
/// Grammar `^[1-9][0-9]*[smh]$`: no sign, no spaces, no decimals, no zero.
/// Returns the duration without applying [`MIN_TIMER_INTERVAL`]; the manifest
/// validator enforces the minimum so it can report it with its own error.
pub fn parse_every(s: &str) -> Result<Duration, String> {
    let bad = || format!("`{s}` is not a duration like 30s, 5m or 1h");
    let unit = match s.chars().last() {
        Some('s') => 1u64,
        Some('m') => 60,
        Some('h') => 3600,
        _ => return Err(bad()),
    };
    let digits = &s[..s.len() - 1];
    let mut chars = digits.chars();
    let first_ok = matches!(chars.next(), Some('1'..='9'));
    if !first_ok || !chars.all(|c| c.is_ascii_digit()) {
        return Err(bad());
    }
    let n: u64 = digits.parse().map_err(|_| bad())?;
    n.checked_mul(unit).map(Duration::from_secs).ok_or_else(bad)
}

/// One timer a plugin declared, resolved to a duration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimerSpec {
    /// Owning plugin id.
    pub plugin_id: String,
    /// Command id to run when the timer fires.
    pub command_id: String,
    /// Interval between runs.
    pub every: Duration,
}

#[derive(Debug)]
struct Entry {
    spec: TimerSpec,
    next_due: Instant,
}

/// When each timer next fires. Missed ticks collapse into one run: after a
/// run, `next_due = now + every`, never `+= every`.
#[derive(Debug, Default)]
pub struct TimerSchedule {
    entries: Vec<Entry>,
}

impl TimerSchedule {
    /// Start a schedule at `now`; each timer first fires one interval later.
    pub fn new(specs: Vec<TimerSpec>, now: Instant) -> Self {
        let entries = specs
            .into_iter()
            .map(|spec| Entry {
                next_due: now + spec.every,
                spec,
            })
            .collect();
        Self { entries }
    }

    /// `(plugin_id, command_id)` of every timer due at `now`, rescheduled to
    /// `now + every`.
    pub fn due(&mut self, now: Instant) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for e in &mut self.entries {
            if e.next_due <= now {
                e.next_due = now + e.spec.every;
                out.push((e.spec.plugin_id.clone(), e.spec.command_id.clone()));
            }
        }
        out
    }

    /// Earliest instant any timer is due, `None` for an empty schedule.
    pub fn next_due(&self) -> Option<Instant> {
        self.entries.iter().map(|e| e.next_due).min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(plugin: &str, cmd: &str, secs: u64) -> TimerSpec {
        TimerSpec {
            plugin_id: plugin.into(),
            command_id: cmd.into(),
            every: Duration::from_secs(secs),
        }
    }

    #[test]
    fn parse_every_accepts_s_m_h() {
        assert_eq!(parse_every("90s"), Ok(Duration::from_secs(90)));
        assert_eq!(parse_every("5m"), Ok(Duration::from_secs(300)));
        assert_eq!(parse_every("1h"), Ok(Duration::from_secs(3600)));
    }

    #[test]
    fn parse_every_rejects_garbage() {
        for bad in [
            "",
            "5",
            "0m",
            "-1m",
            "1.5m",
            "5 m",
            "5M",
            "m",
            "+5m",
            "99999999999999999999h",
        ] {
            assert!(parse_every(bad).is_err(), "`{bad}` must be rejected");
        }
    }

    #[test]
    fn not_due_before_every() {
        let t0 = Instant::now();
        let mut s = TimerSchedule::new(vec![spec("p", "c", 60)], t0);
        assert!(s.due(t0 + Duration::from_secs(59)).is_empty());
    }

    #[test]
    fn due_exactly_at_every() {
        let t0 = Instant::now();
        let mut s = TimerSchedule::new(vec![spec("p", "c", 60)], t0);
        let got = s.due(t0 + Duration::from_secs(60));
        assert_eq!(got, vec![("p".to_string(), "c".to_string())]);
    }

    #[test]
    fn collapses_missed_ticks() {
        let t0 = Instant::now();
        let mut s = TimerSchedule::new(vec![spec("p", "c", 60)], t0);
        let now = t0 + Duration::from_secs(600);
        assert_eq!(s.due(now).len(), 1);
        assert_eq!(s.next_due(), Some(now + Duration::from_secs(60)));
        assert!(s.due(now + Duration::from_secs(59)).is_empty());
    }

    #[test]
    fn two_specs_are_independent() {
        let t0 = Instant::now();
        let mut s = TimerSchedule::new(vec![spec("p", "fast", 60), spec("p", "slow", 300)], t0);
        assert_eq!(
            s.due(t0 + Duration::from_secs(60)),
            vec![("p".into(), "fast".into())]
        );
        assert_eq!(s.next_due(), Some(t0 + Duration::from_secs(120)));
        let got = s.due(t0 + Duration::from_secs(300));
        assert_eq!(got.len(), 2);
    }

    #[test]
    fn empty_schedule_has_no_next_due() {
        let t0 = Instant::now();
        let mut s = TimerSchedule::new(vec![], t0);
        assert_eq!(s.next_due(), None);
        assert!(s.due(t0 + Duration::from_secs(9999)).is_empty());
    }
}

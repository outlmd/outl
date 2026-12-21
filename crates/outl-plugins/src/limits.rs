//! Every limit the host puts on a plugin, in one place.
//!
//! A number that bounds a plugin lives here as a named const, so changing it is
//! one edit and the message a user reads names the same value the code
//! enforces. Callers use the consts; nothing else in the crate carries a limit
//! literal.
//!
//! Two kinds of limit:
//!
//! - **Hard**: the turn is over. The host throws away what the turn asked to
//!   write and says so (see [`LimitHit::message`]). A plugin that catches the
//!   error and keeps calling the host dies on its next call, because the hit
//!   is sticky for the rest of the turn.
//! - **Load**: the manifest is refused and the plugin does not load.
//!
//! Boa's own caps (loop iterations, nested calls, VM stack) are hard limits too:
//! JS cannot catch them, and the turn they end is a stop like any other. The
//! exception is an async function that already awaited: Boa ends it and drops
//! the error, so the host never learns of it and the turn counts as clean.
//!
//! What no limit here can stop: Boa 0.22 has no interrupt hook, so the clock is
//! only read on a host call (every `__outl_*` native), between promise jobs and
//! once more when the turn returns (a turn that ends late is stopped then, with
//! its writes discarded).
//! A pure-CPU stretch that makes no host call stays uninterruptible: a
//! `for(;;){}`-free but long `all.filter(a => all.some(b => ...))` (native
//! iteration runs no loop opcode), a regex with catastrophic backtracking, a
//! huge `String.prototype.repeat`. Closing those needs a patched Boa, which this
//! repo does not vendor. Until then a hang is reported (`HealthStore::stuck`,
//! see `health.rs`) and counted as a crash, and the plugin is paused after the
//! second one.

use std::time::Duration;

use boa_engine::error::RuntimeLimitError;

/// What kind of turn is running, which decides its time budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TurnKind {
    /// Evaluating the bundle and calling `activate`.
    Activate,
    /// A command the user or a page view asked for.
    Command,
    /// A command a timer started.
    Timer,
    /// A command that runs once on a fresh load.
    Bootstrap,
    /// An `onOp` hook, a read-later capture or a sync transport call.
    Hook,
    /// A page view or content transformer: the user is waiting to see it.
    View,
}

impl TurnKind {
    /// Stable id of the kind, for state kept on disk.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Activate => "activate",
            Self::Command => "command",
            Self::Timer => "timer",
            Self::Bootstrap => "bootstrap",
            Self::Hook => "hook",
            Self::View => "view",
        }
    }

    /// How the kind reads in a message.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Activate => "activation",
            Self::Command => "command",
            Self::Timer => "timer run",
            Self::Bootstrap => "bootstrap run",
            Self::Hook => "hook",
            Self::View => "view",
        }
    }
}

/// How long `activate` may take.
pub const ACTIVATE_BUDGET: Duration = Duration::from_secs(15);
/// How long a command, timer run or bootstrap may take. A sync reads both
/// sides before it writes, and every fetch is clamped to 15 s.
pub const COMMAND_BUDGET: Duration = Duration::from_secs(120);
/// How long a hook or a view may take. Hooks run per edit.
pub const HOOK_BUDGET: Duration = Duration::from_secs(30);

/// The time budget of a turn of this kind.
pub const fn budget(kind: TurnKind) -> Duration {
    match kind {
        TurnKind::Activate => ACTIVATE_BUDGET,
        TurnKind::Command | TurnKind::Timer | TurnKind::Bootstrap => COMMAND_BUDGET,
        TurnKind::Hook | TurnKind::View => HOOK_BUDGET,
    }
}

/// Promise jobs one turn may run. A real async handler needs tens.
pub const MAX_JOBS_PER_TURN: u64 = 100_000;

/// Loop iterations per call frame (Boa counts per frame, not per turn).
pub const LOOP_ITERATIONS_PER_FRAME: u64 = 20_000_000;
/// Nested JS calls.
pub const RECURSION_DEPTH: usize = 2_000;
/// Boa VM stack slots. Not a bound on what a host call may carry.
pub const VM_STACK_SLOTS: usize = 16 * 1024;

/// How far past its deadline a turn may still write `ctx.storage`. A fetch is
/// cut to the time the turn has left, so a sync reaches its closing save with
/// none: refusing it there would keep half of the keys. The turn is still
/// stopped, at its end, and its writes are abandoned.
pub const STORAGE_GRACE: Duration = Duration::from_millis(250);

/// Shortest interval a timer may declare. Guards the user's network quota and
/// battery from a plugin that polls every second.
pub const MIN_TIMER_INTERVAL: Duration = Duration::from_secs(60);
/// Longest interval a timer may declare. Also keeps `Instant + interval from
/// the manifest` far from overflow, which panics.
pub const MAX_TIMER_INTERVAL: Duration = Duration::from_secs(7 * 24 * 3600);

/// How far past its own budget a turn may run before a waiting caller calls it
/// stuck. A turn inside the slack is only slow.
pub const STUCK_SLACK: Duration = Duration::from_secs(10);
/// How long a call that backs a menu or a render waits in line behind another
/// plugin's turn before it is told the plugin host is busy.
pub const QUICK_WAIT: Duration = Duration::from_secs(2);
/// How long a call the user asked for waits in line before it is told so.
pub const RUN_WAIT: Duration = Duration::from_secs(5);
/// How often a waiting caller looks at the clock.
pub const WAIT_POLL: Duration = Duration::from_millis(100);

/// Stack of the thread every plugin runs on. The default of 2 MiB lets a deep
/// native recursion (`JSON.stringify` of a nested array) overflow and abort the
/// whole app. Virtual memory: the pages are committed as they are touched.
pub const PLUGIN_THREAD_STACK_BYTES: usize = 16 << 20;

/// Consecutive stops of one kind of turn, with no clean turn of that kind in
/// between, that pause a plugin on this device.
pub const STRIKES_TO_PAUSE: u8 = 3;
/// Consecutive stops, with no clean turn of that kind in between, that were
/// spared because the plugin spent them on the network. Each one held the one
/// plugin thread for a whole budget, so a plugin cannot be spared for ever.
pub const SPARED_STOPS_TO_PAUSE: u8 = 10;
/// Consecutive crashes (the app ended or hung inside the plugin, or its engine
/// panicked), with no clean turn of the plugin in between, that pause it. Two,
/// so a normal quit or an OS kill during a turn costs one strike and the
/// second launch of a crash loop is the last.
pub const CRASH_STRIKES_TO_PAUSE: u8 = 2;
/// A turn stopped by its time budget is not counted against the plugin when at
/// least this share of it was spent inside `ctx.net.fetch`: a slow or absent
/// network is not the plugin misbehaving.
pub const NET_WAIT_SHARE_PERCENT: u32 = 50;

/// Whether a limit ends the turn or the load.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// The whole turn is abandoned.
    Hard,
    /// The manifest is refused.
    Load,
}

/// One bound on a plugin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Limit {
    /// Wall time of one turn, by kind.
    TurnTime(TurnKind),
    /// Promise jobs in one turn.
    Jobs,
    /// Loop iterations in one call frame, counted by Boa.
    LoopIterations,
    /// Nested JS calls, counted by Boa.
    Recursion,
    /// Slots of the Boa VM stack.
    VmStack,
    /// Range of a manifest timer's `every`.
    TimerEvery,
}

impl Limit {
    /// Every limit, for the table test and for docs.
    pub const ALL: &'static [Limit] = &[
        Limit::TurnTime(TurnKind::Activate),
        Limit::TurnTime(TurnKind::Command),
        Limit::TurnTime(TurnKind::Timer),
        Limit::TurnTime(TurnKind::Bootstrap),
        Limit::TurnTime(TurnKind::Hook),
        Limit::TurnTime(TurnKind::View),
        Limit::Jobs,
        Limit::LoopIterations,
        Limit::Recursion,
        Limit::VmStack,
        Limit::TimerEvery,
    ];

    /// Stable id, as shown to the user.
    pub const fn name(&self) -> &'static str {
        match self {
            Self::TurnTime(_) => "turn-time",
            Self::Jobs => "jobs",
            Self::LoopIterations => "loop-iterations",
            Self::Recursion => "recursion",
            Self::VmStack => "vm-stack",
            Self::TimerEvery => "timer-every",
        }
    }

    /// The bound, ready to print.
    pub fn value(&self) -> String {
        match self {
            Self::TurnTime(kind) => format!("{} s", budget(*kind).as_secs()),
            Self::Jobs => format!("{MAX_JOBS_PER_TURN} jobs"),
            Self::LoopIterations => format!("{LOOP_ITERATIONS_PER_FRAME} iterations"),
            Self::Recursion => format!("{RECURSION_DEPTH} nested calls"),
            Self::VmStack => format!("{VM_STACK_SLOTS} slots"),
            Self::TimerEvery => format!(
                "{} s to {} days",
                MIN_TIMER_INTERVAL.as_secs(),
                MAX_TIMER_INTERVAL.as_secs() / (24 * 3600)
            ),
        }
    }

    /// What reaching it costs.
    pub const fn class(&self) -> Class {
        match self {
            Self::TurnTime(_)
            | Self::Jobs
            | Self::LoopIterations
            | Self::Recursion
            | Self::VmStack => Class::Hard,
            Self::TimerEvery => Class::Load,
        }
    }
}

/// A limit that was reached, and how.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LimitHit {
    /// Which limit.
    pub limit: Limit,
    /// What happened, as a clause without a final period.
    pub detail: String,
    /// What the stop means for the plugin from now on (its strike count, or
    /// that it is paused). Empty until the host has judged the turn.
    pub note: String,
}

impl LimitHit {
    /// A turn of `kind` ran past `budget`.
    pub fn turn_time(kind: TurnKind, budget: Duration) -> Self {
        Self {
            limit: Limit::TurnTime(kind),
            detail: format!(
                "the {} ran past its time budget of {} ms",
                kind.label(),
                budget.as_millis()
            ),
            note: String::new(),
        }
    }

    /// A turn queued more than [`MAX_JOBS_PER_TURN`] promise jobs.
    pub fn jobs() -> Self {
        Self {
            limit: Limit::Jobs,
            detail: format!("more than {MAX_JOBS_PER_TURN} promise jobs ran in one turn"),
            note: String::new(),
        }
    }

    /// Boa ended the script at one of its own caps.
    pub(crate) fn runtime(limit: RuntimeLimitError) -> Self {
        let (limit, what) = match limit {
            RuntimeLimitError::LoopIteration => (Limit::LoopIterations, "a loop did not end"),
            RuntimeLimitError::Recursion => (Limit::Recursion, "a function kept calling itself"),
            RuntimeLimitError::StackSize => (Limit::VmStack, "the script filled its stack"),
        };
        Self {
            limit,
            detail: what.to_string(),
            note: String::new(),
        }
    }

    /// A manifest timer asked for an interval outside the allowed range.
    pub fn timer_every(every: &str) -> Self {
        Self {
            limit: Limit::TimerEvery,
            detail: format!("timer `every` is `{every}`"),
            note: String::new(),
        }
    }

    /// The line a person reads. One shape for every limit:
    /// `{name} ({id}): {what happened}. Limit {limit}={value}. {consequence}`.
    pub fn message(&self, plugin_id: &str, name: &str) -> String {
        let consequence = match self.limit.class() {
            Class::Hard => "This run was discarded, nothing was written.",
            Class::Load => "The plugin was not loaded.",
        };
        let note = if self.note.is_empty() { "" } else { " " };
        format!(
            "{name} ({plugin_id}): {}. Limit {}={}. {consequence}{note}{}",
            self.detail,
            self.limit.name(),
            self.limit.value(),
            self.note
        )
    }
}

impl std::fmt::Display for LimitHit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.limit.name(), self.detail)
    }
}

/// What a turn has used up so far.
#[derive(Debug, Default)]
pub struct Meter {
    jobs: u64,
}

impl Meter {
    /// Start counting again, for a new turn.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Count one promise job.
    pub fn charge_job(&mut self) -> Result<(), LimitHit> {
        self.jobs += 1;
        if self.jobs > MAX_JOBS_PER_TURN {
            Err(LimitHit::jobs())
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_message_names_the_plugin_the_limit_and_its_value() {
        for limit in Limit::ALL {
            let hit = LimitHit {
                limit: *limit,
                detail: "something happened".into(),
                note: String::new(),
            };
            let msg = hit.message("run.x.demo", "Demo");
            assert!(
                msg.starts_with("Demo (run.x.demo): something happened."),
                "{msg}"
            );
            assert!(msg.contains(limit.name()), "{msg}");
            assert!(msg.contains(&limit.value()), "{msg}");
            assert!(
                msg.contains(match limit.class() {
                    Class::Hard => "nothing was written",
                    Class::Load => "not loaded",
                }),
                "{msg}"
            );
        }
    }

    #[test]
    fn a_note_follows_the_consequence_and_an_empty_one_adds_nothing() {
        let mut hit = LimitHit::jobs();
        let bare = hit.message("run.x.demo", "Demo");
        assert!(bare.ends_with("nothing was written."), "{bare}");

        hit.note = "Stopped 1 of 3 times in a row.".into();
        let noted = hit.message("run.x.demo", "Demo");
        assert!(noted.starts_with(&bare), "{noted}");
        assert!(
            noted.ends_with(" Stopped 1 of 3 times in a row."),
            "{noted}"
        );
    }

    #[test]
    fn the_limit_names_are_distinct_per_kind_of_limit() {
        let mut names: Vec<_> = Limit::ALL.iter().map(Limit::name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(
            names,
            [
                "jobs",
                "loop-iterations",
                "recursion",
                "timer-every",
                "turn-time",
                "vm-stack"
            ]
        );
    }

    #[test]
    fn budgets_follow_the_table() {
        assert_eq!(budget(TurnKind::Activate), Duration::from_secs(15));
        for k in [TurnKind::Command, TurnKind::Timer, TurnKind::Bootstrap] {
            assert_eq!(budget(k), Duration::from_secs(120));
        }
        for k in [TurnKind::Hook, TurnKind::View] {
            assert_eq!(budget(k), Duration::from_secs(30));
        }
    }

    #[test]
    fn the_job_meter_stops_one_past_the_cap_and_starts_over() {
        let mut m = Meter::default();
        for _ in 0..MAX_JOBS_PER_TURN {
            m.charge_job().unwrap();
        }
        assert_eq!(m.charge_job().unwrap_err().limit, Limit::Jobs);
        m.reset();
        assert!(m.charge_job().is_ok());
    }
}

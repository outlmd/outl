//! How a caller waits on the plugin thread without waiting forever.
//!
//! One thread runs every plugin, so a caller can be held up two ways, and they
//! are not the same:
//!
//! - **Busy**: a healthy plugin is mid-turn (a 120 s sync) and the request sits
//!   in line behind it. Not a fault, and nobody is blamed: after a short wait
//!   suited to the call the caller gets a message that names the plugin that is
//!   running, and the request is cancelled so it cannot run later and surprise
//!   the user.
//! - **Stuck**: the turn running NOW has gone past its own budget plus
//!   [`WaitPolicy::slack`]. Every caller is answered at once with that plugin's
//!   name, whether it waited or arrived later. Stuck is derived from the clock,
//!   never stored: when the turn finally ends the plugin host is as good as new.
//!
//! A timeout measured from the moment a request was queued would blame a
//! healthy plugin for the one in front of it, so the clock that matters is the
//! running turn's, published by `outl_plugins::watch::TurnWatch` at the engine
//! seam. A turn that is running no plugin JS (loading, applying, marketplace
//! HTTP) is judged on the request instead, from the last sign of progress.

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use outl_plugins::health::HealthStore;
use outl_plugins::limits::{self, TurnKind};
use outl_plugins::watch::{RunningTurn, TurnWatch};

use super::{PluginRequest, PluginService};

/// How long a caller waits and how a stuck turn is told from a busy one.
#[derive(Debug, Clone)]
pub struct WaitPolicy {
    /// How far past its budget a turn may run before it is called stuck.
    pub slack: Duration,
    /// How long a call that backs a menu or a render waits in line.
    pub quick: Duration,
    /// How long a call the user asked for waits in line.
    pub run: Duration,
    /// How often a waiting caller looks at the clock.
    pub poll: Duration,
}

impl Default for WaitPolicy {
    fn default() -> Self {
        Self {
            slack: limits::STUCK_SLACK,
            quick: limits::QUICK_WAIT,
            run: limits::RUN_WAIT,
            poll: limits::WAIT_POLL,
        }
    }
}

/// What a client can change about how the plugin thread runs; tests shrink it.
#[derive(Debug, Clone, Default)]
pub struct PluginLimits {
    /// Replacement turn budgets, applied to every plugin loaded.
    pub budgets: Vec<(TurnKind, Duration)>,
    /// How callers wait.
    pub wait: WaitPolicy,
    /// What this device remembers about each plugin's stops and crashes.
    pub health: HealthStore,
}

impl PluginLimits {
    /// The budget a turn of `kind` has under these limits.
    pub(crate) fn budget(&self, kind: TurnKind) -> Duration {
        self.budgets
            .iter()
            .rev()
            .find(|(k, _)| *k == kind)
            .map_or_else(|| limits::budget(kind), |(_, d)| *d)
    }
}

/// How long a call waits in line before it gives up.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Wait {
    /// A menu or a render: [`WaitPolicy::quick`].
    Quick,
    /// What the user asked for: [`WaitPolicy::run`].
    Run,
    /// Never gives up on a busy thread, only a stuck one (read-later).
    Patient,
}

impl Wait {
    /// How long a caller of this kind waits in line before it gives up.
    fn in_line(self, policy: &WaitPolicy) -> Duration {
        match self {
            Self::Quick => policy.quick,
            Self::Run => policy.run,
            Self::Patient => Duration::MAX,
        }
    }
}

/// Why a call has no answer.
#[derive(Debug)]
pub(crate) enum Unanswered {
    /// The thread is gone.
    Unavailable,
    /// The thread dropped the request without answering (it panicked).
    NoReply,
    /// A healthy plugin is mid-turn; the request was cancelled.
    Busy(String),
    /// The running turn is past its budget; the request was cancelled.
    Stuck(String),
}

impl Unanswered {
    /// The words for a caller that can show an error.
    pub(crate) fn into_message(self) -> String {
        match self {
            Self::Unavailable => "plugin host unavailable".to_string(),
            Self::NoReply => "plugin host did not reply".to_string(),
            Self::Busy(m) | Self::Stuck(m) => m,
        }
    }

    /// The answer of a caller that has nowhere to show an error: an empty one,
    /// and the reason in the log.
    pub(crate) fn or_default<T: Default>(self) -> T {
        if let Self::Busy(m) | Self::Stuck(m) = &self {
            tracing::warn!("plugin request not answered: {m}");
        }
        T::default()
    }
}

/// Where a request stands, decided once by whoever gets there first: the thread
/// takes it to run, or the caller cancels it because it stopped waiting.
pub(crate) struct Gate(AtomicU8);

impl Gate {
    const QUEUED: u8 = 0;
    const STARTED: u8 = 1;
    const CANCELLED: u8 = 2;

    fn new() -> Self {
        Self(AtomicU8::new(Self::QUEUED))
    }

    /// The thread takes the request. `false`: the caller gave up first, skip it.
    pub(crate) fn claim(&self) -> bool {
        self.0
            .compare_exchange(
                Self::QUEUED,
                Self::STARTED,
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .is_ok()
    }

    /// The caller stops waiting. `false`: the thread already took the request,
    /// which will answer.
    fn cancel(&self) -> bool {
        self.0
            .compare_exchange(
                Self::QUEUED,
                Self::CANCELLED,
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .is_ok()
    }
}

/// A request and its gate, as the thread receives it.
pub(crate) struct Envelope {
    pub(crate) request: PluginRequest,
    pub(crate) gate: Arc<Gate>,
}

impl Envelope {
    /// A request nobody waits on.
    pub(crate) fn unawaited(request: PluginRequest) -> Self {
        Self {
            request,
            gate: Arc::new(Gate::new()),
        }
    }
}

/// What the thread is working on besides plugin JS.
struct Working {
    kind: TurnKind,
    plugin: Option<String>,
    started: Instant,
}

/// What the plugin thread is doing, for the callers that wait on it. Written by
/// the thread, read by every waiting caller.
pub(crate) struct Activity {
    pub(crate) watch: TurnWatch,
    request: Mutex<Option<Working>>,
}

impl Activity {
    pub(crate) fn new(watch: TurnWatch) -> Self {
        Self {
            watch,
            request: Mutex::new(None),
        }
    }

    fn request(&self) -> std::sync::MutexGuard<'_, Option<Working>> {
        self.request.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The thread starts working on `request`, until the returned scope is
    /// dropped: however the work ends (done, skipped, panicked) it is over.
    pub(crate) fn begin_request(&self, request: &PluginRequest) -> RequestScope<'_> {
        *self.request() = Some(Working {
            kind: request.turn_kind(),
            plugin: request.plugin_id().map(str::to_string),
            started: Instant::now(),
        });
        RequestScope(self)
    }

    fn verdict(&self, now: Instant, limits: &PluginLimits) -> Verdict {
        let working = self.request();
        let running = self.watch.running();
        let in_a_turn = running.is_some();
        let v = judge(
            running,
            self.watch.last_end(),
            working.as_ref(),
            now,
            limits,
        );
        if in_a_turn && matches!(v, Verdict::Stuck(_)) {
            limits.health.stuck(); // a hang is a crash on the record
        }
        v
    }
}

/// The request the thread is working on, for as long as this lives.
pub(crate) struct RequestScope<'a>(&'a Activity);

impl Drop for RequestScope<'_> {
    fn drop(&mut self) {
        *self.0.request() = None;
    }
}

/// What a waiting caller learns from looking at the thread.
#[derive(Debug, PartialEq, Eq)]
enum Verdict {
    /// Nothing is running: the request is about to be taken.
    Idle,
    /// Something healthy is running.
    Busy(String),
    /// What is running is past its limit.
    Stuck(String),
}

/// Pure: the thread's state and the time in, the verdict out.
fn judge(
    running: Option<RunningTurn>,
    last_end: Option<Instant>,
    working: Option<&Working>,
    now: Instant,
    limits: &PluginLimits,
) -> Verdict {
    let slack = limits.wait.slack;
    if let Some(r) = running {
        let ran = now.saturating_duration_since(r.started);
        let kind = r.kind.label();
        return if ran > r.budget.saturating_add(slack) {
            Verdict::Stuck(format!(
                "{} stopped responding: its {kind} has run for {}, past its {} limit. \
                 Plugins answer again when it ends, or after restarting outl. The editor is not affected.",
                r.plugin,
                secs(ran),
                secs(r.budget),
            ))
        } else {
            Verdict::Busy(format!(
                "{} is still running a {kind} ({} so far). Try again when it ends.",
                r.plugin,
                secs(ran),
            ))
        };
    }
    let Some(w) = working else {
        return Verdict::Idle;
    };
    let since = last_end.map_or(w.started, |e| e.max(w.started));
    let idle = now.saturating_duration_since(since);
    let who = w.plugin.as_deref().unwrap_or("the plugin host");
    if idle > limits.budget(w.kind).saturating_add(slack) {
        Verdict::Stuck(format!(
            "{who} stopped responding: nothing has moved for {}. \
             Plugins answer again when it ends, or after restarting outl. The editor is not affected.",
            secs(idle),
        ))
    } else {
        Verdict::Busy(format!("{who} is busy right now. Try again in a moment."))
    }
}

fn secs(d: Duration) -> String {
    if d.as_secs() >= 10 {
        format!("{} s", d.as_secs())
    } else {
        format!("{:.1} s", d.as_secs_f32())
    }
}

impl PluginService {
    /// Send the request `make` builds and wait for its answer, never longer
    /// than the thread's own state justifies (see the module docs).
    pub(crate) fn ask<T>(
        &self,
        wait: Wait,
        make: impl FnOnce(Sender<T>) -> PluginRequest,
    ) -> Result<T, Unanswered> {
        let (reply, rx) = mpsc::channel();
        let gate = Arc::new(Gate::new());
        let envelope = Envelope {
            request: make(reply),
            gate: gate.clone(),
        };
        self.tx
            .send(envelope)
            .map_err(|_| Unanswered::Unavailable)?;

        let policy = &self.limits.wait;
        let in_line = wait.in_line(policy);
        let began = Instant::now();
        loop {
            match rx.recv_timeout(policy.poll) {
                Ok(answer) => return Ok(answer),
                Err(RecvTimeoutError::Disconnected) => return Err(Unanswered::NoReply),
                Err(RecvTimeoutError::Timeout) => {}
            }
            match self.activity.verdict(Instant::now(), &self.limits) {
                Verdict::Stuck(m) => {
                    gate.cancel();
                    return Err(Unanswered::Stuck(m));
                }
                Verdict::Busy(m) if began.elapsed() >= in_line && gate.cancel() => {
                    return Err(Unanswered::Busy(m));
                }
                Verdict::Busy(_) | Verdict::Idle => {}
            }
        }
    }
}

#[cfg(test)]
mod tests;

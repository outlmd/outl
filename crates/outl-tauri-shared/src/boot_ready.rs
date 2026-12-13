//! "Is the workspace open yet" — asked once and waited on, not polled.
//!
//! Both clients used to answer this by asking repeatedly. The desktop
//! polled `workspace_stats` every 500 ms behind the loading screen; the
//! phone retried `open_today_journal` up to 50 times with a 200 ms
//! backoff. Neither can do better than its own interval, so the cost is
//! structural: a workspace that becomes ready 10 ms after a tick waits
//! out the rest of it, every launch, and the interval is the thing that
//! decides how long.
//!
//! The event already exists (`workspace-ready`), and both clients already
//! listen for it. The polling is there because an event can be *missed* —
//! emitted before the frontend subscribed, or lost to a webview reload
//! mid-boot — and a missed readiness signal is an app stuck on a spinner
//! forever. So the poll was never redundant; it was a fallback wearing a
//! hot path's clothes.
//!
//! [`WorkspaceReady`] replaces the fallback with a *question that
//! cannot be missed*: the state is latched, so asking after the fact
//! returns immediately, and asking before it blocks until it is set. A
//! client needs one call per boot instead of one per interval, and the
//! answer arrives when it is true rather than on the next tick.
//!
//! # A failed open is an answer too
//!
//! Waiting only for "ready" made a failed open indistinguishable from a
//! slow one: the opener logged and returned, the latch never flipped,
//! and the client kept asking "not yet" behind a spinner for good (#717).
//! On Windows the log goes to stderr, which a GUI-subsystem release
//! build drops, so nobody saw why. [`WorkspaceReady::fail`] records the
//! reason and wakes the waiters; `wait` still returns `false`, so
//! `false` now means "not yet **or** failed" and
//! [`WorkspaceReady::failure`] tells them apart. The client renders the
//! failure and offers a retry, and a later successful
//! [`WorkspaceReady::publish`] clears it.
//!
//! # Why this is not the `FirstPaintGate`
//!
//! They look alike and run in opposite directions.
//! [`crate::first_paint::FirstPaintGate`] carries work *backwards* past
//! the first frame (the backend waiting on the client); this carries one
//! fact *forwards* to the client (the client waiting on the backend).
//! Folding them into one "boot state" object would mean one lock on the
//! path of both, and the frontend's painted signal would then be ordered
//! against the workspace open for no reason.

use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::Duration;

use serde::Serialize;

/// Why the boot opener could not open the workspace, in words the user
/// can read.
///
/// A wire DTO: the `workspace_open_failure` command returns it and
/// `@outl/shared/boot` mirrors it (pinned by `tests/wire_mirrors.rs`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WorkspaceOpenFailure {
    /// The folder the opener tried, as the user configured it.
    pub path: String,
    /// What went wrong, verbatim from the error (or a plain sentence
    /// when the folder is simply gone).
    pub reason: String,
}

#[derive(Default)]
struct State {
    ready: bool,
    failure: Option<WorkspaceOpenFailure>,
}

/// Latched "the workspace is published" flag with a blocking wait.
///
/// Cloneable only behind an `Arc` (it holds a `Condvar`), which both
/// clients already do for every other slot on their `AppState`.
pub struct WorkspaceReady {
    /// `ready` is `true` once a workspace has been published. Never goes
    /// back to `false`: a workspace *switch* republishes, and a waiter
    /// that woke on the previous one asked a question that is still true.
    /// `failure` is the opener's last error, cleared by a publish.
    state: Mutex<State>,
    changed: Condvar,
}

impl WorkspaceReady {
    /// Not ready yet.
    pub fn new() -> Self {
        WorkspaceReady {
            state: Mutex::new(State::default()),
            changed: Condvar::new(),
        }
    }

    /// Lock the state, reading through a poisoned lock: both fields are
    /// plain values, so a panicking writer cannot leave them half-set.
    fn lock(&self) -> MutexGuard<'_, State> {
        match self.state.lock() {
            Ok(g) => g,
            Err(e) => e.into_inner(),
        }
    }

    /// The workspace is published. Wakes every waiter.
    ///
    /// Called by the opener **after** the slot is filled, never before:
    /// a waiter that wakes and finds `ERR_LOADING` is the bug this
    /// removes, reintroduced one line earlier.
    ///
    /// Clears any recorded failure: a successful open after a failed
    /// one (a retry, a re-pick) is a recovery, and a stale failure would
    /// keep the error screen up over a working workspace.
    pub fn publish(&self) {
        let mut state = self.lock();
        state.ready = true;
        state.failure = None;
        self.changed.notify_all();
    }

    /// The open failed. Records why and wakes every waiter, so a client
    /// blocked in `wait_workspace_ready` learns now rather than after
    /// its timeout.
    pub fn fail(&self, failure: WorkspaceOpenFailure) {
        self.lock().failure = Some(failure);
        self.changed.notify_all();
    }

    /// Run an opener body, turning a panic in it into a recorded failure.
    ///
    /// A panic before [`Self::publish`] used to kill the thread silently
    /// and leave the client on its spinner. The body keeps its own
    /// early-return failures (`fail`); this is the net under them for
    /// the ones nobody wrote a branch for. The panic is also logged at
    /// error level, though on a GUI-subsystem Windows build that goes
    /// nowhere, which is why it is latched.
    pub fn record_panic(&self, path: &str, body: impl FnOnce()) {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(body));
        let Err(payload) = result else { return };
        let reason = payload
            .downcast_ref::<&str>()
            .map(|s| (*s).to_string())
            .or_else(|| payload.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "the opener thread panicked".to_string());
        tracing::error!("workspace opener panicked for {path}: {reason}");
        // The body keeps going after `publish` (the interactive phase,
        // gate registration). A panic there is a bug, not a failed open:
        // latching it would put the error screen over a workspace that
        // is open and in use, and nothing would clear it.
        if self.lock().ready {
            return;
        }
        self.fail(WorkspaceOpenFailure {
            path: path.to_string(),
            reason: format!("outl hit an internal error while opening: {reason}"),
        });
    }

    /// The opener's last failure, if the open has not succeeded since.
    pub fn failure(&self) -> Option<WorkspaceOpenFailure> {
        self.lock().failure.clone()
    }

    /// Block until the workspace is published, the open fails, or
    /// `timeout` elapses. Returns whether it is ready.
    ///
    /// `false` is "not yet **or** failed"; ask [`Self::failure`] to tell
    /// them apart.
    ///
    /// **Blocking**, so a Tauri command calling this belongs on the
    /// blocking pool ([`crate::offload::run`]) and never on the IPC
    /// thread. On iOS that thread is the main thread, so a wait taken
    /// there is the scene-update watchdog kill (0x8BADF00D) with a
    /// perfectly healthy workspace opening behind it.
    ///
    /// A timeout is not a failure to report upward: it means "not yet",
    /// and the caller asks again. That is what keeps a slow open (a cold
    /// 700k-op replay on a phone) from being reported as a broken one.
    pub fn wait(&self, timeout: Duration) -> bool {
        let guard = self.lock();
        let (guard, _) = match self
            .changed
            .wait_timeout_while(guard, timeout, |s| !s.ready && s.failure.is_none())
        {
            Ok(pair) => pair,
            // A publisher panicked between setting the flag and
            // notifying. The flag is still the truth; read it.
            Err(e) => e.into_inner(),
        };
        guard.ready
    }
}

impl Default for WorkspaceReady {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn a_published_workspace_answers_without_waiting() {
        let ready = WorkspaceReady::new();
        ready.publish();
        let at = std::time::Instant::now();
        assert!(ready.wait(Duration::from_secs(30)));
        assert!(
            at.elapsed() < Duration::from_secs(1),
            "an already-published workspace blocked the waiter"
        );
    }

    /// The property the module exists for: the answer arrives when it
    /// becomes true, not on the next tick of someone's interval.
    #[test]
    fn a_waiter_wakes_on_publish() {
        let ready = Arc::new(WorkspaceReady::new());
        let publisher = Arc::clone(&ready);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            publisher.publish();
        });
        assert!(ready.wait(Duration::from_secs(30)), "the waiter never woke");
    }

    #[test]
    fn a_timeout_reports_not_ready_rather_than_failing() {
        let ready = WorkspaceReady::new();
        assert!(!ready.wait(Duration::from_millis(10)));
        assert!(ready.failure().is_none(), "a slow open is not a failure");
    }

    fn failure(reason: &str) -> WorkspaceOpenFailure {
        WorkspaceOpenFailure {
            path: "C:\\Users\\a\\outl".into(),
            reason: reason.into(),
        }
    }

    /// The bug behind #717: a failed open left every waiter sitting out
    /// its whole timeout, then asking again, forever.
    #[test]
    fn a_waiter_wakes_on_failure_instead_of_sitting_out_its_timeout() {
        let ready = Arc::new(WorkspaceReady::new());
        let opener = Arc::clone(&ready);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            opener.fail(failure("no such folder"));
        });
        let at = std::time::Instant::now();
        assert!(!ready.wait(Duration::from_secs(30)));
        assert!(
            at.elapsed() < Duration::from_secs(5),
            "the waiter slept through the failure"
        );
    }

    #[test]
    fn failure_returns_what_the_opener_recorded() {
        let ready = WorkspaceReady::new();
        ready.fail(failure("disk is full"));
        assert_eq!(ready.failure(), Some(failure("disk is full")));
    }

    /// A re-pick or retry that succeeds is a recovery, so the failure
    /// must not outlive it.
    #[test]
    fn publishing_after_a_failure_clears_it() {
        let ready = WorkspaceReady::new();
        ready.fail(failure("disk is full"));
        ready.publish();
        assert!(ready.failure().is_none());
        assert!(ready.wait(Duration::from_millis(10)));
    }

    #[test]
    fn a_panicking_opener_is_recorded_with_its_message() {
        let ready = WorkspaceReady::new();
        ready.record_panic("/w", || panic!("boom in the opener"));
        let got = ready.failure().expect("the panic was swallowed silently");
        assert_eq!(got.path, "/w");
        assert!(got.reason.contains("boom in the opener"), "{}", got.reason);
    }

    /// `panic!("{x}")` carries a `String`, `panic!("lit")` a `&str`.
    #[test]
    fn a_formatted_panic_message_survives_too() {
        let ready = WorkspaceReady::new();
        let n = 7;
        ready.record_panic("/w", || panic!("lock {n} poisoned"));
        let got = ready.failure().expect("recorded");
        assert!(got.reason.contains("lock 7 poisoned"), "{}", got.reason);
    }

    /// The opener body keeps running after `publish` (the desktop's
    /// interactive phase, mobile's gate registration). A panic there is
    /// a bug to log, not a failed open: reporting it would put an error
    /// screen over a workspace that is open and in use.
    #[test]
    fn a_panic_after_publish_is_not_an_open_failure() {
        let ready = WorkspaceReady::new();
        ready.record_panic("/w", || {
            ready.publish();
            panic!("gate registration failed");
        });
        assert!(ready.failure().is_none(), "{:?}", ready.failure());
        assert!(ready.wait(Duration::from_millis(10)));
    }

    #[test]
    fn an_opener_that_returns_records_nothing() {
        let ready = WorkspaceReady::new();
        ready.record_panic("/w", || {});
        assert!(ready.failure().is_none());
    }

    #[test]
    fn a_poisoned_lock_still_answers() {
        let ready = Arc::new(WorkspaceReady::new());
        let poisoner = Arc::clone(&ready);
        let _ = std::thread::spawn(move || {
            let _guard = poisoner.state.lock();
            panic!("poison the latch");
        })
        .join();
        ready.fail(failure("after the panic"));
        assert_eq!(ready.failure(), Some(failure("after the panic")));
        ready.publish();
        assert!(ready.wait(Duration::from_millis(10)));
    }
}

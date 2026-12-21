//! What the plugin thread is running right now, readable from another thread.
//!
//! A client that waits on the plugin thread has to tell a thread that is busy
//! from one that is stuck, and only the engine seam knows when plugin JS starts
//! and stops. [`TurnWatch`] is the one shared cell: the engine wrapper writes it
//! around every turn, the client reads it while it waits. It holds nothing but
//! which plugin, which kind of turn, when it began and how long it may take.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::limits::TurnKind;

/// The turn that is running.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunningTurn {
    /// `"{name} ({id})"`, ready for a message.
    pub plugin: String,
    /// What kind of turn it is.
    pub kind: TurnKind,
    /// When its clock started.
    pub started: Instant,
    /// How long it may take before the host stops it.
    pub budget: Duration,
}

#[derive(Default)]
struct State {
    running: Option<RunningTurn>,
    /// When a turn last ended: the thread is making progress while this moves.
    last_end: Option<Instant>,
}

/// Shared view of the turn in progress. Cloning shares the cell.
#[derive(Clone, Default)]
pub struct TurnWatch(Arc<Mutex<State>>);

impl TurnWatch {
    /// A watch with nothing running.
    pub fn new() -> Self {
        Self::default()
    }

    // A poisoned lock only means a reader panicked mid-copy of plain data.
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A turn of `plugin` starts now.
    pub fn begin(&self, plugin: &str, kind: TurnKind, budget: Duration) {
        self.state().running = Some(RunningTurn {
            plugin: plugin.to_string(),
            kind,
            started: Instant::now(),
            budget,
        });
    }

    /// The running turn is over, however it ended.
    pub fn end(&self) {
        let mut s = self.state();
        s.running = None;
        s.last_end = Some(Instant::now());
    }

    /// The turn running now, if any.
    pub fn running(&self) -> Option<RunningTurn> {
        self.state().running.clone()
    }

    /// When the last turn ended, if one has.
    pub fn last_end(&self) -> Option<Instant> {
        self.state().last_end
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turn_is_visible_while_it_runs_and_gone_after() {
        let w = TurnWatch::new();
        assert_eq!(w.running(), None);
        assert_eq!(w.last_end(), None);

        w.begin(
            "Todoist (run.avelino.todoist)",
            TurnKind::Command,
            Duration::MAX,
        );
        let r = w.running().expect("running");
        assert_eq!(r.plugin, "Todoist (run.avelino.todoist)");
        assert_eq!(r.kind, TurnKind::Command);

        w.end();
        assert_eq!(w.running(), None);
        assert!(w.last_end().is_some());
    }

    #[test]
    fn a_clone_sees_what_the_original_writes() {
        let w = TurnWatch::new();
        let seen_by_reader = w.clone();
        w.begin("p", TurnKind::Hook, Duration::from_secs(1));
        assert!(seen_by_reader.running().is_some());
    }
}

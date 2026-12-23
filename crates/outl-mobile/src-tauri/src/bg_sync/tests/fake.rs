//! The transport every host test drives: each answer is under the test's
//! control.

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::outcome;
use super::*;

/// What the fake transport is doing. Public to the test modules only.
#[derive(Default)]
pub(super) struct FakeState {
    pub(super) running: AtomicBool,
    pub(super) requests: AtomicU64,
    pub(super) completed: AtomicU64,
    pub(super) inbound: AtomicUsize,
    pub(super) received: AtomicU64,
    pub(super) sent: AtomicU64,
    pub(super) peers: AtomicUsize,
    /// A forced pass is accepted and never drains.
    pub(super) stalled: AtomicBool,
    /// `sync_now_seq` answers `0` even while running.
    pub(super) unqueueable: AtomicBool,
    /// Every probe panics.
    pub(super) panics: AtomicBool,
    /// A pass completes without reaching any peer (every dial failed).
    pub(super) reaches_nobody: AtomicBool,
    /// Outbound dials on the wire.
    pub(super) dials: outcome::Dials,
    /// Calls to `resume_network`.
    pub(super) resumes: AtomicUsize,
}

#[derive(Clone, Default)]
pub(super) struct Fake(pub(super) Arc<FakeState>);

impl BgTransport for Fake {
    fn is_running(&self) -> bool {
        if self.0.panics.load(Ordering::SeqCst) {
            panic!("the fake transport blew up");
        }
        self.0.running.load(Ordering::SeqCst)
    }

    /// A pass drains ~20 ms after it is accepted, moving 12 ops from one peer.
    fn sync_now_seq(&self) -> u64 {
        let state = &self.0;
        if !state.running.load(Ordering::SeqCst) || state.unqueueable.load(Ordering::SeqCst) {
            return 0;
        }
        let seq = state.requests.fetch_add(1, Ordering::SeqCst) + 1;
        if !state.stalled.load(Ordering::SeqCst) {
            let state = Arc::clone(state);
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(20));
                if !state.reaches_nobody.load(Ordering::SeqCst) {
                    state.received.fetch_add(12, Ordering::SeqCst);
                    state.peers.store(1, Ordering::SeqCst);
                }
                state.completed.fetch_max(seq, Ordering::SeqCst);
            });
        }
        seq
    }

    fn completed_sync_passes(&self) -> u64 {
        self.0.completed.load(Ordering::SeqCst)
    }

    fn inbound_serves(&self) -> usize {
        self.0.inbound.load(Ordering::SeqCst)
    }

    fn traffic(&self) -> TrafficSnapshot {
        TrafficSnapshot {
            ops_received: self.0.received.load(Ordering::SeqCst),
            ops_sent: self.0.sent.load(Ordering::SeqCst),
        }
    }

    fn peers_reached_since(&self, _since: Instant) -> usize {
        self.0.peers.load(Ordering::SeqCst)
    }

    fn outbound_dial_mark(&self) -> u64 {
        self.0.dials.mark()
    }

    fn outbound_dials_begun_by(&self, mark: u64) -> usize {
        self.0.dials.begun_by(mark)
    }

    fn resume_network(&self) -> bool {
        self.0.resumes.fetch_add(1, Ordering::SeqCst);
        if self.0.panics.load(Ordering::SeqCst) {
            panic!("the fake transport blew up");
        }
        self.0.running.load(Ordering::SeqCst)
    }
}

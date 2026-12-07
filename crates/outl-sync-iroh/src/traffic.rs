//! What the transport moved, and who it talked to, since it was built.
//!
//! A client that runs sync in a short OS-granted window (the iOS background
//! launch) has to say afterwards what the window achieved: how many peers
//! answered and how many ops crossed. Inferring that from sequence numbers
//! says a pass *finished*, never that anything happened, so the transport
//! counts it where it happens.
//!
//! **Observation only.** Every method is one atomic add or one short mutex
//! over a map keyed by peer, so recording can neither fail an exchange nor
//! change its timing, and the map is bounded by the peer list. Nothing here is
//! sync state: it lives in memory, restarts at zero with the transport and is
//! never persisted, so it is not a surface for root `CLAUDE.md` invariant 7.
//!
//! **Who writes it.** Exactly two places, one per role.
//! `engine_sync::delta_sync` records what our outbound exchange moved and
//! `engine_serve::SyncProtocolHandler` what an inbound one did, each only for
//! an exchange that completed. Nothing else writes, so an op is counted once
//! per direction of one exchange.
//! The one exception is [`SyncTraffic::begin_outbound`], which `delta_sync`
//! also calls, and which tracks dials *running* rather than exchanges done.
//! **Who reads it.** `IrohSyncTransport::traffic` and
//! `IrohSyncTransport::peers_reached_since`, from any thread.
//! **How a test gets its own copy.** Every `SyncTraffic` is built per
//! transport (or per `test_support` window), never a process global.

use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

use iroh::EndpointId;

/// Cumulative op counts since the transport was built.
///
/// `ops_received` counts ops that landed in our log (after the ingest's
/// dedup), so a gap window a peer resends never inflates it. `ops_sent` counts
/// the ops in a push the peer confirmed, or in a response whose exchange
/// completed; the sender cannot know which of them the peer already held.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TrafficSnapshot {
    /// Ops received from peers and written to our op log.
    pub ops_received: u64,
    /// Ops sent to peers in exchanges that completed.
    pub ops_sent: u64,
}

/// The counters behind [`TrafficSnapshot`], plus when each peer last completed
/// an exchange with us.
#[derive(Debug, Default)]
pub(crate) struct SyncTraffic {
    ops_received: AtomicU64,
    ops_sent: AtomicU64,
    /// Last completed exchange per peer, either role.
    last_exchange: Mutex<HashMap<EndpointId, Instant>>,
    /// Outbound `delta_sync` dials, by id.
    outbound: Mutex<OutboundDials>,
}

/// The ledger behind [`SyncTraffic::begin_outbound`]. One lock covers both
/// fields, so a mark can never name an id that is not in `running` yet.
#[derive(Debug, Default)]
struct OutboundDials {
    /// Ids handed out so far; the next dial gets `begun + 1`.
    begun: u64,
    /// Ids of the dials on the wire right now.
    running: BTreeSet<u64>,
}

/// RAII mark for one outbound dial, so an early return, an error or a
/// cancelled task never leaves its id in the ledger.
pub(crate) struct OutboundDialGuard<'a> {
    traffic: &'a SyncTraffic,
    id: u64,
}

impl Drop for OutboundDialGuard<'_> {
    fn drop(&mut self) {
        // `Drop` must not panic, so a poisoned ledger is used as it is.
        self.traffic
            .outbound
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .running
            .remove(&self.id);
    }
}

impl SyncTraffic {
    /// `n` ops from a peer landed in our log.
    pub(crate) fn record_received(&self, n: usize) {
        if n > 0 {
            self.ops_received.fetch_add(n as u64, Ordering::Release);
        }
    }

    /// `n` ops went to a peer in an exchange that completed.
    pub(crate) fn record_sent(&self, n: usize) {
        if n > 0 {
            self.ops_sent.fetch_add(n as u64, Ordering::Release);
        }
    }

    /// An exchange with `peer` completed just now.
    pub(crate) fn record_exchange(&self, peer: EndpointId) {
        self.record_exchange_at(peer, Instant::now());
    }

    /// [`Self::record_exchange`] with the instant spelled out, so a test can
    /// put an exchange exactly on the boundary of a window.
    pub(crate) fn record_exchange_at(&self, peer: EndpointId, at: Instant) {
        if let Ok(mut map) = self.last_exchange.lock() {
            map.insert(peer, at);
        }
    }

    /// How many distinct peers completed an exchange at or after `since`.
    ///
    /// A poisoned map answers `0`: this is read from the mobile background
    /// path, where a panic would cross the FFI boundary, and "nobody was
    /// reached" is the honest answer when the record is unreadable.
    pub(crate) fn peers_reached_since(&self, since: Instant) -> usize {
        match self.last_exchange.lock() {
            Ok(map) => map.values().filter(|&&at| at >= since).count(),
            Err(_) => 0,
        }
    }

    /// Mark one outbound dial as running until the guard drops.
    pub(crate) fn begin_outbound(&self) -> OutboundDialGuard<'_> {
        let mut dials = self.outbound.lock().unwrap_or_else(PoisonError::into_inner);
        dials.begun += 1;
        let id = dials.begun;
        dials.running.insert(id);
        OutboundDialGuard { traffic: self, id }
    }

    /// The id of the last dial begun, from any path (boot, catch-up, gossip,
    /// pairing, forced pass). A reader takes it at the moment it needs and
    /// later asks [`Self::outbound_dials_begun_by`] about that moment only.
    pub(crate) fn outbound_dial_mark(&self) -> u64 {
        self.outbound
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .begun
    }

    /// Dials begun at or before `mark` that are still running.
    ///
    /// A dial begun after the mark is never counted, so a peer re-dialed every
    /// few seconds cannot keep this above zero. Only a reader deciding "nobody
    /// was reached" may use it, to hold that verdict back while a dial it
    /// inherited is still on the wire.
    pub(crate) fn outbound_dials_begun_by(&self, mark: u64) -> usize {
        self.outbound
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .running
            .range(..=mark)
            .count()
    }

    /// The counters as of now.
    pub(crate) fn snapshot(&self) -> TrafficSnapshot {
        TrafficSnapshot {
            ops_received: self.ops_received.load(Ordering::Acquire),
            ops_sent: self.ops_sent.load(Ordering::Acquire),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn peer() -> EndpointId {
        iroh::SecretKey::generate().public()
    }

    #[test]
    fn a_fresh_record_reads_zero() {
        let traffic = SyncTraffic::default();
        assert_eq!(traffic.snapshot(), TrafficSnapshot::default());
        assert_eq!(traffic.peers_reached_since(Instant::now()), 0);
    }

    #[test]
    fn the_counters_accumulate_and_stay_apart() {
        let traffic = SyncTraffic::default();
        traffic.record_received(3);
        traffic.record_received(4);
        traffic.record_sent(5);
        assert_eq!(
            traffic.snapshot(),
            TrafficSnapshot {
                ops_received: 7,
                ops_sent: 5
            }
        );
    }

    #[test]
    fn recording_nothing_changes_nothing() {
        let traffic = SyncTraffic::default();
        traffic.record_received(0);
        traffic.record_sent(0);
        assert_eq!(traffic.snapshot(), TrafficSnapshot::default());
    }

    /// `since` is inclusive: an exchange stamped exactly at the window's start
    /// is inside it, one tick earlier is not.
    #[test]
    fn the_window_boundary_is_inclusive() {
        let traffic = SyncTraffic::default();
        // Anchored in the future so the instants below it never subtract past
        // the clock's origin, which `Instant` treats as a panic on some hosts.
        let since = Instant::now() + Duration::from_secs(60);
        let (on_the_edge, just_before, after) = (peer(), peer(), peer());
        traffic.record_exchange_at(on_the_edge, since);
        traffic.record_exchange_at(just_before, since - Duration::from_millis(1));
        traffic.record_exchange_at(after, since + Duration::from_millis(1));

        assert_eq!(traffic.peers_reached_since(since), 2);
        assert_eq!(
            traffic.peers_reached_since(since + Duration::from_millis(1)),
            1
        );
        assert_eq!(
            traffic.peers_reached_since(since + Duration::from_millis(2)),
            0
        );
        assert_eq!(
            traffic.peers_reached_since(since - Duration::from_millis(2)),
            3
        );
    }

    /// The count is of peers, not of exchanges: a peer that syncs every few
    /// seconds is one peer reached, and only its latest exchange is kept.
    #[test]
    fn a_peer_counts_once_however_often_it_syncs() {
        let traffic = SyncTraffic::default();
        let since = Instant::now();
        let chatty = peer();
        for _ in 0..5 {
            traffic.record_exchange(chatty);
        }
        assert_eq!(traffic.peers_reached_since(since), 1);

        // A later exchange moves the peer's stamp forward, so a window that
        // opens after the first one still sees it.
        let later = Instant::now() + Duration::from_millis(5);
        traffic.record_exchange_at(chatty, later);
        assert_eq!(traffic.peers_reached_since(later), 1);
    }

    #[test]
    fn a_poisoned_record_answers_zero_instead_of_panicking() {
        let traffic = std::sync::Arc::new(SyncTraffic::default());
        let since = Instant::now();
        traffic.record_exchange(peer());
        assert_eq!(traffic.peers_reached_since(since), 1, "readable before");
        let t = traffic.clone();
        let _ = std::thread::spawn(move || {
            let _held = t.last_exchange.lock().expect("lock");
            panic!("poison the map");
        })
        .join();

        assert_eq!(traffic.peers_reached_since(since), 0);
        // Recording into a poisoned map is a silent no-op, never a panic.
        traffic.record_exchange(peer());
        traffic.record_sent(1);
        assert_eq!(traffic.snapshot().ops_sent, 1);
    }

    #[test]
    fn an_outbound_dial_counts_while_it_runs_and_stacks() {
        let traffic = SyncTraffic::default();
        assert_eq!(
            traffic.outbound_dials_begun_by(traffic.outbound_dial_mark()),
            0
        );

        let first = traffic.begin_outbound();
        let second = traffic.begin_outbound();
        let mark = traffic.outbound_dial_mark();
        assert_eq!(traffic.outbound_dials_begun_by(mark), 2);
        drop(first);
        assert_eq!(traffic.outbound_dials_begun_by(mark), 1);
        drop(second);
        assert_eq!(traffic.outbound_dials_begun_by(mark), 0);
    }

    /// The point of the mark: a redial that starts after the reader looked is
    /// not something the reader waits for.
    #[test]
    fn a_dial_begun_after_the_mark_is_not_counted() {
        let traffic = SyncTraffic::default();
        let before = traffic.begin_outbound();
        let mark = traffic.outbound_dial_mark();
        let after = traffic.begin_outbound();

        assert_eq!(traffic.outbound_dials_begun_by(mark), 1);
        drop(before);
        assert_eq!(
            traffic.outbound_dials_begun_by(mark),
            0,
            "only `after` runs"
        );
        drop(after);
    }

    /// `delta_sync` has many `?` returns after the guard is taken, and a dial
    /// whose task is cancelled never reaches any of them. An id stuck in the
    /// ledger would hold every "nobody was reached" verdict to its full budget.
    #[test]
    fn a_failed_dial_gives_its_count_back() {
        fn dial(traffic: &SyncTraffic) -> Result<(), &'static str> {
            let _running = traffic.begin_outbound();
            Err("connect failed")?;
            Ok(())
        }
        let traffic = SyncTraffic::default();
        assert!(dial(&traffic).is_err());
        assert_eq!(
            traffic.outbound_dials_begun_by(traffic.outbound_dial_mark()),
            0
        );

        let dropped_mid_await = traffic.begin_outbound();
        let mark = traffic.outbound_dial_mark();
        assert_eq!(traffic.outbound_dials_begun_by(mark), 1);
        drop(dropped_mid_await);
        assert_eq!(traffic.outbound_dials_begun_by(mark), 0);
    }
}

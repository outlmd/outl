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
//! also calls, and which counts dials *running* rather than exchanges done.
//! **Who reads it.** `IrohSyncTransport::traffic` and
//! `IrohSyncTransport::peers_reached_since`, from any thread.
//! **How a test gets its own copy.** Every `SyncTraffic` is built per
//! transport (or per `test_support` window), never a process global.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;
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
    /// Outbound `delta_sync` dials running right now.
    outbound: AtomicUsize,
}

/// RAII mark for one outbound dial, so an early return, an error or a
/// cancelled task never leaves [`SyncTraffic::outbound_in_flight`] above zero.
pub(crate) struct OutboundDialGuard<'a> {
    traffic: &'a SyncTraffic,
}

impl Drop for OutboundDialGuard<'_> {
    fn drop(&mut self) {
        self.traffic.outbound.fetch_sub(1, Ordering::AcqRel);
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
        self.outbound.fetch_add(1, Ordering::AcqRel);
        OutboundDialGuard { traffic: self }
    }

    /// Outbound dials running right now, from any path (boot, catch-up,
    /// gossip, pairing, forced pass).
    ///
    /// Only a reader deciding "nobody was reached" may use this, to hold that
    /// verdict back while a dial is still on the wire. It never says a device
    /// is settled: an unreachable peer is re-dialed every few seconds, so this
    /// is rarely zero on a device that is worse off.
    pub(crate) fn outbound_in_flight(&self) -> usize {
        self.outbound.load(Ordering::Acquire)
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
        assert_eq!(traffic.outbound_in_flight(), 0);

        let first = traffic.begin_outbound();
        let second = traffic.begin_outbound();
        assert_eq!(traffic.outbound_in_flight(), 2);
        drop(first);
        assert_eq!(traffic.outbound_in_flight(), 1);
        drop(second);
        assert_eq!(traffic.outbound_in_flight(), 0);
    }

    /// `delta_sync` has many `?` returns after the guard is taken, and a dial
    /// whose task is cancelled never reaches any of them. A count stuck above
    /// zero would hold every "nobody was reached" verdict to its full budget.
    #[test]
    fn a_failed_dial_gives_its_count_back() {
        fn dial(traffic: &SyncTraffic) -> Result<(), &'static str> {
            let _running = traffic.begin_outbound();
            Err("connect failed")?;
            Ok(())
        }
        let traffic = SyncTraffic::default();
        assert!(dial(&traffic).is_err());
        assert_eq!(traffic.outbound_in_flight(), 0);

        let dropped_mid_await = traffic.begin_outbound();
        assert_eq!(traffic.outbound_in_flight(), 1);
        drop(dropped_mid_await);
        assert_eq!(traffic.outbound_in_flight(), 0);
    }
}

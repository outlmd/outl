//! What a client can read off an [`IrohSyncTransport`] without driving it.
//!
//! Split from `engine.rs`, which owns boot orchestration and is frozen by the
//! file-size ratchet. Everything here reads a field the transport already
//! shares with the runtime, so none of it dials, binds or touches the disk:
//!
//! - **Is it up?** [`IrohSyncTransport::is_running`].
//! - **Did my forced pass finish, and is the device settled?**
//!   [`IrohSyncTransport::sync_now_seq`] paired with
//!   [`IrohSyncTransport::completed_sync_passes`], then
//!   [`IrohSyncTransport::inbound_serves`].
//! - **What did it achieve?** [`IrohSyncTransport::traffic`] and
//!   [`IrohSyncTransport::peers_reached_since`], for a background window that
//!   has to report how many peers answered and how many ops crossed.
//!
//! Every method is reachable from the mobile background FFI, where an unwind
//! across the C ABI / JNI boundary aborts the app, so none may panic: a
//! poisoned lock reads as "down" or "nothing", never as a panic.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Instant;

use tokio::sync::mpsc::UnboundedSender;
use tracing::warn;

use crate::engine::IrohSyncTransport;
use crate::traffic::TrafficSnapshot;

/// Enqueue one forced pass and return its sequence number, `0` when the
/// runtime is down. Shared by [`IrohSyncTransport::sync_now_seq`] and the
/// resume recovery, which holds the channel but no transport.
pub(crate) fn enqueue_forced_pass(
    sync_now_tx: &Mutex<Option<UnboundedSender<()>>>,
    sync_requests: &AtomicU64,
) -> u64 {
    // The lock is held across BOTH the numbering and the send, and that is
    // the point, not just to reach `tx`.
    //
    // The drain assigns pass N to the Nth message it receives, so a
    // sequence number only means anything if numbering order and enqueue
    // order are the same. Number outside the lock and two concurrent
    // callers can take seq 1 and 2 and then send in the other order; the
    // holder of seq 2 sent first, so its request completes as pass 1,
    // while it waits for pass 2, which belongs to somebody else's
    // request. That caller stops waiting before its own pass runs, which
    // is precisely the defect this whole mechanism exists to close, just
    // through a narrower window. And the window is not as narrow as it
    // looks: the caller that most needs this is a phone being suspended,
    // and the OS can freeze it between the two statements.
    //
    // A poisoned mutex is treated as "runtime down" (return 0), never a
    // panic: this method is transitively reachable from the mobile
    // background FFI (`bg_sync::drive_sync`), where an unwind across the
    // C ABI / JNI boundary aborts the app. Poison means a thread already
    // panicked mid-send, so the honest answer is the same one a torn-down
    // runtime gives.
    let Ok(guard) = sync_now_tx.lock() else {
        warn!("sync_now mutex poisoned; reporting runtime down (seq 0)");
        return 0;
    };
    let Some(tx) = guard.as_ref() else {
        return 0;
    };
    let seq = sync_requests.fetch_add(1, Ordering::AcqRel) + 1;
    if tx.send(()).is_err() {
        // Receiver gone: the runtime is tearing down and this request will
        // never be drained, so there is no pass to wait for.
        return 0;
    }
    seq
}

impl IrohSyncTransport {
    /// Is the iroh runtime up and serving?
    ///
    /// `true` once the endpoint is bound and the router is accepting, which is
    /// after [`outl_actions::SyncTransport::start`] returns and takes the
    /// thread a moment; `false` before `start()`, after a failed bind, while a
    /// resume rebuilds the endpoint, and as soon as shutdown begins. A
    /// poisoned lock reads `false`.
    ///
    /// It is the question a cold launch has to ask directly rather than infer
    /// from sequence numbers: [`Self::sync_now_seq`] returns `0` for "runtime
    /// down", but it also *enqueues* a pass when it does not, which is the
    /// wrong way to find out.
    ///
    /// **While this reads `true`, [`Self::sync_now_seq`] does not return `0`.**
    /// The sync-now channel is installed inside `start()`, before the thread
    /// that publishes readiness is even spawned, and teardown withdraws
    /// readiness before it stops the task that drains the channel. A caller may
    /// therefore wait for `is_running()` and then treat a `0` from
    /// `sync_now_seq()` as a real failure. The converse does not hold: right
    /// after shutdown begins this reads `false` while a send can still succeed.
    pub fn is_running(&self) -> bool {
        self.pairing_hub
            .lock()
            .map(|hub| hub.is_some())
            .unwrap_or(false)
    }

    /// How many forced sync passes have **completed** since the transport was
    /// created.
    ///
    /// A pass is one drained `sync_now` request: `force_sync_all` dialed every
    /// peer currently in `peers.json` and every dial either succeeded or
    /// failed (the dial *cycle* finished, which does not promise each peer was
    /// reachable). Callers that need "my forced sync landed" snapshot this
    /// before calling [`outl_actions::SyncTransport::sync_now`] and poll until
    /// the value advances; any pass completing after the snapshot implies a
    /// full dial cycle ran after the request. Monotonic; `0` before the first
    /// pass.
    pub fn completed_sync_passes(&self) -> u64 {
        self.sync_passes.load(Ordering::Acquire)
    }

    /// Like [`outl_actions::SyncTransport::sync_now`], but returns the
    /// **sequence number** of the request it enqueued, so the caller can wait
    /// for *its own* pass.
    ///
    /// Request *n* has completed once [`Self::completed_sync_passes`] reaches
    /// `n`: the drain is a FIFO channel that bumps the completed counter
    /// exactly once per drained request. Returns `0` when the runtime is down
    /// (nothing was enqueued, so nothing will ever complete), so a caller must
    /// treat `0` as "do not wait".
    ///
    /// Poll [`Self::inbound_serves`] down to zero as well before concluding
    /// the device is settled: a pass waits for a dial already running to a
    /// peer, but says nothing about a peer that is mid-push into us.
    pub fn sync_now_seq(&self) -> u64 {
        enqueue_forced_pass(&self.sync_now_tx, &self.sync_requests)
    }

    /// Inbound exchanges being served right now.
    ///
    /// This is the half a background window must actually wait on, and the
    /// two must not be conflated in that predicate. A dial to an unreachable
    /// peer costs `DIRECT_CONNECT_TIMEOUT` + `RELAY_CONNECT_TIMEOUT` (15s)
    /// while the catch-up loop starts another every `CATCH_UP_INTERVAL` (8s),
    /// so with one peer offline the outbound set is **never** empty, and a
    /// waiter on it can never finish. Observed on
    /// device as `window elapsed before pass #107 settled`: the flush burned
    /// its full 20s cap on a condition that could not become true, which iOS
    /// answers by granting fewer windows later.
    ///
    /// Waiting on our own dials was never the point anyway. They are covered
    /// by `completed_sync_passes() >= seq`, and one hung on a dead peer will
    /// not land inside any window. An inbound push is different: it is
    /// somebody else's ops arriving, seconds from a durable-ingest
    /// confirmation, and suspending there is the exchange this mechanism
    /// exists to protect.
    pub fn inbound_serves(&self) -> usize {
        self.inbound_serves.load(Ordering::Acquire)
    }

    /// Ops moved since this transport object was built, in both roles.
    ///
    /// Cumulative and never reset: a window's own traffic is the difference
    /// between two snapshots. `ops_received` is ops that landed in our log;
    /// `ops_sent` is ops in an exchange that completed (for our own dial, the
    /// peer's durable-ingest confirmation, never just a finished write). An
    /// exchange that broke part-way counts what had already landed on our
    /// side and nothing it merely tried to send.
    pub fn traffic(&self) -> TrafficSnapshot {
        self.traffic.snapshot()
    }

    /// The id of the last outbound dial begun, whichever path started it.
    /// Take it when a pass settles and hand it to
    /// [`Self::outbound_dials_begun_by`].
    pub fn outbound_dial_mark(&self) -> u64 {
        self.traffic.outbound_dial_mark()
    }

    /// Outbound dials begun at or before `mark` that are still running.
    ///
    /// **This may only postpone a verdict of "nobody was reached"; it never
    /// decides that the device is settled, and it only counts the dials begun
    /// by a mark the caller took when its pass settled.** A dial begun after
    /// that is a catch-up redial or gossip to a peer the pass just failed, and
    /// waiting for it is the mistake [`Self::inbound_serves`] explains: an
    /// unreachable peer costs 15s per dial and is re-dialed every 8s, so the
    /// total is not zero when the device is worst off. Pair it with a deadline
    /// and with [`Self::peers_reached_since`], and stop at whichever comes
    /// first.
    pub fn outbound_dials_begun_by(&self, mark: u64) -> usize {
        self.traffic.outbound_dials_begun_by(mark)
    }

    /// How many distinct peers completed an exchange at or after `since`.
    ///
    /// Either role counts: our outbound sync, or an inbound serve of a peer
    /// that dialed us (a phone behind carrier NAT is reached only that way).
    /// A peer is one however many times it syncs, and an exchange that did not
    /// complete, or a dialer `authz` refused, is not a peer reached. Take
    /// `since` before the window opens and ask again when it closes.
    pub fn peers_reached_since(&self, since: Instant) -> usize {
        self.traffic.peers_reached_since(since)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::IrohIdentity;
    use crate::peers::PeersStore;

    fn unstarted() -> (IrohSyncTransport, tempfile::TempDir) {
        let dir = tempfile::tempdir().expect("tempdir");
        let identity =
            IrohIdentity::load_or_generate(&dir.path().join("identity.key")).expect("identity");
        let peers = PeersStore::load_or_default(&dir.path().join("peers.json")).expect("peers");
        (IrohSyncTransport::new(identity, peers, None), dir)
    }

    #[test]
    fn is_running_is_false_before_start() {
        let (transport, _dir) = unstarted();
        assert!(!transport.is_running());
        // The runtime-down answer `is_running` stands in for, so a caller that
        // checks the other one first learns the same thing.
        assert_eq!(transport.sync_now_seq(), 0);
    }

    #[test]
    fn a_poisoned_hub_lock_reads_as_not_running() {
        let (transport, _dir) = unstarted();
        let hub = transport.pairing_hub.clone();
        let _ = std::thread::spawn(move || {
            let _held = hub.lock().expect("lock");
            panic!("poison the pairing hub slot");
        })
        .join();
        assert!(!transport.is_running());
    }

    #[test]
    fn a_new_transport_has_moved_nothing() {
        let (transport, _dir) = unstarted();
        assert_eq!(transport.traffic(), TrafficSnapshot::default());
        assert_eq!(transport.peers_reached_since(Instant::now()), 0);
    }

    /// The observation methods read the one `SyncTraffic` the runtime is
    /// handed, not a copy: a clone of the transport sees what the original's
    /// runtime records.
    #[test]
    fn a_cloned_transport_shares_the_same_traffic() {
        let (transport, _dir) = unstarted();
        let clone = transport.clone();
        let since = Instant::now();
        transport.traffic.record_received(2);
        transport.traffic.record_sent(3);
        transport
            .traffic
            .record_exchange(iroh::SecretKey::generate().public());
        assert_eq!(
            clone.traffic(),
            TrafficSnapshot {
                ops_received: 2,
                ops_sent: 3
            }
        );
        assert_eq!(clone.peers_reached_since(since), 1);
    }
}

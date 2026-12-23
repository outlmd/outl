//! Bringing the transport back after the host was suspended or its network
//! changed.
//!
//! A suspended process keeps pooled connections that QUIC still calls usable
//! and a relay link that may be gone, and iroh does not notice either on iOS.
//! [`IrohSyncTransport::resume_network`] is how the client says "we are back".
//! The session loop (`crate::engine_run`) debounces those calls and runs
//! [`recover`], or replaces the whole endpoint when it died underneath.

use std::time::Duration;

use iroh::protocol::Router;
use tokio::sync::mpsc::UnboundedReceiver;
use tracing::{info, warn};

use crate::coordination::{acquire_or_join_in_flight, InFlight, InFlightPeers};
use crate::engine::IrohSyncTransport;
use crate::engine_observe::enqueue_forced_pass;
use crate::engine_run::{RunContext, Session};

/// Quiet window that folds a burst of resume calls into one recovery. It
/// trails the first call: the foreground event can arrive before the network
/// is back, and the path event that follows is the one that matters.
const RESUME_DEBOUNCE: Duration = Duration::from_millis(500);
/// Past this, iroh's socket actor is taken to be stuck.
const NETWORK_CHANGE_TIMEOUT: Duration = Duration::from_secs(5);
/// How long the forced pass waits for the exchanges the close broke to end.
const EXCHANGE_END_TIMEOUT: Duration = Duration::from_secs(2);

/// What [`recover`] concluded about the session.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Recovery {
    /// The endpoint is alive and was told to re-check its network.
    Recovered,
    /// The endpoint cannot be used anymore.
    Rebuild,
}

impl IrohSyncTransport {
    /// The host came back from suspension, or its network changed.
    ///
    /// Drops every pooled connection, has iroh re-check its relay link and
    /// paths, rebuilds the endpoint if it died, and runs one forced sync pass.
    /// Calls close together are folded into one recovery.
    ///
    /// Safe from any thread and never blocks: it only signals the runtime.
    /// Returns `false` when there is no runtime to signal (never started, or
    /// shut down). It is reachable from the mobile FFI, so it never panics.
    pub fn resume_network(&self) -> bool {
        self.resume_tx
            .lock()
            .is_ok_and(|tx| tx.as_ref().is_some_and(|tx| tx.send(()).is_ok()))
    }
}

/// Wait for the next resume request and absorb the ones that follow it within
/// [`RESUME_DEBOUNCE`]. `false` once no request can arrive anymore.
pub(crate) async fn next_resume(rx: &mut UnboundedReceiver<()>) -> bool {
    if rx.recv().await.is_none() {
        return false;
    }
    tokio::time::sleep(RESUME_DEBOUNCE).await;
    while rx.try_recv().is_ok() {}
    true
}

/// Make a live session dial from a clean slate.
pub(crate) async fn recover(ctx: &RunContext, session: &Session) -> Recovery {
    if endpoint_is_dead(&session.endpoint, &session.router).await {
        warn!("resume: the endpoint is closed, rebuilding it");
        return Recovery::Rebuild;
    }
    // Never reuse a connection that lived through a suspension. Closing, not
    // just forgetting, is what ends an exchange stuck on one.
    let closed = session.conns.close_all(b"network resumed");
    info!(
        "resume: closed {} pooled connections, re-checking the network",
        closed.len()
    );
    let notified = tokio::time::timeout(NETWORK_CHANGE_TIMEOUT, session.endpoint.network_change());
    if notified.await.is_err() {
        warn!("resume: the endpoint did not take the network change, rebuilding it");
        return Recovery::Rebuild;
    }
    // Otherwise the forced pass could join the dial just broken and finish
    // without redialing.
    wait_for_exchanges(&session.in_flight, closed).await;
    enqueue_forced_pass(&ctx.sync_now_tx, &ctx.sync_requests);
    Recovery::Recovered
}

/// Closed, or closing on its own. A dead QUIC driver ends the router's accept
/// loop, which closes the endpoint.
async fn endpoint_is_dead(endpoint: &iroh::Endpoint, router: &Router) -> bool {
    router.is_shutdown()
        || n0_future::future::poll_once(endpoint.closed())
            .await
            .is_some()
}

async fn wait_for_exchanges(in_flight: &InFlightPeers, peers: Vec<iroh::EndpointId>) {
    let ends = peers.into_iter().map(|peer| async move {
        if let Some(InFlight::Running(running)) = acquire_or_join_in_flight(in_flight, peer) {
            running.finished().await;
        }
    });
    let _ = tokio::time::timeout(EXCHANGE_END_TIMEOUT, n0_future::join_all(ends)).await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::IrohIdentity;
    use crate::peers::PeersStore;
    use outl_actions::SyncTransport;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Arc;

    fn unstarted() -> (IrohSyncTransport, tempfile::TempDir) {
        let dir = tempfile::tempdir().expect("tempdir");
        let identity =
            IrohIdentity::load_or_generate(&dir.path().join("identity.key")).expect("identity");
        let peers = PeersStore::load_or_default(&dir.path().join("peers.json")).expect("peers");
        (IrohSyncTransport::new(identity, peers, None), dir)
    }

    #[test]
    fn resume_on_a_transport_that_never_started_is_a_no_op() {
        let (transport, _dir) = unstarted();
        assert!(!transport.resume_network());
        assert_eq!(transport.sync_now_seq(), 0);
    }

    #[test]
    fn resume_after_shutdown_is_a_no_op() {
        let (transport, _dir) = unstarted();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<()>();
        *transport.resume_tx.lock().expect("lock") = Some(tx);
        assert!(transport.resume_network());

        transport.shutdown();

        assert!(!transport.resume_network());
        assert!(rx.try_recv().is_ok(), "only the call before shutdown");
        assert!(rx.try_recv().is_err());
    }

    #[tokio::test]
    async fn a_burst_is_one_recovery_and_a_later_call_is_another() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<()>();
        for _ in 0..5 {
            tx.send(()).expect("send");
        }
        assert!(next_resume(&mut rx).await);
        assert!(rx.try_recv().is_err(), "the burst was absorbed whole");

        tx.send(()).expect("send");
        assert!(next_resume(&mut rx).await);

        drop(tx);
        assert!(!next_resume(&mut rx).await);
    }

    /// A rebuild aborts the drain mid-pass. The request it took must still
    /// count, or every later waiter sits until its cap.
    #[tokio::test]
    async fn a_pass_aborted_by_a_rebuild_still_counts_as_completed() {
        let dir = tempfile::tempdir().expect("tempdir");
        let identity =
            IrohIdentity::load_or_generate(&dir.path().join("identity.key")).expect("identity");
        let endpoint = crate::test_support::bind_sync_endpoint(&identity)
            .await
            .expect("bind endpoint");
        let peer = iroh::SecretKey::generate().public();
        let peers_path = dir.path().join("peers.json");
        crate::test_support::authorize_peer(dir.path(), peer);
        std::fs::copy(crate::peers::workspace_peers_path(dir.path()), &peers_path).expect("copy");
        // Holding the peer's slot makes the pass join a dial that never ends.
        let in_flight = InFlightPeers::default();
        let _held = crate::coordination::try_acquire_in_flight(&in_flight, peer).expect("slot");

        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<()>();
        let passes = Arc::new(AtomicU64::new(0));
        let drain_passes = passes.clone();
        let conns = crate::peer_conn::PeerConnections::new(endpoint);
        let root = dir.path().to_path_buf();
        let drain = tokio::spawn(async move {
            crate::engine_catchup::drain_sync_now(
                &mut rx,
                conns,
                peers_path,
                root,
                Arc::new(std::sync::RwLock::new(outl_core::WorkspaceId::new())),
                outl_core::id::ActorId::new(),
                std::sync::mpsc::channel().0,
                Arc::default(),
                in_flight,
                drain_passes,
                Default::default(),
            )
            .await;
        });
        tx.send(()).expect("request");
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(
            passes.load(Ordering::Acquire),
            0,
            "the pass is still running"
        );

        drain.abort();
        let _ = drain.await;

        assert_eq!(passes.load(Ordering::Acquire), 1);
    }
}

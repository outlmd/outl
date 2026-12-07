//! A window onto what a transport counted, for tests.
//!
//! `SyncTraffic` is crate-private and both roles write to it: the initiator in
//! `delta_sync` once the peer confirms the push, the responder in the serve
//! handler once its exchange completes. A test asking "did this side count the
//! ops it moved" needs the counters that side holds, so each helper here hands
//! back (or takes) one [`TrafficWindow`] per simulated device.

use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::time::Instant;

use iroh::protocol::Router;
use outl_core::id::ActorId;
use outl_core::WorkspaceId;

use crate::engine::SyncProtocolHandler;
use crate::protocol::SYNC_ALPN;
use crate::traffic::{SyncTraffic, TrafficSnapshot};

use super::authorize_peer;

/// What one simulated device counted: ops moved and peers reached.
///
/// The same questions `IrohSyncTransport::traffic` and
/// `IrohSyncTransport::peers_reached_since` answer, over the same type.
#[derive(Clone, Default)]
pub struct TrafficWindow(Arc<SyncTraffic>);

impl TrafficWindow {
    /// Ops received and sent so far.
    pub fn snapshot(&self) -> TrafficSnapshot {
        self.0.snapshot()
    }

    /// Distinct peers that completed an exchange at or after `since`.
    pub fn peers_reached_since(&self, since: Instant) -> usize {
        self.0.peers_reached_since(since)
    }
}

/// The one place a test responder is assembled: the production
/// `SyncProtocolHandler` on a `Router`, recording into the given maps.
///
/// `authorized_peers` is seeded into `peers.json` first, as in
/// [`super::spawn_responder`].
#[allow(clippy::too_many_arguments)]
pub(super) fn responder_router(
    endpoint: iroh::Endpoint,
    workspace_root: PathBuf,
    workspace_id: WorkspaceId,
    actor: ActorId,
    peer_ready_tx: std::sync::mpsc::Sender<()>,
    authorized_peers: &[iroh::EndpointId],
    health: crate::health::PeerHealthMap,
    traffic: Arc<SyncTraffic>,
) -> Router {
    for peer in authorized_peers {
        authorize_peer(&workspace_root, *peer);
    }
    Router::builder(endpoint.clone())
        .accept(
            SYNC_ALPN,
            SyncProtocolHandler {
                workspace_root,
                workspace_id: Arc::new(RwLock::new(workspace_id)),
                actor,
                peer_ready_tx,
                // A fresh per-responder append guard: the test responder is the
                // only writer to its workspace, so a standalone lock is enough.
                append_lock: Arc::new(tokio::sync::Mutex::new(())),
                inbound_serves: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
                health,
                traffic,
                endpoint,
            },
        )
        .spawn()
}

/// [`super::spawn_responder`], plus a handle on the counters the responder
/// writes while it serves.
pub fn spawn_responder_with_traffic(
    endpoint: iroh::Endpoint,
    workspace_root: PathBuf,
    workspace_id: WorkspaceId,
    actor: ActorId,
    peer_ready_tx: std::sync::mpsc::Sender<()>,
    authorized_peers: &[iroh::EndpointId],
) -> (Router, TrafficWindow) {
    let traffic = TrafficWindow::default();
    let router = responder_router(
        endpoint,
        workspace_root,
        workspace_id,
        actor,
        peer_ready_tx,
        authorized_peers,
        crate::health::PeerHealthMap::default(),
        traffic.0.clone(),
    );
    (router, traffic)
}

/// Run the production `delta_sync` initiator, counting into `traffic` exactly
/// as the transport's own catch-up / gossip / force-sync dials do.
pub async fn run_delta_sync_tracking_traffic(
    traffic: &TrafficWindow,
    endpoint: &iroh::Endpoint,
    peer: impl Into<iroh::EndpointAddr>,
    workspace_root: &std::path::Path,
    workspace_id: &WorkspaceId,
    actor: ActorId,
    peer_ready_tx: std::sync::mpsc::Sender<()>,
) -> anyhow::Result<()> {
    super::drive_delta_sync(
        &crate::peer_conn::PeerConnections::with_recorders(
            endpoint.clone(),
            crate::health::PeerHealthMap::default(),
            traffic.0.clone(),
        ),
        peer,
        workspace_root,
        workspace_id,
        actor,
        peer_ready_tx,
        crate::progress::ProgressSink::default(),
    )
    .await
}

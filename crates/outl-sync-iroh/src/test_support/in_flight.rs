//! The in-flight set a test can hold a peer's dial slot in.
//!
//! The forced pass has to wait for a dial that is already running to a peer
//! instead of skipping it. Proving that over real QUIC needs a dial the test
//! controls the length of, which a real one is not, so the test takes the
//! slot itself and lets go when it chooses.

use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use outl_core::id::ActorId;
use outl_core::WorkspaceId;

use crate::coordination::{try_acquire_in_flight, InFlightGuard, InFlightPeers};
use crate::peers::workspace_peers_path;

/// The per-peer in-flight set a transport shares between its dial paths.
#[derive(Clone, Default)]
pub struct InFlightSet(InFlightPeers);

/// A dial that is "running" until this is dropped. Holding it is what a boot,
/// catch-up or gossip dial does to a peer's slot.
pub struct HeldDial(#[allow(dead_code)] InFlightGuard);

impl InFlightSet {
    /// Take `peer`'s slot, or `None` when a dial already holds it.
    pub fn hold(&self, peer: iroh::EndpointId) -> Option<HeldDial> {
        try_acquire_in_flight(&self.0, peer).map(HeldDial)
    }
}

/// [`super::run_force_sync`] against a caller-supplied in-flight set, so a test
/// can start the pass while another dial holds a peer's slot.
pub async fn run_force_sync_with(
    endpoint: iroh::Endpoint,
    addrs: Vec<iroh::EndpointAddr>,
    workspace_root: PathBuf,
    workspace_id: WorkspaceId,
    actor: ActorId,
    peer_ready_tx: std::sync::mpsc::Sender<()>,
    in_flight: &InFlightSet,
) {
    let peers_path = workspace_peers_path(&workspace_root);
    crate::engine_force_sync::force_sync_addrs(
        &crate::peer_conn::PeerConnections::new(endpoint),
        addrs,
        &workspace_root,
        &Arc::new(RwLock::new(workspace_id)),
        actor,
        &peer_ready_tx,
        &Arc::new(tokio::sync::Mutex::new(())),
        &in_flight.0,
        &crate::progress::ProgressSink::default(),
        &|nid| crate::peer_label::peer_log_label(&peers_path, nid),
    )
    .await
}

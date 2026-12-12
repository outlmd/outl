//! The catch-up loop with a progress sink attached, so a test can count dials.
//!
//! A sibling of `mod.rs` because that file sits under the size ratchet.

use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use outl_core::id::ActorId;
use outl_core::WorkspaceId;

use crate::engine_catchup::run_catch_up;

/// [`super::run_catch_up_loop`] with a progress sink, so a test can count dials.
///
/// A refused dial emits exactly one [`outl_actions::SyncProgress::Failed`],
/// which is how `catch_up_backs_off_a_peer_that_refuses_us` counts how often
/// the loop asked a peer that already said no (issue #711).
#[allow(clippy::too_many_arguments)]
pub async fn run_catch_up_loop_reporting<F>(
    endpoint: iroh::Endpoint,
    period: Duration,
    resync_after: Duration,
    resolve_peers: F,
    workspace_root: PathBuf,
    workspace_id: WorkspaceId,
    actor: ActorId,
    peer_ready_tx: std::sync::mpsc::Sender<()>,
    progress_tx: std::sync::mpsc::Sender<outl_actions::SyncProgress>,
) where
    F: FnMut() -> Vec<iroh::EndpointAddr>,
{
    run_catch_up(
        crate::peer_conn::PeerConnections::new(endpoint.clone()),
        period,
        resync_after,
        resolve_peers,
        workspace_root,
        Arc::new(RwLock::new(workspace_id)),
        actor,
        peer_ready_tx,
        std::sync::Arc::new(tokio::sync::Mutex::new(())),
        None,
        None,
        crate::progress::ProgressSink::new(progress_tx),
        false,
    )
    .await
}

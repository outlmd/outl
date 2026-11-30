//! Drive the op-log ingest without the wire, for tests.
//!
//! The interesting inputs are the ones a well-behaved peer never produces (an
//! op forged under the LOCAL actor's id, a resend of our own log), and
//! driving them through a real QUIC exchange would mean writing a malicious
//! responder to say something the ingest is supposed to reject on its own.

use std::path::Path;

use anyhow::Result;
use outl_core::id::ActorId;

pub use crate::oplog_own::IngestOutcome;

/// The peer label the helpers below hand the ingest.
const TEST_PEER: &str = "test-peer";

/// Run the production op-log ingest directly, returning what it did.
///
/// This is the exact call both sync directions make once a peer's ops blob
/// has been read off the wire, minus the wire. `received` ops are handed to
/// the real dedup + append, so a test can assert what the ingest refuses:
/// `IngestOutcome::refused_own` counts distinct ops under `local_actor` whose
/// HLC the log does not hold, and `echoed_own` those it does.
pub async fn ingest_ops_outcome(
    workspace_root: &Path,
    local_actor: ActorId,
    received: &[outl_core::LogOp],
) -> Result<IngestOutcome> {
    let (tx, _rx) = std::sync::mpsc::channel::<()>();
    let append_lock = std::sync::Arc::new(tokio::sync::Mutex::new(()));
    let (outcome, _touched) = crate::oplog::ingest_received_ops(
        &workspace_root.join("ops"),
        local_actor,
        received,
        &tx,
        &append_lock,
        &TEST_PEER,
    )
    .await?;
    Ok(outcome)
}

/// Run the production op-log ingest directly, as [`ingest_ops_outcome`], and
/// return only how many ops were actually appended.
pub async fn ingest_ops(
    workspace_root: &Path,
    local_actor: ActorId,
    received: &[outl_core::LogOp],
) -> Result<usize> {
    let outcome = ingest_ops_outcome(workspace_root, local_actor, received).await?;
    Ok(outcome.applied)
}

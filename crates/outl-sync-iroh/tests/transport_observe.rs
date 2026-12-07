//! What a client can observe on a real, started `IrohSyncTransport`.
//!
//! The mobile background launch asks three things of it: is the runtime
//! actually up, did my pass get queued, and what did the window achieve. The
//! first two are about start and shutdown; the third is about `run_iroh`
//! handing the transport's own counters to both exchange roles, which the
//! loopback tests in `tests/traffic.rs` cannot see because they build their
//! own counters.

// `common` is shared by every integration test; this one uses a subset.
#[allow(dead_code)]
mod common;

use std::sync::mpsc;
use std::time::{Duration, Instant};

use outl_actions::SyncTransport;
use outl_core::id::ActorId;
use outl_sync_iroh::{workspace_peers_path, IrohIdentity, IrohSyncTransport, PeersStore};

use common::{seed_ops, wait_until, STEP_TIMEOUT};

fn transport_in(dir: &std::path::Path) -> IrohSyncTransport {
    let identity = IrohIdentity::load_or_generate(&dir.join("identity.key")).expect("identity");
    // The path the serve side's `authz` reads, so a pair made through this
    // transport is one the responder honours.
    let peers = PeersStore::load_or_default(&workspace_peers_path(dir)).expect("peers store");
    IrohSyncTransport::new(identity, peers, None)
}

/// Poll `cond` without blocking the runtime the transports' tests share.
async fn eventually(what: &str, mut cond: impl FnMut() -> bool) {
    let deadline = Instant::now() + STEP_TIMEOUT;
    while !cond() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// `is_running` is the readiness a caller waits on, so it has to mean what the
/// caller does next: once it reads `true`, `sync_now_seq` must not return the
/// "runtime down" `0`, and it must read `false` again once shutdown is done.
///
/// The ordering is what is pinned. The sync-now channel is installed by
/// `start()` itself, before the endpoint thread exists, so there is no moment
/// at which the transport claims to be up and refuses a request.
#[test]
fn is_running_follows_start_and_shutdown() {
    let dir = tempfile::tempdir().expect("tempdir");
    let transport = transport_in(dir.path());
    assert!(!transport.is_running(), "built, not started");

    let (ready_tx, _ready_rx) = mpsc::channel::<()>();
    transport.start(dir.path().to_path_buf(), ActorId::new(), ready_tx);
    assert!(
        wait_until(STEP_TIMEOUT, || transport.is_running()),
        "the runtime never came up"
    );

    let seq = transport.sync_now_seq();
    assert_ne!(
        seq, 0,
        "a transport that reads as running must accept a sync-now request"
    );
    assert!(
        wait_until(STEP_TIMEOUT, || transport.completed_sync_passes() >= seq),
        "the queued pass never completed"
    );

    transport.shutdown();
    assert!(
        wait_until(STEP_TIMEOUT, || !transport.is_running()),
        "shutdown never took the runtime down"
    );
    assert_eq!(
        transport.traffic(),
        outl_sync_iroh::TrafficSnapshot::default(),
        "no peers, so a pass moves nothing"
    );
}

/// Two real transports pair and sync: the transport's own counters carry what
/// the exchange moved, on both sides, and each side reached exactly one peer.
///
/// Assertions on the sending side are `>=` on purpose. A host that is also
/// dialed by the joiner can legitimately push the same ops in two overlapping
/// exchanges, and the receiver's dedup absorbs the second; what must be exact
/// is what *landed*, and that the peer count is distinct.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_started_transports_count_what_they_moved() {
    const OPS: u32 = 3;
    let host_dir = tempfile::tempdir().expect("host tempdir");
    let join_dir = tempfile::tempdir().expect("join tempdir");
    let (host_actor, join_actor) = (ActorId::new(), ActorId::new());
    seed_ops(host_dir.path(), host_actor, OPS);

    let host = transport_in(host_dir.path());
    let join = transport_in(join_dir.path());
    let (htx, _hrx) = mpsc::channel::<()>();
    let (jtx, _jrx) = mpsc::channel::<()>();
    host.start(host_dir.path().to_path_buf(), host_actor, htx);
    join.start(join_dir.path().to_path_buf(), join_actor, jtx);
    eventually("both transports to come up", || {
        host.is_running() && join.is_running()
    })
    .await;

    let window_opened = Instant::now();
    let (ticket_tx, ticket_rx) = tokio::sync::oneshot::channel::<String>();
    let host_for_task = host.clone();
    let host_task = tokio::spawn(async move {
        let mut ticket_tx = Some(ticket_tx);
        host_for_task
            .pair_host(Some("host".into()), move |ticket: &str| {
                if let Some(tx) = ticket_tx.take() {
                    let _ = tx.send(ticket.to_string());
                }
            })
            .await
    });
    let ticket = tokio::time::timeout(STEP_TIMEOUT, ticket_rx)
        .await
        .expect("ticket timed out")
        .expect("never received ticket");
    tokio::time::timeout(STEP_TIMEOUT, join.pair_join(ticket, Some("joiner".into())))
        .await
        .expect("join pair timed out")
        .expect("join pair failed");
    host_task
        .await
        .expect("host task panicked")
        .expect("host pair failed");

    // The post-pair sync pulls the host's ops into the joiner.
    eventually("the joiner to count the host's ops", || {
        join.traffic().ops_received >= u64::from(OPS)
    })
    .await;
    eventually("the host to count the push it served", || {
        host.traffic().ops_sent >= u64::from(OPS)
    })
    .await;
    eventually("both sides to record the peer", || {
        host.peers_reached_since(window_opened) == 1 && join.peers_reached_since(window_opened) == 1
    })
    .await;

    assert_eq!(
        join.traffic().ops_received,
        u64::from(OPS),
        "the joiner got each of the host's ops exactly once"
    );
    assert_eq!(
        host.traffic().ops_received,
        0,
        "the joiner held no ops to send back"
    );

    // The far edge of the window is `tests/traffic.rs`'s: here the catch-up
    // loop and the maintenance re-sync keep exchanging with the peer, so "no
    // exchange after this instant" is not something a live pair promises.
    host.shutdown();
    join.shutdown();
    eventually("both transports to go down", || {
        !host.is_running() && !join.is_running()
    })
    .await;
}

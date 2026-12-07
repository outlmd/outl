//! What a transport counts when it syncs: ops moved, and peers reached.
//!
//! A mobile background window reports its own result from these numbers, so
//! they have to be right in the shape that matters: every op counted once per
//! direction, an exchange that did not complete counting nothing it only
//! tried, and a peer counted once however often it syncs.
//!
//! These drive the real `delta_sync` initiator against the real responder
//! handler over loopback QUIC, one `TrafficWindow` per simulated device. The
//! two-real-transports wiring (`run_iroh` handing the transport's own counters
//! to both roles) is `tests/transport_observe.rs`.

// `common` is shared by every integration test; this one uses a subset.
#[allow(dead_code)]
mod common;

use std::sync::mpsc;
use std::time::{Duration, Instant};

use outl_core::id::ActorId;
use outl_sync_iroh::test_support::{self, TrafficWindow};
use outl_sync_iroh::TrafficSnapshot;

use common::{fresh_identity, seed_ops, shared_wid, wait_until, STEP_TIMEOUT};

/// Two devices that have just synced once: what each one counted.
struct Settled {
    initiator: TrafficWindow,
    responder: TrafficWindow,
    /// Taken before the exchange began.
    before: Instant,
}

/// One real exchange between an initiator holding `initiator_ops` ops and a
/// responder holding `responder_ops`, disjoint actors, and a second one over
/// the same pair when `again` is set.
///
/// Returns once the responder has recorded its side: the serve runs on its own
/// task, so the initiator returning says nothing about where that task is.
async fn sync_pair(initiator_ops: u32, responder_ops: u32, again: bool) -> Settled {
    let dir_i = tempfile::tempdir().expect("initiator tempdir");
    let dir_r = tempfile::tempdir().expect("responder tempdir");
    let (actor_i, actor_r) = (ActorId::new(), ActorId::new());
    if initiator_ops > 0 {
        seed_ops(dir_i.path(), actor_i, initiator_ops);
    }
    if responder_ops > 0 {
        seed_ops(dir_r.path(), actor_r, responder_ops);
    }

    let id_i = fresh_identity(dir_i.path(), "initiator");
    let id_r = fresh_identity(dir_r.path(), "responder");
    let ep_i = test_support::bind_sync_endpoint(&id_i)
        .await
        .expect("bind initiator");
    let ep_r = test_support::bind_sync_endpoint(&id_r)
        .await
        .expect("bind responder");
    let responder_addr = ep_r.addr();

    let (r_ready_tx, _r_ready_rx) = mpsc::channel::<()>();
    let (router_r, responder) = test_support::spawn_responder_with_traffic(
        ep_r,
        dir_r.path().to_path_buf(),
        shared_wid(),
        actor_r,
        r_ready_tx,
        &[id_i.node_id()],
    );
    let initiator = TrafficWindow::default();

    let before = Instant::now();
    let mut last_window_opened = before;
    for round in 0..if again { 2 } else { 1 } {
        if round == 1 {
            last_window_opened = Instant::now();
        }
        let (i_ready_tx, _i_ready_rx) = mpsc::channel::<()>();
        tokio::time::timeout(
            STEP_TIMEOUT,
            test_support::run_delta_sync_tracking_traffic(
                &initiator,
                &ep_i,
                responder_addr.clone(),
                dir_i.path(),
                &shared_wid(),
                actor_i,
                i_ready_tx,
            ),
        )
        .await
        .expect("delta_sync did not finish")
        .expect("delta_sync failed");

        // The responder records the peer last (after the ack), so seeing it
        // means every counter of that exchange is already in.
        assert!(
            wait_until(STEP_TIMEOUT, || responder
                .peers_reached_since(last_window_opened)
                == 1),
            "the responder never recorded the exchange (round {round})"
        );
    }
    drop(router_r);
    Settled {
        initiator,
        responder,
        before,
    }
}

const fn counts(ops_received: u64, ops_sent: u64) -> TrafficSnapshot {
    TrafficSnapshot {
        ops_received,
        ops_sent,
    }
}

/// A pushes `n` ops to B: A sent `n`, B received `n`, and nothing came back.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_the_initiator_pushes_is_sent_there_and_received_there() {
    let s = sync_pair(3, 0, false).await;

    assert_eq!(s.initiator.snapshot(), counts(0, 3), "initiator: sent 3");
    assert_eq!(s.responder.snapshot(), counts(3, 0), "responder: got 3");
}

/// The reverse: the responder holds the ops, so it is the one that sends.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_the_responder_serves_is_sent_there_and_received_there() {
    let s = sync_pair(0, 4, false).await;

    assert_eq!(s.initiator.snapshot(), counts(4, 0), "initiator: got 4");
    assert_eq!(s.responder.snapshot(), counts(0, 4), "responder: sent 4");
}

/// Both directions in one exchange, and the second exchange over the same
/// pair moves nothing: a converged pair must not count anything again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn each_direction_counts_once_and_a_converged_pair_adds_nothing() {
    let s = sync_pair(3, 4, true).await;

    assert_eq!(s.initiator.snapshot(), counts(4, 3));
    assert_eq!(s.responder.snapshot(), counts(3, 4));
}

/// One peer on each side, and the window is honoured at both ends: a window
/// that opened before the exchange holds it, one that opens after does not.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_peer_is_reached_inside_a_window_that_opened_before_it_and_not_after() {
    let s = sync_pair(2, 0, false).await;

    assert_eq!(s.initiator.peers_reached_since(s.before), 1);
    assert_eq!(s.responder.peers_reached_since(s.before), 1);

    // Strictly later than anything either side stamped.
    tokio::time::sleep(Duration::from_millis(5)).await;
    let after = Instant::now();
    assert_eq!(s.initiator.peers_reached_since(after), 0);
    assert_eq!(s.responder.peers_reached_since(after), 0);
}

/// A push the peer never confirms is re-sent next tick, so it is not "sent":
/// the initiator counts nothing, and reaches nobody.
///
/// The half responder reads the push and closes without the durable-ingest
/// ack, which is a phone that locked its screen mid-exchange. `delta_sync`
/// reports it as a failure, and the counters must agree with that verdict.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_unconfirmed_push_counts_nothing_and_reaches_nobody() {
    let dir_i = tempfile::tempdir().expect("initiator tempdir");
    let dir_r = tempfile::tempdir().expect("responder tempdir");
    let actor_i = ActorId::new();
    seed_ops(dir_i.path(), actor_i, 3);

    let id_i = fresh_identity(dir_i.path(), "initiator");
    let id_r = fresh_identity(dir_r.path(), "responder");
    let ep_r = test_support::bind_sync_endpoint(&id_r)
        .await
        .expect("bind responder");
    let responder_addr = ep_r.addr();
    let _router_r = test_support::spawn_half_responder(ep_r);
    let ep_i = test_support::bind_sync_endpoint(&id_i)
        .await
        .expect("bind initiator");

    let traffic = TrafficWindow::default();
    let before = Instant::now();
    let (i_ready_tx, _i_ready_rx) = mpsc::channel::<()>();
    let result = tokio::time::timeout(
        STEP_TIMEOUT,
        test_support::run_delta_sync_tracking_traffic(
            &traffic,
            &ep_i,
            responder_addr,
            dir_i.path(),
            &shared_wid(),
            actor_i,
            i_ready_tx,
        ),
    )
    .await
    .expect("delta_sync did not finish");

    assert!(
        result.is_err(),
        "no durable-ingest ack is a failed exchange"
    );
    assert_eq!(traffic.snapshot(), counts(0, 0), "nothing was confirmed");
    assert_eq!(
        traffic.peers_reached_since(before),
        0,
        "no exchange completed"
    );
}

/// A dialer `authz` refuses is not a peer: the responder serves it nothing,
/// and counts neither its ops nor its visit.
///
/// The allow cases above are what make this deny case mean something: a
/// responder that counted nothing at all would pass here too.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_refused_dialer_is_neither_reached_nor_counted() {
    let dir_i = tempfile::tempdir().expect("initiator tempdir");
    let dir_r = tempfile::tempdir().expect("responder tempdir");
    let (actor_i, actor_r) = (ActorId::new(), ActorId::new());
    seed_ops(dir_i.path(), actor_i, 2);
    seed_ops(dir_r.path(), actor_r, 2);

    let id_i = fresh_identity(dir_i.path(), "initiator");
    let id_r = fresh_identity(dir_r.path(), "responder");
    let ep_i = test_support::bind_sync_endpoint(&id_i)
        .await
        .expect("bind initiator");
    let ep_r = test_support::bind_sync_endpoint(&id_r)
        .await
        .expect("bind responder");
    let responder_addr = ep_r.addr();
    let (r_ready_tx, _r_ready_rx) = mpsc::channel::<()>();
    // Trusts nobody: the initiator is not in `peers.json`.
    let (_router_r, responder) = test_support::spawn_responder_with_traffic(
        ep_r,
        dir_r.path().to_path_buf(),
        shared_wid(),
        actor_r,
        r_ready_tx,
        &[],
    );

    let initiator = TrafficWindow::default();
    let before = Instant::now();
    let (i_ready_tx, _i_ready_rx) = mpsc::channel::<()>();
    let result = tokio::time::timeout(
        STEP_TIMEOUT,
        test_support::run_delta_sync_tracking_traffic(
            &initiator,
            &ep_i,
            responder_addr,
            dir_i.path(),
            &shared_wid(),
            actor_i,
            i_ready_tx,
        ),
    )
    .await
    .expect("delta_sync did not finish");
    assert!(result.is_err(), "an unknown dialer must be refused");

    // A refusal happens before any record point, so there is nothing to wait
    // for; give a mis-placed one the time it would need to show up.
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(responder.snapshot(), counts(0, 0));
    assert_eq!(responder.peers_reached_since(before), 0);
    assert_eq!(initiator.snapshot(), counts(0, 0));
    assert_eq!(initiator.peers_reached_since(before), 0);
}

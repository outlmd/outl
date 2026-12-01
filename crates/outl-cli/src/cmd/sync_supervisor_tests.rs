//! Tests for the `outl serve` sync supervisor (`sync_supervisor.rs`).

use super::*;
use std::sync::mpsc::channel;

fn entry(node_id: &str, endpoint_addr: &str) -> PeerEntry {
    PeerEntry {
        node_id: node_id.to_string(),
        alias: None,
        relay_url: None,
        endpoint_addr: Some(endpoint_addr.to_string()),
        added_at: "2026-01-01T00:00:00Z".to_string(),
    }
}

/// A `peers.json` holding `ids`, and the set a transport built from it
/// would hand to the run loop.
fn paired(peers: &Path, ids: &[&str]) -> Vec<String> {
    let mut store = PeersStore::load_or_default(peers).unwrap();
    for id in ids {
        store.add(entry(id, "addr-at-pairing")).unwrap();
    }
    paired_ids(store.list())
}

/// Stop the run loop from another thread once it has had time to look at
/// the file, the way `install_signal_handler` does: flag first, then wake.
fn stop_shortly(shutdown: &Arc<AtomicBool>, tx: Sender<()>) {
    let flag = Arc::clone(shutdown);
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        flag.store(true, Ordering::SeqCst);
        let _ = tx.send(());
    });
}

/// A peer store that appears (first pairing) or disappears must cycle the
/// transport. `PeersStore` is read once at build, so a device paired from
/// the GUI after the daemon started is otherwise never synced with — while
/// the daemon goes on reporting itself perfectly healthy.
///
/// Create/delete rather than a rewrite on purpose: it moves the mtime from
/// `None` to `Some` and back, which no filesystem timestamp resolution can
/// blur into "unchanged".
#[test]
fn a_peer_store_appearing_cycles_the_transport() {
    let dir = tempfile::tempdir().unwrap();
    let peers = dir.path().join("peers.json");
    let (tx, rx) = channel();
    let shutdown = Arc::new(AtomicBool::new(false));

    // Baseline taken while absent, exactly as `run` takes it before the
    // build. Create the file, then poke the loop so it evaluates on its
    // first pass instead of waiting out a TICK.
    let baseline = peers_mtime(&peers);
    paired(&peers, &["aa"]);
    tx.send(()).unwrap();

    assert!(matches!(
        run_until_interrupted(&rx, &shutdown, &peers, baseline, &[]),
        StopReason::PeersChanged
    ));
}

#[test]
fn a_peer_store_vanishing_cycles_the_transport() {
    let dir = tempfile::tempdir().unwrap();
    let peers = dir.path().join("peers.json");
    let built_with = paired(&peers, &["aa"]);
    let (tx, rx) = channel();
    let shutdown = Arc::new(AtomicBool::new(false));

    let baseline = peers_mtime(&peers);
    std::fs::remove_file(&peers).unwrap();
    tx.send(()).unwrap();

    assert!(matches!(
        run_until_interrupted(&rx, &shutdown, &peers, baseline, &built_with),
        StopReason::PeersChanged
    ));
}

// ── Only a pairing or a removal cycles the transport (issue #630) ──
// The transport rewrites `peers.json` on every inbound connection, to
// record the address the peer came from. Cycling on that write made two
// paired daemons rebuild each other every few seconds, each rebuild
// dropping every live connection.

/// The loop of issue #630, from one side: the peer's address is refreshed
/// while the daemon runs. The paired set is the one the transport was
/// built with, so the loop keeps running until the stop signal.
#[test]
fn a_refreshed_peer_address_does_not_cycle_the_transport() {
    let dir = tempfile::tempdir().unwrap();
    let peers = dir.path().join("peers.json");
    let built_with = paired(&peers, &["aa", "bb"]);
    let (tx, rx) = channel();
    let shutdown = Arc::new(AtomicBool::new(false));

    let baseline = peers_mtime(&peers);
    // Past the filesystem's timestamp granularity, so the rewrite is a
    // move of the mtime the loop is bound to see.
    std::thread::sleep(Duration::from_millis(50));
    let mut store = PeersStore::load_or_default(&peers).unwrap();
    assert!(store
        .update_existing(entry("bb", "addr-it-dialed-from"))
        .unwrap());
    assert_ne!(
        peers_mtime(&peers),
        baseline,
        "the rewrite must move the mtime"
    );
    tx.send(()).unwrap();
    stop_shortly(&shutdown, tx);

    assert!(matches!(
        run_until_interrupted(&rx, &shutdown, &peers, baseline, &built_with),
        StopReason::Shutdown
    ));
}

/// The reason the watch exists must survive the fix: a device paired after
/// an address refresh still cycles the transport. The refresh moves the
/// baseline, and a baseline moved too far would hide the pairing.
#[test]
fn a_pairing_after_an_address_refresh_still_cycles_the_transport() {
    let dir = tempfile::tempdir().unwrap();
    let peers = dir.path().join("peers.json");
    let built_with = paired(&peers, &["aa"]);
    let (tx, rx) = channel();
    let shutdown = Arc::new(AtomicBool::new(false));
    let baseline = peers_mtime(&peers);

    let writer = {
        let peers = peers.clone();
        let tx = tx.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            let mut store = PeersStore::load_or_default(&peers).unwrap();
            store
                .update_existing(entry("aa", "addr-it-dialed-from"))
                .unwrap();
            let _ = tx.send(());
            std::thread::sleep(Duration::from_millis(200));
            store.add(entry("cc", "addr-at-pairing")).unwrap();
            let _ = tx.send(());
        })
    };

    assert!(matches!(
        run_until_interrupted(&rx, &shutdown, &peers, baseline, &built_with),
        StopReason::PeersChanged
    ));
    writer.join().unwrap();
}

/// A removal leaves a tombstone and takes the device out of the list. It
/// has to cycle the transport like a pairing does.
#[test]
fn a_removed_peer_cycles_the_transport() {
    let dir = tempfile::tempdir().unwrap();
    let peers = dir.path().join("peers.json");
    let built_with = paired(&peers, &["aa", "bb"]);
    let (tx, rx) = channel();
    let shutdown = Arc::new(AtomicBool::new(false));

    let baseline = peers_mtime(&peers);
    std::thread::sleep(Duration::from_millis(50));
    let mut store = PeersStore::load_or_default(&peers).unwrap();
    assert!(store.remove("bb").unwrap());
    tx.send(()).unwrap();

    assert!(matches!(
        run_until_interrupted(&rx, &shutdown, &peers, baseline, &built_with),
        StopReason::PeersChanged
    ));
}

/// A stop signal has to win over a steady peer store, or SIGTERM never
/// reaches `transport.shutdown()` and the endpoint lease outlives the
/// process that held it — locking every outl process on this device out of
/// an endpoint.
#[test]
fn a_stop_signal_ends_the_run_loop() {
    let dir = tempfile::tempdir().unwrap();
    let peers = dir.path().join("peers.json");
    let built_with = paired(&peers, &["aa"]);
    let (tx, rx) = channel();
    let shutdown = Arc::new(AtomicBool::new(true));
    let baseline = peers_mtime(&peers);
    tx.send(()).unwrap();

    assert!(matches!(
        run_until_interrupted(&rx, &shutdown, &peers, baseline, &built_with),
        StopReason::Shutdown
    ));
}

/// The case the old polling loop covered by accident: the flag is already
/// set when the sleep starts, so the waker's send has come and gone. With
/// a bare `recv_timeout` and no up-front check this waits the full retry.
///
/// `_tx` stays bound on purpose — dropping it would make the channel
/// disconnect and the test pass for the wrong reason.
#[test]
fn a_shutdown_already_set_is_not_slept_through() {
    let (_tx, rx) = channel::<()>();
    let shutdown = Arc::new(AtomicBool::new(true));

    let started = Instant::now();
    assert!(sleep_until_shutdown(
        &rx,
        &shutdown,
        Duration::from_secs(30)
    ));
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "an already-set flag must return at once, took {:?}",
        started.elapsed()
    );
}

/// A waker whose sender is gone must STOP the retry loop, not spin it.
///
/// `recv_timeout` on a disconnected channel returns instantly and keeps
/// doing so, so a `sleep` that reports "no shutdown" here turns `run`'s
/// retry loop into a busy-loop re-opening and re-locking files at full
/// CPU. Reachable when `install_signal_handler` cannot build its runtime:
/// it logs, returns, and drops the sender without ever setting the flag.
#[test]
fn a_dead_waker_stops_the_loop_instead_of_spinning_it() {
    let (tx, rx) = channel::<()>();
    let shutdown = Arc::new(AtomicBool::new(false));
    drop(tx);

    assert!(
        sleep_until_shutdown(&rx, &shutdown, Duration::from_secs(30)),
        "a disconnected waker must end the retry loop, not report 'keep going'"
    );
}

/// The lease retry must not sit out its full sleep after a signal: a
/// daemon that takes 30s to answer SIGTERM is a daemon `launchd` escalates
/// to SIGKILL, which is exactly the un-released lease above.
#[test]
fn the_lease_retry_gives_up_early_on_a_signal() {
    let (tx, rx) = channel();
    // FALSE at the start, on purpose. Setting it up front would return at
    // the entry check and never reach `recv_timeout` — the test would pass
    // with the whole body of that function deleted, and the path it claims
    // to cover (a signal landing mid-sleep) would have zero coverage.
    let shutdown = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&shutdown);
    // Same order as `install_signal_handler`: set the flag, then wake.
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        flag.store(true, Ordering::SeqCst);
        let _ = tx.send(());
    });

    let started = Instant::now();
    assert!(sleep_until_shutdown(
        &rx,
        &shutdown,
        Duration::from_secs(30)
    ));
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "a signal must cut the retry sleep short, took {:?}",
        started.elapsed()
    );
}

/// Losing the endpoint to a GUI is a normal, possibly week-long state. It
/// gets one line, not one line per retry — a log that repeats itself twice
/// a minute is a log nobody reads, and the real events drown in it.
#[test]
fn each_stand_down_reason_is_announced_once() {
    let mut state = None;
    let mut logged = 0;

    for _ in 0..5 {
        announce_once(&mut state, StandDown::Held, || logged += 1);
    }
    assert_eq!(logged, 1, "the same reason must not repeat");

    announce_once(&mut state, StandDown::NoPeers, || logged += 1);
    assert_eq!(logged, 2, "a different reason must be announced");

    announce_once(&mut state, StandDown::Held, || logged += 1);
    assert_eq!(logged, 3, "returning to an earlier reason is news again");
}

/// Absent and unreadable collapse to the same answer on purpose: neither
/// is a *change*, and treating a transient read error as one would cycle
/// the transport — dropping every live peer connection — for nothing.
#[test]
fn an_absent_peer_store_reads_as_no_mtime() {
    let dir = tempfile::tempdir().unwrap();
    assert!(peers_mtime(&dir.path().join("peers.json")).is_none());
}

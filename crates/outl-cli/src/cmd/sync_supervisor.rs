//! The P2P half of `outl serve`: hold this device's iroh endpoint, deferentially.
//!
//! Continuous sync already exists. Once **any** process holds this device's
//! iroh endpoint, [`outl_sync_iroh`]'s catch-up loop and gossip converge with
//! every paired peer on their own. What was missing is a headless process
//! willing to hold that endpoint, so a machine with no GUI open still syncs.
//! `outl serve` was already the long-lived background process — it just never
//! called [`outl_sync_iroh::build_default_transport`], so a box running it
//! under `launchd` synced with nobody, silently.
//!
//! # Why it defers instead of winning
//!
//! One endpoint per device identity, elected not assigned. A daemon that
//! simply took the lease would hold it against the desktop GUI and the TUI for
//! as long as it ran, permanently pushing both into the degraded mode where
//! the sync indicator never turns green and Refresh cannot force a pass.
//!
//! So the supervisor **retries** rather than competes: it asks for the lease
//! every [`LEASE_RETRY`], and a refusal is a normal state, not a failure. A GUI
//! that is already running keeps the endpoint it has, and the supervisor takes
//! over the moment that GUI exits.
//!
//! **It does not hand the endpoint back.** [`SyncTransport::start`] moves the
//! lease onto the endpoint's own thread, which releases it only on shutdown or
//! a `peers.json` change, and nothing here watches for a GUI that wants it. So
//! a GUI opened *after* the daemon won the election loses, and stays in the
//! degraded mode (sync indicator never green, Refresh cannot force a pass)
//! until the daemon stops. Deferring on the way in is not the same as yielding
//! once held, and only the first is implemented: `flock` gives no signal that
//! another process is waiting, so yielding needs a design of its own.
//!
//! It also stands down when no devices are paired: holding the endpoint to
//! sync with nobody only denies it to a GUI that could be using it to pair.
//!
//! # Why it re-reads `peers.json`
//!
//! [`outl_sync_iroh::PeersStore`] is read once, at transport build. A device
//! paired from the GUI after the supervisor started would otherwise never be
//! synced with, while the daemon reported itself perfectly healthy. So the run
//! loop watches the file's mtime and, when it moves, cycles the transport if
//! the set of paired devices is no longer the one it was built with.
//!
//! **Only the set, not the file.** The transport rewrites `peers.json` itself:
//! every inbound connection records the address the peer connected from
//! (`refresh_peer_direct_addr`). Cycling on that write made two paired daemons
//! chase each other forever (issue #630): a rebuild binds a new port, the peer
//! records it, that write rebuilds the peer, whose new port we record in turn.
//! Each rebuild drops every live connection, so a third device on a slow link
//! never finished its first sync. An address needs no rebuild anyway: the
//! catch-up loop reloads `peers.json` on every tick.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use outl_actions::SyncTransport;
use outl_core::id::ActorId;
use outl_sync_iroh::{LeaseDenied, PeerEntry, PeersStore, TransportOutcome};
use tracing::{debug, error, info, warn};

/// How long to wait before asking for the endpoint lease again.
///
/// Only ever paid while something else legitimately holds the endpoint (a GUI,
/// a TUI, `outl mcp serve`) or while there is nothing to sync with, so the cost
/// of a longer wait is "the supervisor takes up to this long to notice the GUI
/// closed". 30s keeps that unnoticeable without polling the lease file hard.
const LEASE_RETRY: Duration = Duration::from_secs(30);

/// How often the run loop wakes to re-check shutdown and the peer store, when
/// no peer traffic arrives to wake it sooner.
const TICK: Duration = Duration::from_secs(1);

/// Retry interval while reclaiming the endpoint we just released ourselves.
///
/// [`SyncTransport::shutdown`] only *signals*: the endpoint closes, and the
/// lease with it, on the transport's own thread afterwards. So the re-acquire
/// that follows our own teardown races that teardown, and losing that race is
/// us losing to us — worth 500ms and another try, not 30s of standing down.
const RECLAIM_RETRY: Duration = Duration::from_millis(500);

/// How long a refusal still counts as "that is probably our own teardown".
///
/// Past this, a GUI really did take the endpoint during the gap and the normal
/// stand-down applies. Bounded on purpose: without it, a genuine handover would
/// keep this loop polling at [`RECLAIM_RETRY`] forever.
const RECLAIM_WINDOW: Duration = Duration::from_secs(10);

/// Run the deferential lease loop until `shutdown` is set.
///
/// `peer_ready` is the channel the transport signals peer-op arrivals on; the
/// caller owns it so the watcher half of `outl serve` can react to the same
/// signal. `shutdown` is shared with the caller's signal handler.
///
/// Never returns an error: a supervisor that exits on a transient failure is a
/// supervisor a process manager restarts into the same failure. Every problem
/// it can hit is logged and retried, except "P2P is off in config", which it
/// reports once and then stops trying.
pub fn run(
    workspace_root: &Path,
    actor: ActorId,
    peer_ready: Sender<()>,
    wake: Receiver<()>,
    shutdown: Arc<AtomicBool>,
) -> SupervisorExit {
    let peers_file = workspace_root.join(".outl").join("peers.json");
    // Say each stand-down reason once, not every LEASE_RETRY: a supervisor
    // that logs the same line twice a minute for a week is a log nobody reads.
    let mut announced = None;
    // Set when we tear the transport down ourselves; until it expires, a
    // refusal is read as our own teardown rather than as another process.
    let mut reclaim_until: Option<Instant> = None;

    while !shutdown.load(Ordering::SeqCst) {
        // Snapshot BEFORE the build, because the build is what reads
        // `peers.json`. Taken after it, a write landing between the two would
        // become the new baseline and never be noticed again.
        let peers_baseline = peers_mtime(&peers_file);
        let retry_in = match outl_sync_iroh::build_default_transport(workspace_root) {
            Ok(TransportOutcome::Disabled) => {
                info!(
                    "`[sync] transport` is \"file\"; no P2P endpoint to hold. \
                     Ops converge through the shared ops/ dir instead."
                );
                return SupervisorExit::P2pDisabled;
            }
            Ok(TransportOutcome::Ready(transport)) if transport.peers().is_empty() => {
                announce_once(&mut announced, StandDown::NoPeers, || {
                    info!(
                        "no paired devices yet; standing down so a GUI can use the endpoint \
                         to pair. Run `outl peer pair` to add one."
                    );
                });
                // Drop before sleeping — holding the lease here would deny it
                // to the very pairing flow that fixes this state.
                drop(transport);
                reclaim_until = None;
                LEASE_RETRY
            }
            Ok(TransportOutcome::Ready(transport)) => {
                // No `reclaim_until` reset here: this arm either returns or
                // sets its own deadline below, so clearing it would be dead.
                announced = None;
                info!(
                    "holding the device endpoint; syncing with {} paired device(s)",
                    transport.peers().len()
                );
                // What this transport was built around. Read before `start`,
                // so a device that pairs right after it is a change, not part
                // of the baseline.
                let paired = paired_ids(&transport.peers());
                transport.start(workspace_root.to_path_buf(), actor, peer_ready.clone());
                let reason =
                    run_until_interrupted(&wake, &shutdown, &peers_file, peers_baseline, &paired);
                transport.shutdown();
                match reason {
                    StopReason::Shutdown => return SupervisorExit::Stopped,
                    StopReason::PeersChanged => {
                        info!("peers.json changed; rebuilding the transport around it");
                        // `shutdown()` signals; the endpoint and its lease go
                        // down on the transport's own thread after this
                        // returns. Give that a moment before asking again.
                        reclaim_until = Some(Instant::now() + RECLAIM_WINDOW);
                        RECLAIM_RETRY
                    }
                }
            }
            Ok(TransportOutcome::EndpointBusy(LeaseDenied::HeldByAnotherProcess))
                if reclaim_until.is_some_and(|deadline| Instant::now() < deadline) =>
            {
                // Us, still letting go. Saying "another outl process holds the
                // endpoint" here would accuse a process that does not exist.
                debug!("endpoint still held by our own teardown; retrying shortly");
                RECLAIM_RETRY
            }
            Ok(TransportOutcome::EndpointBusy(LeaseDenied::HeldByAnotherProcess)) => {
                reclaim_until = None;
                announce_once(&mut announced, StandDown::Held, || {
                    info!(
                        "another outl process on this device holds the endpoint (a GUI, a TUI, \
                         `outl mcp serve`, or another `outl serve`) and is syncing. \
                         Waiting for it to exit."
                    );
                });
                LEASE_RETRY
            }
            Ok(TransportOutcome::EndpointBusy(denied)) => {
                reclaim_until = None;
                announce_once(&mut announced, StandDown::Unusable, || {
                    warn!("cannot arbitrate the endpoint on this device: {denied}. Retrying.");
                });
                LEASE_RETRY
            }
            // A transient failure (an unreadable peers.json caught mid-write, a
            // momentarily absent device dir) must not kill the supervisor.
            Err(e) => {
                reclaim_until = None;
                announce_once(&mut announced, StandDown::BuildFailed, || {
                    warn!("could not build the sync transport: {e:#}. Retrying.");
                });
                LEASE_RETRY
            }
        };
        if sleep_until_shutdown(&wake, &shutdown, retry_in) {
            return SupervisorExit::Stopped;
        }
    }
    SupervisorExit::Stopped
}

/// Why [`run`] returned.
#[derive(Debug, PartialEq, Eq)]
pub enum SupervisorExit {
    /// A stop signal arrived, or the caller's channels went away.
    Stopped,
    /// `[sync] transport` is not `iroh`, so there is no endpoint to hold and
    /// never will be while this config stands. The caller decides whether that
    /// is fine (the watcher still has work) or fatal (`--no-watch` has none).
    P2pDisabled,
}

/// Why [`run_until_interrupted`] returned.
enum StopReason {
    /// A signal arrived; the supervisor should exit.
    Shutdown,
    /// A device was paired or removed, so the running transport's peer list
    /// is stale and the transport has to be rebuilt around the new one.
    PeersChanged,
}

/// Which stand-down message has already been logged, so the retry loop says
/// each one once rather than on every pass.
#[derive(PartialEq, Eq)]
enum StandDown {
    NoPeers,
    Held,
    Unusable,
    BuildFailed,
}

fn announce_once(state: &mut Option<StandDown>, reason: StandDown, log: impl FnOnce()) {
    if state.as_ref() != Some(&reason) {
        log();
        *state = Some(reason);
    }
}

/// Block while the transport syncs, returning when a signal arrives or the
/// set of paired devices stops being `paired`, the one the transport was built
/// with.
///
/// A write that leaves that set alone (the transport recording a peer's new
/// address) only moves the baseline: see the module doc, issue #630.
fn run_until_interrupted(
    wake: &Receiver<()>,
    shutdown: &Arc<AtomicBool>,
    peers_file: &Path,
    mut baseline: Option<SystemTime>,
    paired: &[String],
) -> StopReason {
    loop {
        match wake.recv_timeout(TICK) {
            Ok(()) => debug!("sync supervisor woken"),
            Err(RecvTimeoutError::Timeout) => {}
            // Every sender is gone, which means the caller is tearing down.
            Err(RecvTimeoutError::Disconnected) => return StopReason::Shutdown,
        }
        if shutdown.load(Ordering::SeqCst) {
            return StopReason::Shutdown;
        }
        // The mtime is the cheap gate, read BEFORE the file: a write landing
        // between the two leaves the baseline behind it and is looked at on
        // the next pass, instead of being taken for already seen.
        let mtime = peers_mtime(peers_file);
        if mtime == baseline {
            continue;
        }
        match PeersStore::load_or_default(peers_file) {
            Ok(store) if paired_ids(store.list()) == paired => baseline = mtime,
            Ok(_) => return StopReason::PeersChanged,
            // Not a change, same as an unreadable mtime. The baseline stays
            // put, so the next pass reads the file again.
            Err(e) => debug!("peers.json unreadable ({e:#}); looking again next tick"),
        }
    }
}

/// The node ids of the paired devices, sorted: the part of `peers.json` a
/// running transport cannot pick up on its own.
///
/// Sorted because the order of the file is not a fact about who is paired.
/// A removed device leaves the list (its tombstone is not in it), so a removal
/// changes the set like a pairing does.
fn paired_ids(peers: &[PeerEntry]) -> Vec<String> {
    let mut ids: Vec<String> = peers.iter().map(|p| p.node_id.clone()).collect();
    ids.sort_unstable();
    ids
}

/// Sleep up to `total`, returning `true` if a shutdown signal cut it short.
///
/// No polling: [`install_signal_handler`] sends on `wake` right after setting
/// the flag, so one `recv_timeout` covers the whole wait. The flag is still
/// checked up front, because a caller that arrives *after* that send already
/// missed it and must not sit out the full retry.
fn sleep_until_shutdown(wake: &Receiver<()>, shutdown: &Arc<AtomicBool>, total: Duration) -> bool {
    if shutdown.load(Ordering::SeqCst) {
        return true;
    }
    // `Disconnected` returns INSTANTLY and keeps doing so. Swallowing it turns
    // the caller's retry loop into a busy-loop that re-opens and re-locks files
    // as fast as the CPU allows. Reachable whenever the waker's owner goes away
    // without setting the flag — `install_signal_handler` bailing on a runtime
    // it could not build, for one.
    if let Err(RecvTimeoutError::Disconnected) = wake.recv_timeout(total) {
        return true;
    }
    shutdown.load(Ordering::SeqCst)
}

/// `peers.json`'s mtime, or `None` when it is absent or unreadable.
///
/// Absent and unreadable deliberately collapse to the same value: neither is a
/// *change*, and treating a transient read error as one would cycle the
/// transport for nothing.
fn peers_mtime(peers_file: &Path) -> Option<SystemTime> {
    std::fs::metadata(peers_file).ok()?.modified().ok()
}

/// Flip `shutdown` and wake both loops when SIGTERM or SIGINT arrives.
///
/// SIGTERM is the one that matters: it is what `launchd`, `systemd` and
/// `docker stop` send, and the process must release the endpoint lease on the
/// way out. A lease left held by a killed process locks **every** outl process
/// on this device out of an endpoint until it is cleared.
///
/// Runs on its own thread with its own current-thread runtime, because the
/// sync transport owns a separate multi-thread runtime on a thread of its own
/// and neither should be nested inside the other.
pub fn install_signal_handler(shutdown: Arc<AtomicBool>, waker: Sender<()>) {
    std::thread::spawn(move || {
        let rt = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(rt) => rt,
            // Without this the daemon still runs, it just cannot be stopped
            // politely — worth a loud line rather than a silent degradation.
            Err(e) => {
                error!("signal handler unavailable ({e}); SIGTERM will not shut down cleanly");
                return;
            }
        };
        rt.block_on(wait_for_stop_signal());
        info!("stop signal received; shutting down");
        shutdown.store(true, Ordering::SeqCst);
        let _ = waker.send(());
    });
}

#[cfg(unix)]
async fn wait_for_stop_signal() {
    use tokio::signal::unix::{signal, SignalKind};
    let mut term = match signal(SignalKind::terminate()) {
        Ok(s) => s,
        Err(e) => {
            error!("cannot listen for SIGTERM ({e}); falling back to Ctrl-C only");
            let _ = tokio::signal::ctrl_c().await;
            return;
        }
    };
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = term.recv() => {}
    }
}

#[cfg(not(unix))]
async fn wait_for_stop_signal() {
    let _ = tokio::signal::ctrl_c().await;
}

#[cfg(test)]
#[path = "sync_supervisor_tests.rs"]
mod tests;

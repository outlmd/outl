//! Host tests for the background-window core.
//!
//! Every test builds its own [`BgSync`] and, unless it says otherwise, drives
//! it against a [`Fake`] transport whose every answer it controls: nothing
//! here touches the process global, and a window costs milliseconds because
//! the poll interval and the cap are injected.
//!
//! The exports themselves (`outl_ios_*`, `Java_..._NativeSync_*`) do not exist
//! on a host build, and the JNI ones cannot be called from Rust at all. Each
//! is a one-line wrapper over a helper tested here, so these are the same
//! calls one layer down, not weaker assertions.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use outl_sync_iroh::IrohIdentity;
use outl_tauri_shared::{Expedite, FirstPaintGate};

use super::drive::{drive_sync_polling, wait_until, BgOutcome, RegistrationWait, WindowResult};
use super::window_log::{self, WindowKind};
use super::*;

mod ffi;
mod log;
mod outcome;
mod pins;

const POLL: Duration = Duration::from_millis(5);

/// What the fake transport is doing. Public to the test modules only.
#[derive(Default)]
struct FakeState {
    running: AtomicBool,
    requests: AtomicU64,
    completed: AtomicU64,
    inbound: AtomicUsize,
    received: AtomicU64,
    sent: AtomicU64,
    peers: AtomicUsize,
    /// A forced pass is accepted and never drains.
    stalled: AtomicBool,
    /// `sync_now_seq` answers `0` even while running.
    unqueueable: AtomicBool,
    /// Every probe panics.
    panics: AtomicBool,
    /// A pass completes without reaching any peer (every dial failed).
    reaches_nobody: AtomicBool,
    /// Outbound dials on the wire.
    dials: outcome::Dials,
}

#[derive(Clone, Default)]
struct Fake(Arc<FakeState>);

impl BgTransport for Fake {
    fn is_running(&self) -> bool {
        if self.0.panics.load(Ordering::SeqCst) {
            panic!("the fake transport blew up");
        }
        self.0.running.load(Ordering::SeqCst)
    }

    /// A pass drains ~20 ms after it is accepted, moving 12 ops from one peer.
    fn sync_now_seq(&self) -> u64 {
        let state = &self.0;
        if !state.running.load(Ordering::SeqCst) || state.unqueueable.load(Ordering::SeqCst) {
            return 0;
        }
        let seq = state.requests.fetch_add(1, Ordering::SeqCst) + 1;
        if !state.stalled.load(Ordering::SeqCst) {
            let state = Arc::clone(state);
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(20));
                if !state.reaches_nobody.load(Ordering::SeqCst) {
                    state.received.fetch_add(12, Ordering::SeqCst);
                    state.peers.store(1, Ordering::SeqCst);
                }
                state.completed.fetch_max(seq, Ordering::SeqCst);
            });
        }
        seq
    }

    fn completed_sync_passes(&self) -> u64 {
        self.0.completed.load(Ordering::SeqCst)
    }

    fn inbound_serves(&self) -> usize {
        self.0.inbound.load(Ordering::SeqCst)
    }

    fn traffic(&self) -> TrafficSnapshot {
        TrafficSnapshot {
            ops_received: self.0.received.load(Ordering::SeqCst),
            ops_sent: self.0.sent.load(Ordering::SeqCst),
        }
    }

    fn peers_reached_since(&self, _since: Instant) -> usize {
        self.0.peers.load(Ordering::SeqCst)
    }

    fn outbound_dial_mark(&self) -> u64 {
        self.0.dials.mark()
    }

    fn outbound_dials_begun_by(&self, mark: u64) -> usize {
        self.0.dials.begun_by(mark)
    }
}

fn peer(i: u8) -> outl_sync_iroh::PeerEntry {
    outl_sync_iroh::PeerEntry {
        node_id: format!("test-node-{i}"),
        alias: None,
        relay_url: None,
        endpoint_addr: None,
        added_at: "2026-01-01T00:00:00Z".to_string(),
    }
}

/// A workspace root whose `peers.json` holds `n` paired peers.
fn workspace_with_peers(n: u8) -> tempfile::TempDir {
    let root = tempfile::tempdir().expect("tempdir");
    let mut store = PeersStore::load_or_default(&workspace_peers_path(root.path())).expect("store");
    for i in 0..n {
        store.add(peer(i)).expect("add peer");
    }
    root
}

/// The client's start request: the transport comes up the moment it is asked.
fn starts(fake: &Fake) -> StartRequest {
    let fake = fake.clone();
    Arc::new(move || {
        fake.0.running.store(true, Ordering::SeqCst);
        true
    })
}

fn registered(fake: &Fake, root: &Path, start: StartRequest) -> BgSync {
    let bg = BgSync::new();
    bg.register(Arc::new(fake.clone()), root.to_path_buf(), start);
    bg
}

fn drive(bg: &BgSync, cap_ms: u64, wait: RegistrationWait) -> WindowResult {
    drive_sync_polling(bg, Duration::from_millis(cap_ms), wait, 0, POLL)
}

/// A transport that is built and never started, like the one `setup` hands
/// over on a cold launch.
fn unstarted_transport(root: &Path) -> IrohSyncTransport {
    let identity = IrohIdentity::load_or_generate(&root.join("identity.key")).expect("identity");
    let peers = PeersStore::load_or_default(&workspace_peers_path(root)).expect("store");
    IrohSyncTransport::new(identity, peers, None)
}

// ── wait_until and clamp_cap (moved over unchanged) ─────────────────────

/// Early-exit contract: the wait returns `true` as soon as the probe
/// fires, well before the cap.
#[test]
fn wait_until_returns_early_when_probe_fires() {
    let calls = AtomicU64::new(0);
    let started = Instant::now();
    let fired = wait_until(Duration::from_secs(10), Duration::from_millis(5), || {
        calls.fetch_add(1, Ordering::Relaxed) >= 3
    });
    assert!(fired);
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "early-exit should not wait anywhere near the cap"
    );
}

/// Timeout contract: a probe that never fires bounds the wait at the cap.
#[test]
fn wait_until_times_out_at_the_cap() {
    let started = Instant::now();
    let fired = wait_until(Duration::from_millis(60), Duration::from_millis(10), || {
        false
    });
    assert!(!fired);
    assert!(started.elapsed() >= Duration::from_millis(60));
    assert!(started.elapsed() < Duration::from_secs(2));
}

/// The wait predicate keys on the caller's **own** sequence number, so a
/// counter advance caused by somebody else's pass does not release it.
///
/// This is the regression net for the defect that shipped: with a
/// "did the counter move" predicate, a foreground `syncNow()` completing
/// mid-wait ended a background flush whose request was still queued.
#[test]
fn the_wait_ignores_a_pass_completed_below_the_callers_sequence() {
    let my_seq = 7u64;
    let completed = AtomicU64::new(6);
    let fired = wait_until(Duration::from_millis(60), Duration::from_millis(10), || {
        completed.load(Ordering::Relaxed) >= my_seq
    });
    assert!(!fired, "another actor's completed pass must not release us");

    completed.store(7, Ordering::Relaxed);
    let fired = wait_until(Duration::from_secs(10), Duration::from_millis(5), || {
        completed.load(Ordering::Relaxed) >= my_seq
    });
    assert!(fired);
}

/// A caller-supplied cap is untrusted input from Swift: `0` and absurd
/// values are pulled into [`CAP_BOUNDS`] rather than degrading the wait
/// into a bare poll or blocking a doomed thread for hours.
#[test]
fn clamp_cap_bounds_an_untrusted_budget() {
    assert_eq!(clamp_cap(0), Duration::from_secs(1));
    assert_eq!(clamp_cap(12), Duration::from_secs(12));
    assert_eq!(clamp_cap(u32::MAX), Duration::from_secs(60));
}

/// `peer_count_at` reads the on-disk peers.json fresh: absent file is a
/// confirmed zero, entries are counted, and a file that cannot be read is
/// *unknown* rather than zero.
#[test]
fn peer_count_reads_peers_json_and_distinguishes_unreadable_from_zero() {
    let none = tempfile::tempdir().expect("tempdir");
    assert_eq!(peer_count_at(none.path()), Some(0), "no peers.json yet");
    assert_eq!(peer_count_at(workspace_with_peers(2).path()), Some(2));

    let corrupt = tempfile::tempdir().expect("tempdir");
    let path = workspace_peers_path(corrupt.path());
    std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
    std::fs::write(&path, "{ not json").expect("write");
    assert_eq!(peer_count_at(corrupt.path()), None);
}

// ── a cold launch ────────────────────────────────────────────────────────

/// The bug: the slot is empty when the window opens, the transport registers
/// a moment later still not running, and it comes up only because the window
/// asked. The old code returned "done" at the first step.
#[test]
fn a_cold_launch_registers_late_starts_on_request_and_syncs() {
    let fake = Fake::default();
    fake.0.received.store(100, Ordering::SeqCst);
    fake.0.sent.store(7, Ordering::SeqCst);
    let root = workspace_with_peers(1);
    let bg = Arc::new(BgSync::new());

    let late = Arc::clone(&bg);
    let transport = fake.clone();
    let path = root.path().to_path_buf();
    let setup = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        late.register(Arc::new(transport.clone()), path, starts(&transport));
    });

    let result = drive(&bg, 3_000, RegistrationWait::Wait);
    setup.join().expect("setup thread");

    assert_eq!(result.outcome, BgOutcome::Synced);
    assert!(
        result.started_transport,
        "this window started the transport"
    );
    let traffic = result.traffic.expect("the transport came up");
    assert_eq!(traffic.ops_received, 12, "a delta against the baseline");
    assert_eq!(traffic.ops_sent, 0);
    assert_eq!(traffic.peers_reached, 1);
}

/// The same launch with the real gate: the request is routed through
/// `on_open_or_expedite` + `expedite()`, only that job runs, and the
/// snapshot refresh and orphan sweep stay behind the paint.
fn cold_launch_through_the_gate(job_registers_first: bool) -> Expedite {
    let fake = Fake::default();
    let root = workspace_with_peers(1);
    let bg = Arc::new(BgSync::new());
    let gate = FirstPaintGate::new();
    let snapshot_ran = Arc::new(AtomicBool::new(false));
    let orphan_ran = Arc::new(AtomicBool::new(false));
    let verdict = Arc::new(parking_lot::Mutex::new(None));

    // The opener's job: it is the channel send of the real client, here a
    // flip of `running`.
    let register_jobs = {
        let gate = gate.clone();
        let (fake, snapshot, orphan) = (fake.clone(), snapshot_ran.clone(), orphan_ran.clone());
        move || {
            gate.on_open_or_expedite("iroh_start_signal", move || {
                fake.0.running.store(true, Ordering::SeqCst);
            });
            gate.on_open("snapshot_refresh", move || {
                snapshot.store(true, Ordering::SeqCst)
            });
            gate.on_open("orphan_reconcile", move || {
                orphan.store(true, Ordering::SeqCst)
            });
        }
    };
    let opener = if job_registers_first {
        register_jobs();
        None
    } else {
        // The workspace is still opening when the window asks.
        Some(std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(150));
            register_jobs();
        }))
    };

    let request: StartRequest = {
        let (gate, verdict) = (gate.clone(), verdict.clone());
        Arc::new(move || {
            let found = gate.expedite();
            *verdict.lock() = Some(found);
            found != Expedite::AlreadyRan
        })
    };
    let late = Arc::clone(&bg);
    let (transport, path) = (fake.clone(), root.path().to_path_buf());
    let setup = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        late.register(Arc::new(transport), path, request);
    });

    let result = drive(&bg, 3_000, RegistrationWait::Wait);
    setup.join().expect("setup");
    if let Some(opener) = opener {
        opener.join().expect("opener");
    }
    assert_eq!(result.outcome, BgOutcome::Synced);
    assert!(result.started_transport);
    assert!(
        !snapshot_ran.load(Ordering::SeqCst) && !orphan_ran.load(Ordering::SeqCst),
        "a background request releases the start signal and nothing else"
    );

    // The two jobs are wired, and it is the paint that runs them.
    gate.painted();
    let both = wait_until(Duration::from_secs(2), POLL, || {
        snapshot_ran.load(Ordering::SeqCst) && orphan_ran.load(Ordering::SeqCst)
    });
    assert!(both, "the paint still runs the jobs a request skipped");
    let found = *verdict.lock();
    found.expect("the window asked the gate")
}

#[test]
fn a_request_after_the_opener_registered_releases_the_start_job() {
    assert_eq!(cold_launch_through_the_gate(true), Expedite::Released);
}

#[test]
fn a_request_before_the_opener_registered_is_remembered_and_runs_on_registration() {
    assert_eq!(cold_launch_through_the_gate(false), Expedite::Pending);
}

/// The foreground case: the transport is already up, so the window neither
/// asks for a start nor claims to have started anything.
#[test]
fn a_running_transport_is_not_asked_to_start() {
    let fake = Fake::default();
    fake.0.running.store(true, Ordering::SeqCst);
    let asked = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&asked);
    let root = workspace_with_peers(1);
    let bg = registered(
        &fake,
        root.path(),
        Arc::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
            true
        }),
    );
    let result = drive(&bg, 2_000, RegistrationWait::Wait);
    assert_eq!(result.outcome, BgOutcome::Synced);
    assert!(!result.started_transport);
    assert_eq!(asked.load(Ordering::SeqCst), 0);
}

/// A transport that is registered and never started must never read as
/// success, however long the window is, and its counts are unavailable. This
/// one is a REAL `IrohSyncTransport`, built the way `setup` builds it.
#[test]
fn a_registered_transport_that_never_starts_is_never_success() {
    let root = workspace_with_peers(1);
    let transport = unstarted_transport(root.path());
    let bg = BgSync::new();
    assert_eq!(bg.peer_count_or_unknown(), -1, "unregistered is unknown");

    let asked = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&asked);
    bg.register(
        Arc::new(transport.clone()),
        root.path().to_path_buf(),
        Arc::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
            true
        }),
    );
    assert_eq!(bg.peer_count_or_unknown(), 1, "registered reads peers.json");

    let started = Instant::now();
    let result = drive(&bg, 300, RegistrationWait::Wait);
    assert!(
        started.elapsed() >= Duration::from_millis(300),
        "the whole cap"
    );
    assert_eq!(result.outcome, BgOutcome::TransportNotReady);
    assert!(!result.outcome.succeeded());
    assert!(result.started_transport);
    assert_eq!(
        result.traffic, None,
        "it never came up: unavailable, not zero"
    );
    assert_eq!(asked.load(Ordering::SeqCst), 1, "asked once, not per poll");
    assert!(!transport.is_running());
}

#[test]
fn the_peer_count_is_zero_when_iroh_is_disabled_and_unknown_when_unreadable() {
    let bg = BgSync::new();
    assert_eq!(bg.peer_count_or_unknown(), -1);
    bg.mark_disabled(DisableReason::Config);
    assert_eq!(bg.peer_count_or_unknown(), 0);

    let corrupt = tempfile::tempdir().expect("tempdir");
    let path = workspace_peers_path(corrupt.path());
    std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
    std::fs::write(&path, "[").expect("write");
    let bg = registered(&Fake::default(), corrupt.path(), Arc::new(|| true));
    assert_eq!(bg.peer_count_or_unknown(), -1, "unreadable is not zero");
    assert_eq!(android_peer_count(&bg), 0, "Kotlin has no unknown");
}

// ── the registration wait ────────────────────────────────────────────────

#[test]
fn a_slot_filled_late_within_the_cap_still_syncs() {
    let fake = Fake::default();
    fake.0.running.store(true, Ordering::SeqCst);
    let root = workspace_with_peers(1);
    let bg = Arc::new(BgSync::new());
    let late = Arc::clone(&bg);
    let (transport, path) = (fake.clone(), root.path().to_path_buf());
    let setup = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        late.register(Arc::new(transport), path, Arc::new(|| true));
    });
    let result = drive(&bg, 3_000, RegistrationWait::Wait);
    setup.join().expect("setup");
    assert_eq!(result.outcome, BgOutcome::Synced);
}

#[test]
fn a_registration_after_the_cap_is_transport_not_ready() {
    let fake = Fake::default();
    fake.0.running.store(true, Ordering::SeqCst);
    let root = workspace_with_peers(1);
    let bg = Arc::new(BgSync::new());
    let late = Arc::clone(&bg);
    let (transport, path) = (fake.clone(), root.path().to_path_buf());
    let setup = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(900));
        late.register(Arc::new(transport), path, Arc::new(|| true));
    });
    let started = Instant::now();
    let result = drive(&bg, 200, RegistrationWait::Wait);
    assert!(started.elapsed() >= Duration::from_millis(200));
    assert_eq!(result.outcome, BgOutcome::TransportNotReady);
    assert!(!result.started_transport);
    assert_eq!(result.traffic, None);
    setup.join().expect("setup");
}

/// Android: a cold WorkManager process never boots Tauri, so waiting would
/// burn the whole cap on a registration that never comes.
#[test]
fn dont_wait_returns_no_transport_immediately() {
    let bg = BgSync::new();
    let started = Instant::now();
    let result = drive(&bg, 5_000, RegistrationWait::DontWait);
    assert!(started.elapsed() < Duration::from_millis(500));
    assert_eq!(result.outcome, BgOutcome::NoTransport);
    assert_eq!(result.traffic, None);
}

#[test]
fn a_disabled_slot_is_no_transport_immediately_even_when_waiting() {
    let bg = BgSync::new();
    bg.mark_disabled(DisableReason::Config);
    let started = Instant::now();
    let result = drive(&bg, 5_000, RegistrationWait::Wait);
    assert!(started.elapsed() < Duration::from_millis(500));
    assert_eq!(result.outcome, BgOutcome::NoTransport);
    assert!(!result.started_transport);
}

// ── what the pass does ───────────────────────────────────────────────────

#[test]
fn running_with_zero_peers_is_nothing_pending() {
    let fake = Fake::default();
    fake.0.running.store(true, Ordering::SeqCst);
    let root = workspace_with_peers(0);
    let bg = registered(&fake, root.path(), Arc::new(|| true));
    let result = drive(&bg, 2_000, RegistrationWait::Wait);
    assert_eq!(result.outcome, BgOutcome::NothingPending);
    assert!(result.outcome.succeeded());
    assert_eq!(fake.0.requests.load(Ordering::SeqCst), 0, "no pass queued");
}

/// An unreadable list is unknown, not zero: the pass runs.
#[test]
fn an_unreadable_peers_file_still_runs_the_pass() {
    let fake = Fake::default();
    fake.0.running.store(true, Ordering::SeqCst);
    let root = tempfile::tempdir().expect("tempdir");
    let path = workspace_peers_path(root.path());
    std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
    std::fs::write(&path, "{ not json").expect("write");
    let bg = registered(&fake, root.path(), Arc::new(|| true));
    let result = drive(&bg, 2_000, RegistrationWait::Wait);
    assert_eq!(result.outcome, BgOutcome::Synced);
    assert_eq!(fake.0.requests.load(Ordering::SeqCst), 1);
}

#[test]
fn a_pass_that_never_drains_times_out_with_its_counts() {
    let fake = Fake::default();
    fake.0.running.store(true, Ordering::SeqCst);
    fake.0.stalled.store(true, Ordering::SeqCst);
    let root = workspace_with_peers(1);
    let bg = registered(&fake, root.path(), Arc::new(|| true));
    let started = Instant::now();
    let result = drive(&bg, 250, RegistrationWait::Wait);
    assert!(started.elapsed() >= Duration::from_millis(250));
    assert_eq!(result.outcome, BgOutcome::TimedOut);
    assert!(!result.outcome.succeeded());
    assert!(
        result.traffic.is_some(),
        "the transport was up: counts exist"
    );
}

/// Somebody else's pass finishing is not ours finishing.
#[test]
fn a_pass_completed_by_somebody_else_does_not_settle_ours() {
    let fake = Fake::default();
    fake.0.running.store(true, Ordering::SeqCst);
    fake.0.stalled.store(true, Ordering::SeqCst);
    fake.0.requests.store(6, Ordering::SeqCst);
    fake.0.completed.store(6, Ordering::SeqCst);
    let root = workspace_with_peers(1);
    let bg = registered(&fake, root.path(), Arc::new(|| true));
    let result = drive(&bg, 200, RegistrationWait::Wait);
    assert_eq!(result.outcome, BgOutcome::TimedOut, "our pass is #7");
}

/// A completed pass is not a settled device: an inbound push holds the window.
#[test]
fn an_inbound_serve_holds_the_window_open() {
    let fake = Fake::default();
    fake.0.running.store(true, Ordering::SeqCst);
    fake.0.inbound.store(1, Ordering::SeqCst);
    let root = workspace_with_peers(1);
    let bg = registered(&fake, root.path(), Arc::new(|| true));
    let state = Arc::clone(&fake.0);
    let release = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(250));
        state.inbound.store(0, Ordering::SeqCst);
    });
    let started = Instant::now();
    let result = drive(&bg, 3_000, RegistrationWait::Wait);
    release.join().expect("release");
    assert!(started.elapsed() >= Duration::from_millis(250));
    assert_eq!(result.outcome, BgOutcome::Synced);
}

/// `is_running()` guarantees `sync_now_seq() != 0`; a runtime torn down in
/// between is a transport that is not usable, not a pass that finished.
#[test]
fn a_runtime_that_cannot_queue_a_pass_is_not_ready() {
    let fake = Fake::default();
    fake.0.running.store(true, Ordering::SeqCst);
    fake.0.unqueueable.store(true, Ordering::SeqCst);
    let root = workspace_with_peers(1);
    let bg = registered(&fake, root.path(), Arc::new(|| true));
    let started = Instant::now();
    let result = drive(&bg, 5_000, RegistrationWait::Wait);
    assert!(started.elapsed() < Duration::from_millis(500), "no waiting");
    assert_eq!(result.outcome, BgOutcome::TransportNotReady);
}

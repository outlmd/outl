//! The verdict a window gives once its pass has settled, and the reason a
//! slot has no transport.
//!
//! The first half is "did anyone answer": the catch-up drain counts a pass
//! done once every dial has succeeded **or failed**, so a pass that completed
//! says nothing about whether a peer was reached. The second half is what the
//! peer count says about a transport that never came up.

use std::collections::BTreeSet;
use std::sync::Mutex;

use super::*;

/// The fake's outbound dials: ids on the wire, like the real ledger.
#[derive(Default)]
pub(super) struct Dials {
    begun: AtomicU64,
    running: Mutex<BTreeSet<u64>>,
    /// `mark` begins a dial that never ends right after it reads the mark,
    /// which models a redial starting as the pass settles.
    on_mark: AtomicBool,
}

impl Dials {
    fn begin(&self) -> u64 {
        let id = self.begun.fetch_add(1, Ordering::SeqCst) + 1;
        self.running.lock().expect("dials").insert(id);
        id
    }

    fn end(&self, id: u64) {
        self.running.lock().expect("dials").remove(&id);
    }

    pub(super) fn mark(&self) -> u64 {
        let mark = self.begun.load(Ordering::SeqCst);
        if self.on_mark.load(Ordering::SeqCst) {
            self.begin();
        }
        mark
    }

    pub(super) fn begun_by(&self, mark: u64) -> usize {
        self.running.lock().expect("dials").range(..=mark).count()
    }
}

/// A running transport whose forced pass completes without reaching a peer,
/// like a pass over paired devices that are all offline.
fn reaches_nobody() -> Fake {
    let fake = Fake::default();
    fake.0.running.store(true, Ordering::SeqCst);
    fake.0.reaches_nobody.store(true, Ordering::SeqCst);
    fake
}

// ── Unreachable ──────────────────────────────────────────────────────────

/// The core of it: a settled pass with nobody reached is a failure, and is
/// decided at once when no dial is left to wait for.
#[test]
fn a_pass_that_reaches_nobody_is_unreachable_never_synced() {
    let fake = reaches_nobody();
    let root = workspace_with_peers(1);
    let bg = registered(&fake, root.path(), Arc::new(|| true));

    let started = Instant::now();
    let result = drive(&bg, 5_000, RegistrationWait::Wait);

    assert_eq!(result.outcome, BgOutcome::Unreachable);
    assert!(!result.outcome.succeeded(), "iOS must not be told success");
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "no dial in flight, so there is nothing to wait for"
    );
    assert_eq!(fake.0.requests.load(Ordering::SeqCst), 1, "the pass ran");
    let traffic = result.traffic.expect("the transport was up: counts exist");
    assert_eq!(traffic.peers_reached, 0);
    assert_eq!(traffic.ops_received, 0);
}

/// A dial that started during the pass is still on the wire when it settles,
/// and the peer answers a moment later. That window reached a peer, so it is
/// `Synced`. (The cold-launch race itself, a boot dial running when the pass
/// starts, is closed by the pass joining that dial.)
#[test]
fn a_dial_still_running_when_the_pass_settles_that_reaches_a_peer_is_synced() {
    let fake = reaches_nobody();
    let dial = fake.0.dials.begin();
    let root = workspace_with_peers(1);
    let bg = registered(&fake, root.path(), Arc::new(|| true));

    // The pass drains ~20 ms after it is accepted; the peer lands well after.
    let landing = Arc::clone(&fake.0);
    let lander = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        landing.peers.store(1, Ordering::SeqCst);
        landing.dials.end(dial);
    });

    let started = Instant::now();
    let result = drive(&bg, 5_000, RegistrationWait::Wait);
    lander.join().expect("lander thread");

    assert_eq!(result.outcome, BgOutcome::Synced);
    assert!(
        started.elapsed() >= Duration::from_millis(150),
        "the verdict waited for the dial that was still running"
    );
    assert!(started.elapsed() < Duration::from_secs(2), "and no longer");
    assert_eq!(result.traffic.expect("counts").peers_reached, 1);
}

/// A dial from before the settle that never lands is bounded by the window.
/// It must not turn into a hang, and the verdict is still `Unreachable`.
#[test]
fn a_dial_from_before_the_settle_that_never_lands_ends_at_the_deadline() {
    let fake = reaches_nobody();
    fake.0.dials.begin();
    let root = workspace_with_peers(1);
    let bg = registered(&fake, root.path(), Arc::new(|| true));

    let started = Instant::now();
    let result = drive(&bg, 300, RegistrationWait::Wait);

    assert!(started.elapsed() >= Duration::from_millis(300), "the cap");
    assert!(started.elapsed() < Duration::from_secs(2));
    assert_eq!(result.outcome, BgOutcome::Unreachable);
    assert!(!result.outcome.succeeded());
}

/// With every peer offline the catch-up loop keeps redialing, so a dial is
/// always starting. One that began after the pass settled is for a peer the
/// pass just failed, and waiting for it burns the whole cap for nothing.
#[test]
fn a_dial_begun_after_the_pass_settled_is_never_waited_for() {
    let fake = reaches_nobody();
    fake.0.dials.on_mark.store(true, Ordering::SeqCst);
    let root = workspace_with_peers(1);
    let bg = registered(&fake, root.path(), Arc::new(|| true));

    let started = Instant::now();
    let result = drive(&bg, 5_000, RegistrationWait::Wait);

    assert_eq!(result.outcome, BgOutcome::Unreachable);
    assert!(!result.outcome.succeeded());
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "decided when the pass settled, nowhere near the 5 s cap"
    );
}

/// A dial that ends without reaching anyone releases the verdict: waiting is
/// for a dial that may still land, not for the whole cap.
#[test]
fn a_dial_that_ends_without_a_peer_releases_the_verdict() {
    let fake = reaches_nobody();
    let dial = fake.0.dials.begin();
    let root = workspace_with_peers(1);
    let bg = registered(&fake, root.path(), Arc::new(|| true));

    let ending = Arc::clone(&fake.0);
    let ender = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        ending.dials.end(dial);
    });

    let started = Instant::now();
    let result = drive(&bg, 5_000, RegistrationWait::Wait);
    ender.join().expect("ender thread");

    assert_eq!(result.outcome, BgOutcome::Unreachable);
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "decided when the dial ended, not at the 5 s cap"
    );
}

/// An inbound serve counts as a peer reached: a phone behind carrier NAT is
/// only ever reached that way, and the pass it forced dialed nobody.
#[test]
fn a_peer_that_reached_us_keeps_the_window_synced() {
    let fake = reaches_nobody();
    fake.0.peers.store(1, Ordering::SeqCst);
    let root = workspace_with_peers(1);
    let bg = registered(&fake, root.path(), Arc::new(|| true));

    let result = drive(&bg, 2_000, RegistrationWait::Wait);

    assert_eq!(result.outcome, BgOutcome::Synced);
}

/// Nobody paired is a different answer from nobody reached: nothing to sync
/// with is a success, and it is decided before any pass is queued.
#[test]
fn zero_paired_peers_is_still_nothing_pending() {
    let fake = reaches_nobody();
    let root = workspace_with_peers(0);
    let bg = registered(&fake, root.path(), Arc::new(|| true));

    let result = drive(&bg, 2_000, RegistrationWait::Wait);

    assert_eq!(result.outcome, BgOutcome::NothingPending);
    assert!(result.outcome.succeeded());
    assert_eq!(fake.0.requests.load(Ordering::SeqCst), 0, "no pass queued");
}

// ── why a slot is disabled ───────────────────────────────────────────────

/// Only the config choice is a confirmed zero. Swift cancels its task
/// requests on a `0`, so a transient fault has to read as unknown.
#[test]
fn each_disable_reason_maps_to_its_peer_count() {
    for (reason, count) in [
        (DisableReason::Config, 0),
        (DisableReason::EndpointBusy, -1),
        (DisableReason::Failed, -1),
    ] {
        let bg = BgSync::new();
        bg.mark_disabled(reason);
        assert_eq!(bg.peer_count_or_unknown(), count, "{reason:?}");
        assert_eq!(ffi_peer_count_or_unknown(&bg), count, "{reason:?} over ffi");
    }
}

/// Android has no third state and reads unknown as zero; that is its
/// documented rule, and it must hold for a transient disable too.
#[test]
fn a_transient_disable_reads_as_zero_to_kotlin_only() {
    let bg = BgSync::new();
    bg.mark_disabled(DisableReason::EndpointBusy);
    assert_eq!(ffi_peer_count_or_unknown(&bg), -1);
    assert_eq!(android_peer_count(&bg), 0);
}

/// A window does not care why: no transport is a failure for every reason.
#[test]
fn every_disable_reason_is_a_failed_no_transport_window() {
    for reason in [
        DisableReason::Config,
        DisableReason::EndpointBusy,
        DisableReason::Failed,
    ] {
        let bg = BgSync::new();
        bg.mark_disabled(reason);
        let result = drive(&bg, 5_000, RegistrationWait::Wait);
        assert_eq!(result.outcome, BgOutcome::NoTransport, "{reason:?}");
        assert!(!result.outcome.succeeded(), "{reason:?}");
    }
}

/// A registered transport is read off `peers.json`, whatever disabled slots
/// there have been before.
#[test]
fn a_registered_transport_reports_the_peers_json_count() {
    let fake = Fake::default();
    let root = workspace_with_peers(2);
    let bg = BgSync::new();
    bg.mark_disabled(DisableReason::EndpointBusy);
    assert_eq!(bg.peer_count_or_unknown(), -1);

    bg.register(Arc::new(fake), root.path().to_path_buf(), Arc::new(|| true));

    assert_eq!(bg.peer_count_or_unknown(), 2);
}

/// Android's `backgroundSync(): Boolean` is `false` for `Unreachable`, and the
/// window is recorded under its serialized name.
#[test]
fn android_reports_false_when_no_peer_was_reached() {
    let fake = reaches_nobody();
    let root = workspace_with_peers(1);
    let dir = tempfile::tempdir().expect("tempdir");
    let bg = registered(&fake, root.path(), Arc::new(|| true));
    bg.log().set_dir(dir.path().to_path_buf());

    assert!(!android_background_sync(&bg));

    let recorded = window_log::read(dir.path());
    assert_eq!(recorded.len(), 1);
    assert_eq!(recorded[0].outcome, BgOutcome::Unreachable);
}

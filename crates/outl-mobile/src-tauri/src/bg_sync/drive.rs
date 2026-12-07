//! The forced-sync core of one background window.
//!
//! [`drive_sync`] is the only function here that talks to a transport, and
//! it answers one question: **how did this window end?** Every answer is a
//! [`BgOutcome`], never a `bool`. The old shape returned `true` for "nothing
//! queued", which on a cold launch was the registered-but-not-started
//! transport, so iOS completed the task and suspended the app before a
//! single peer was dialed.
//!
//! The steps, all inside ONE `cap` deadline (the budget the OS gave the whole
//! window, not each step):
//!
//! 1. wait for the registration slot to leave `Pending` (a cold launch runs
//!    this before `setup` wired anything); a no-wait caller treats `Pending`
//!    as "no transport" at once;
//! 2. a `Disabled` slot is "no transport" at once;
//! 3. take the traffic baseline, and when the runtime is down ask the client
//!    to start it (this module never starts iroh itself);
//! 4. wait for the runtime to be up;
//! 5. a confirmed zero paired peers is "nothing pending";
//! 6. enqueue one **sequenced** forced pass;
//! 7. wait for *that* pass, and for the device to stop serving inbound pushes;
//! 8. only then decide `Synced` or `Unreachable`, from whether any peer was
//!    reached in the window.
//!
//! "Registered but not started" is never a success, and neither is a pass that
//! reached nobody.

use std::time::{Duration, Instant};

use outl_sync_iroh::TrafficSnapshot;
use serde::{Deserialize, Serialize};
use tracing::{info, warn};

use super::{peer_count_at, BgSync, BgTransport, SlotState, POLL_INTERVAL};

/// How one window ended. The codes are a wire contract with
/// `BackgroundSyncOutcome.swift` (a test reads that file and compares every
/// case), and the serialized names are what `bg-sync-windows.json` holds and
/// what the settings screen switches on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BgOutcome {
    /// A forced pass ran, settled, and a peer was reached in the window.
    Synced,
    /// The transport is up and there is nobody to sync with.
    NothingPending,
    /// The transport exists but did not come up (or is not usable) in time.
    TransportNotReady,
    /// There is no transport in this process, now or ever (iroh off, or an
    /// Android process nobody booted Tauri in).
    NoTransport,
    /// The pass ran but had not settled when the budget ended.
    TimedOut,
    /// iOS pulled the window before the pass finished. **Log only**: a run
    /// never returns it, the expiry handler writes it.
    Expired,
    /// The transport is up and at least one peer is paired, but no peer was
    /// reached in the window: every dial failed, or none landed in time. A
    /// pass that merely *completed* is not enough for `Synced`, because the
    /// catch-up drain counts a pass done once every dial has succeeded **or
    /// failed**.
    Unreachable,
}

impl BgOutcome {
    /// Every outcome, in code order.
    pub const ALL: [BgOutcome; 7] = [
        BgOutcome::Synced,
        BgOutcome::NothingPending,
        BgOutcome::TransportNotReady,
        BgOutcome::NoTransport,
        BgOutcome::TimedOut,
        BgOutcome::Expired,
        BgOutcome::Unreachable,
    ];

    /// The `Int32` Swift receives from `outl_ios_bg_window_run`.
    pub fn code(self) -> i32 {
        match self {
            BgOutcome::Synced => 0,
            BgOutcome::NothingPending => 1,
            BgOutcome::TransportNotReady => 2,
            BgOutcome::NoTransport => 3,
            BgOutcome::TimedOut => 4,
            BgOutcome::Expired => 5,
            BgOutcome::Unreachable => 6,
        }
    }

    /// The inverse of [`Self::code`]; `None` for a code outside the table.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn from_code(code: i32) -> Option<Self> {
        Self::ALL.into_iter().find(|o| o.code() == code)
    }

    /// Only two outcomes tell the OS the window did its job: a peer was reached
    /// and the pass settled, or there was nobody to be out of date with.
    pub fn succeeded(self) -> bool {
        matches!(self, BgOutcome::Synced | BgOutcome::NothingPending)
    }

    /// The serialized name, for the log line. A test holds it to serde's.
    pub fn as_str(self) -> &'static str {
        match self {
            BgOutcome::Synced => "synced",
            BgOutcome::NothingPending => "nothing_pending",
            BgOutcome::TransportNotReady => "transport_not_ready",
            BgOutcome::NoTransport => "no_transport",
            BgOutcome::TimedOut => "timed_out",
            BgOutcome::Expired => "expired",
            BgOutcome::Unreachable => "unreachable",
        }
    }
}

/// Whether to wait for the client to register its transport.
///
/// Each platform constructs exactly one of these.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum RegistrationWait {
    /// iOS: a cold background launch calls us before `setup` registered
    /// anything, but `setup` is on its way.
    Wait,
    /// Android: a cold WorkManager process never boots Tauri, so a `Pending`
    /// slot will stay `Pending`, and waiting would burn the cap for nothing.
    DontWait,
}

/// What a window moved, measured against the baseline taken just before the
/// transport was started or asked to sync.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrafficDelta {
    pub peers_reached: u32,
    pub ops_received: u64,
    pub ops_sent: u64,
}

/// The verdict plus what the window learned on the way to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowResult {
    pub outcome: BgOutcome,
    /// This window found the runtime down and asked for it to be started.
    pub started_transport: bool,
    /// `None` when the transport never came up: "unavailable", not zero.
    pub traffic: Option<TrafficDelta>,
}

impl WindowResult {
    /// A window that never got as far as a transport.
    pub fn without_transport(outcome: BgOutcome) -> Self {
        WindowResult {
            outcome,
            started_transport: false,
            traffic: None,
        }
    }

    /// What a run that panicked is recorded as.
    pub fn failed() -> Self {
        Self::without_transport(BgOutcome::TransportNotReady)
    }
}

/// Run one window against `bg`, polling every [`POLL_INTERVAL`].
///
/// `window` is the log handle (`0` for "none"): it is only used to tell the
/// log the transport was started, so a window that expires mid-run still
/// records it.
pub fn drive_sync(bg: &BgSync, cap: Duration, wait: RegistrationWait, window: u64) -> WindowResult {
    drive_sync_polling(bg, cap, wait, window, POLL_INTERVAL)
}

/// [`drive_sync`] with the poll interval spelled out, so a test does not pay
/// 250 ms per probe.
pub fn drive_sync_polling(
    bg: &BgSync,
    cap: Duration,
    wait: RegistrationWait,
    window: u64,
    poll: Duration,
) -> WindowResult {
    let deadline = Instant::now() + cap;

    let reg = match await_registration(bg, deadline, wait, poll) {
        Ok(reg) => reg,
        Err(outcome) => return WindowResult::without_transport(outcome),
    };
    let transport = &*reg.transport;

    // The baseline comes before the start request on purpose: a start that
    // dials every peer at once is part of what this window achieved.
    let since = Instant::now();
    let baseline = transport.traffic();
    let mut started_transport = false;
    if !transport.is_running() {
        started_transport = true;
        bg.log().note_started_transport(window);
        if (reg.request_start)() {
            info!("bg-sync: transport is down, asked for it to start");
        } else {
            info!("bg-sync: transport is down and its start was already released; waiting");
        }
    }
    let ended = |outcome| WindowResult {
        outcome,
        started_transport,
        traffic: Some(traffic_delta(transport, baseline, since)),
    };

    if !wait_until(remaining(deadline), poll, || transport.is_running()) {
        // It never came up, so there is nothing to measure: no counts rather
        // than a zero that reads as "looked and found nothing".
        info!("bg-sync: transport still not running when the window ended");
        return WindowResult {
            outcome: BgOutcome::TransportNotReady,
            started_transport,
            traffic: None,
        };
    }

    // A confirmed zero, not an unreadable file: an unknown count must not
    // cost a window that could have synced.
    if peer_count_at(&reg.workspace_root) == Some(0) {
        info!("bg-sync: no paired peers, nothing to sync");
        return ended(BgOutcome::NothingPending);
    }

    // Sequenced, NOT "snapshot the counter and wait for it to move": the
    // counter is global, and a concurrent foreground `syncNow()` would
    // satisfy that weaker predicate while our own request was still queued.
    let seq = transport.sync_now_seq();
    if seq == 0 {
        // `is_running()` is true, and while it is, `sync_now_seq` does not
        // return 0, so this is a runtime torn down between the two calls.
        // Nothing was enqueued and nothing will complete, which is a
        // transport that is not usable, not a pass that finished.
        warn!("bg-sync: runtime reported up but nothing could be queued");
        return ended(BgOutcome::TransportNotReady);
    }
    let settled = wait_until(remaining(deadline), poll, || {
        // Our own request drained, AND nobody is mid-push through us.
        //
        // `inbound_serves()` counts ONLY responder-side exchanges. Waiting on
        // our outbound dials as well made the predicate unreachable exactly
        // when the device was worst off: a dial to an unreachable peer costs
        // 15s (5s direct + 10s relay) while the catch-up loop starts another
        // every 8s, so with one peer offline the outbound set is never empty.
        // On device that read as `window elapsed before pass #107 settled`,
        // the full cap burned on a condition that could not become true,
        // which iOS repays by granting fewer windows.
        //
        // Our dials do not need the wait here: the pass joins the dial that
        // was already running to each peer, so `completed_sync_passes() >= seq`
        // covers the pass we asked for, and one hung on a dead peer will not
        // land inside any window. An inbound serve is the half worth holding
        // the OS open for: someone else's ops, seconds from the durable-ingest
        // confirmation that stops them being re-sent.
        transport.completed_sync_passes() >= seq && transport.inbound_serves() == 0
    });
    if !settled {
        info!("bg-sync: window elapsed before pass #{seq} settled");
        return ended(BgOutcome::TimedOut);
    }

    // A pass that completed says its dial cycle ended, not that anyone
    // answered: with every peer offline each dial fails and the pass is still
    // "done". So the verdict comes from the traffic counters. The pass joined
    // every dial that was running when it started, so what can still be on the
    // wire was begun during it: hold the verdict for those, up to the
    // deadline, and for those only. A dial begun after this mark is a
    // catch-up redial or gossip to a peer the pass just failed, and waiting
    // for it burns the cap on a condition that never becomes true.
    // `outbound_dials_begun_by` only ever postpones "unreachable"; it never
    // decides "settled", for the reason above.
    let mark = transport.outbound_dial_mark();
    let reached = || transport.peers_reached_since(since) > 0;
    wait_until(remaining(deadline), poll, || {
        reached() || transport.outbound_dials_begun_by(mark) == 0
    });
    if reached() {
        info!("bg-sync: forced pass #{seq} completed, returning window early");
        ended(BgOutcome::Synced)
    } else {
        info!("bg-sync: pass #{seq} settled but no peer was reached");
        ended(BgOutcome::Unreachable)
    }
}

/// Step 1 and 2: the registration, or the outcome that says why there is none.
fn await_registration(
    bg: &BgSync,
    deadline: Instant,
    wait: RegistrationWait,
    poll: Duration,
) -> Result<super::Registration, BgOutcome> {
    if wait == RegistrationWait::Wait {
        wait_until(remaining(deadline), poll, || !bg.is_pending());
    }
    match bg.state() {
        SlotState::Registered(reg) => Ok(reg),
        SlotState::Disabled(_) => Err(BgOutcome::NoTransport),
        SlotState::Pending => Err(match wait {
            // Setup never got as far as deciding, in the whole window.
            RegistrationWait::Wait => BgOutcome::TransportNotReady,
            RegistrationWait::DontWait => BgOutcome::NoTransport,
        }),
    }
}

/// What the transport moved since `baseline`, and how many peers answered
/// since `since`. Saturating: the counters are the transport's, not ours.
fn traffic_delta(
    transport: &dyn BgTransport,
    baseline: TrafficSnapshot,
    since: Instant,
) -> TrafficDelta {
    let now = transport.traffic();
    TrafficDelta {
        peers_reached: u32::try_from(transport.peers_reached_since(since)).unwrap_or(u32::MAX),
        ops_received: now.ops_received.saturating_sub(baseline.ops_received),
        ops_sent: now.ops_sent.saturating_sub(baseline.ops_sent),
    }
}

/// What is left of the window's budget.
fn remaining(deadline: Instant) -> Duration {
    deadline.saturating_duration_since(Instant::now())
}

/// Poll `probe` every `poll` until it returns `true` or `cap` elapses.
/// Returns whether the probe fired (`false` = timed out).
///
/// Kept separate from [`drive_sync`] so the early-exit/timeout contract is
/// testable without a live transport. The probe runs at least once, even with
/// a `cap` of zero.
pub fn wait_until(cap: Duration, poll: Duration, probe: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + cap;
    loop {
        if probe() {
            return true;
        }
        let now = Instant::now();
        if now >= deadline {
            return false;
        }
        // Never oversleep the deadline on the last iteration.
        std::thread::sleep(poll.min(deadline - now));
    }
}

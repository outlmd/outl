//! Background-sync bridge for the mobile clients' background windows.
//!
//! Both mobile OSes stop running the app shortly after it leaves the
//! foreground — iOS by suspending the process and its sockets, Android by
//! freezing the cached process — so neither has continuous background P2P.
//! What each *does* offer is a bounded window in which the app may run, and
//! in that window somebody has to **actively** drive a sync pass instead of
//! waiting for a catch-up tick that will not arrive.
//!
//! That "somebody" is this module, in three parts:
//!
//! - [`drive`] runs one window and answers how it ended ([`BgOutcome`]);
//! - [`window_log`] records every window in `bg-sync-windows.json`;
//! - this file owns the registration slot the two meet in, and the exported
//!   symbols the platforms call.
//!
//! | Operation | iOS symbol (C ABI) | Android symbol (JNI) |
//! |---|---|---|
//! | open a window record | `outl_ios_bg_window_begin` | (internal) |
//! | run the window, close the record | `outl_ios_bg_window_run` | `NativeSync.backgroundSync` |
//! | the OS pulled the window | `outl_ios_bg_window_expired` | — |
//! | paired-peer count | `outl_ios_peer_count_or_unknown` | `NativeSync.peerCount` |
//! | the app is back in the foreground | `outl_ios_sync_resumed` | `NativeSync.syncResumed` |
//!
//! **A cold background launch is the case this is built for.** iOS usually
//! launches the app *for* the task, and calls in before `setup` has wired
//! anything. The transport is then registered (in `setup`) but **not started**:
//! it starts only after the workspace opener finished and the first-paint gate
//! opened, which is the memory gate that keeps a first sync from running
//! beside a replay. A window therefore waits for the registration, asks the
//! client to start the transport (never starting iroh itself), waits for it to
//! be up, and only then runs a pass. The first version returned "done" for a
//! registered-but-not-started transport, and iOS suspended the app before a
//! peer was dialed.
//!
//! **The peer count is three-valued.** `-1` is unknown (nothing registered yet,
//! `peers.json` unreadable, or the transport failed to come up for a reason a
//! relaunch may fix), `0` is a confirmed zero (the config selects the file
//! transport, or the list is empty), and a positive number is the count. The
//! schedulers gate *scheduling itself* on having someone to sync with, and
//! reading "unknown" as zero cancelled the schedule on exactly the launches
//! that had no answer yet. A busy endpoint or a build error is unknown, never
//! zero: Swift answers a zero by cancelling its task requests, so one transient
//! failure would have ended background sync until the user paired again.
//!
//! **iOS takes its cap from the caller; Android cannot, so it doesn't.**
//! Every iOS window knows a different ceiling and the flush's is only knowable
//! at runtime (`UIApplication.backgroundTimeRemaining` is a report, not a
//! promise), so Swift passes the number and Rust clamps it. The cap bounds the
//! whole window: registration wait, transport start and pass together. Android
//! exposes no equivalent — a `Worker` learns it is out of time through
//! `isStopped`, never as a countdown — so it keeps [`SYNC_WINDOW`]. Android
//! also does not wait for a registration: a cold WorkManager process never
//! boots Tauri, so a slot that is empty stays empty.
//!
//! The pass is **sequenced** ([`BgTransport::sync_now_seq`]) and polled every
//! [`POLL_INTERVAL`] until that pass — not merely *some* pass — has completed
//! and no inbound push is mid-flight, then the unused window goes back to the
//! OS (both schedulers reward short tasks with more frequent grants). The
//! counter is global and the foreground fires `syncNow()` on a 3s timer, so
//! "wait for it to move" ends a flush on somebody else's pass with its own
//! still queued. The reasoning is in [`drive`].
//!
//! Everything here is deliberately panic-free, because a panic must never
//! unwind across the C ABI into Swift, nor across the JNI boundary into
//! Kotlin — both abort the process. No `unwrap`/`expect`, `parking_lot` locks
//! don't poison, and every exported function is a one-line wrapper over a
//! helper that runs inside [`guarded`].
//!
//! **Why the exported symbols are `cfg`-gated but the bodies are not.**
//! Neither platform should compile the other's surface: the C symbols are
//! dead weight in an Android `.so`, and the JNI symbols cannot even be
//! *declared* without the `jni` crate, which is an Android-only dependency.
//! The logic, however, is identical on both, so it stays unconditional —
//! which is also what keeps it covered by the host test suite, where neither
//! platform's exports exist. An export is a call and nothing else: a body that
//! only an iOS build can compile is a body no host test can reach.
//!
//! **State lives in a [`BgSync`], and the process has one.** Tests build their
//! own, so none of them touches a process global (root `CLAUDE.md`
//! invariant 9: how does a test get its own copy).

// …and because neither platform's exports exist on a host build, the shared
// bodies they wrap have no non-test caller there. That is the design, not an
// oversight, so silence `dead_code` for this module on host targets only —
// both real targets still report it.
#![cfg_attr(not(any(target_os = "ios", target_os = "android")), allow(dead_code))]

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use outl_sync_iroh::{workspace_peers_path, IrohSyncTransport, PeersStore, TrafficSnapshot};
use parking_lot::Mutex;
use tracing::warn;

mod console;
mod drive;
mod resume;
#[cfg(test)]
mod tests;
pub(crate) mod window_log;

use drive::{drive_sync, BgOutcome, RegistrationWait, WindowResult};
use window_log::{WindowKind, WindowLog};

/// Upper bound for an Android window (the expedited job, guaranteed at least a
/// minute of runtime).
///
/// Cross-network iroh connects can take ~20s (multipath) and this stays under
/// that budget. With early-exit it is a *cap*, not the typical duration — a
/// same-LAN pass returns in a couple of seconds.
///
/// iOS has no equivalent constant: each of its windows passes its own ceiling
/// through `outl_ios_bg_window_run`.
#[cfg_attr(target_os = "ios", allow(dead_code))]
const SYNC_WINDOW: Duration = Duration::from_secs(20);

/// How often a window re-checks what it is waiting for.
const POLL_INTERVAL: Duration = Duration::from_millis(250);

/// Bounds a caller-supplied cap ([`clamp_cap`]).
///
/// The floor keeps a `0` (or a Swift arithmetic slip on an already-expired
/// budget) from degrading the wait into a bare poll that reports every window
/// as unfinished. The ceiling is the real safety property: this runs on a
/// thread the OS is about to reclaim, and no background budget on either
/// platform is worth blocking for a minute, so a wrong argument can waste at
/// most that.
///
/// Unconditional even though only iOS supplies a budget to clamp, because it
/// is core, not an export — see the module doc. Gating it `not(android)` read
/// as tidy and broke `--all-targets` for `aarch64-linux-android`: the `lib
/// test` target compiles for the *platform*, so the test below vanished its
/// own subject. Per-target dead code is a warning; a missing symbol is a
/// build failure.
#[cfg_attr(target_os = "android", allow(dead_code))]
const CAP_BOUNDS: std::ops::RangeInclusive<u64> = 1..=60;

/// What a window needs from the transport, and nothing more.
///
/// A trait so a test can drive the whole window against a fake whose every
/// answer it controls. [`IrohSyncTransport`] is the only implementation that
/// touches the concrete type; the methods are the inherent ones, not the
/// `SyncTransport` trait's fire-and-forget `sync_now`, which is exactly the
/// thing that cannot be waited on correctly.
pub(crate) trait BgTransport: Send + Sync {
    /// The iroh runtime is up and serving.
    fn is_running(&self) -> bool;
    /// Enqueue a forced pass and return its sequence number; `0` = nothing was
    /// enqueued.
    fn sync_now_seq(&self) -> u64;
    /// Forced passes that have completed so far.
    fn completed_sync_passes(&self) -> u64;
    /// Inbound exchanges being served right now.
    fn inbound_serves(&self) -> usize;
    /// Cumulative ops moved.
    fn traffic(&self) -> TrafficSnapshot;
    /// Distinct peers that completed an exchange at or after `since`.
    fn peers_reached_since(&self, since: Instant) -> usize;
    /// The id of the last outbound dial begun.
    fn outbound_dial_mark(&self) -> u64;
    /// Outbound dials begun at or before `mark` that are still on the wire.
    /// It may only hold back a verdict of "no peer was reached"; it never
    /// says the device is settled.
    fn outbound_dials_begun_by(&self, mark: u64) -> usize;
    /// Signal that the network may have changed; `false` when not running.
    fn resume_network(&self) -> bool;
}

impl BgTransport for IrohSyncTransport {
    fn is_running(&self) -> bool {
        IrohSyncTransport::is_running(self)
    }
    fn sync_now_seq(&self) -> u64 {
        IrohSyncTransport::sync_now_seq(self)
    }
    fn completed_sync_passes(&self) -> u64 {
        IrohSyncTransport::completed_sync_passes(self)
    }
    fn inbound_serves(&self) -> usize {
        IrohSyncTransport::inbound_serves(self)
    }
    fn traffic(&self) -> TrafficSnapshot {
        IrohSyncTransport::traffic(self)
    }
    fn peers_reached_since(&self, since: Instant) -> usize {
        IrohSyncTransport::peers_reached_since(self, since)
    }
    fn outbound_dial_mark(&self) -> u64 {
        IrohSyncTransport::outbound_dial_mark(self)
    }
    fn outbound_dials_begun_by(&self, mark: u64) -> usize {
        IrohSyncTransport::outbound_dials_begun_by(self, mark)
    }
    fn resume_network(&self) -> bool {
        IrohSyncTransport::resume_network(self)
    }
}

/// Asks the client to start the transport; `true` when this call was what
/// released it (or will, once it can), `false` when its start had already run.
pub(crate) type StartRequest = Arc<dyn Fn() -> bool + Send + Sync>;

/// What a window needs from the live app: the transport (to observe and
/// force a sync), the workspace root (to read the paired peer list off
/// `peers.json` — the on-disk file is the source of truth; the transport's
/// in-memory store is a boot-time snapshot that pairing after boot does not
/// refresh) and the way to ask for the transport to be started.
#[derive(Clone)]
pub(crate) struct Registration {
    pub(crate) transport: Arc<dyn BgTransport>,
    pub(crate) workspace_root: PathBuf,
    pub(crate) request_start: StartRequest,
}

/// Why `setup` left the slot without a transport.
///
/// A window treats every reason alike (no transport, a failure), but the peer
/// count does not: only [`Self::Config`] is a durable "there will never be
/// iroh here", which is the only thing allowed to read as a confirmed zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DisableReason {
    /// The config selects the file transport. A user's choice, not a fault.
    Config,
    /// Another process on this device holds the endpoint. May not hold on the
    /// next launch.
    EndpointBusy,
    /// The data dir, the identity or the peer store could not be set up.
    Failed,
}

/// Where the process is in deciding whether it has a transport.
#[derive(Clone)]
pub(crate) enum SlotState {
    /// `setup` has not decided yet. Every cold launch starts here.
    Pending,
    /// `setup` decided there will be no transport in this process, for the
    /// stated reason. Final for the process, but only [`DisableReason::Config`]
    /// is final for the install.
    Disabled(DisableReason),
    /// The transport exists. It may not be running.
    Registered(Registration),
}

/// The registration slot and the window log, as one unit a test can own.
pub(crate) struct BgSync {
    slot: Mutex<SlotState>,
    log: WindowLog,
}

impl BgSync {
    pub(crate) fn new() -> Self {
        BgSync {
            slot: Mutex::new(SlotState::Pending),
            log: WindowLog::new(),
        }
    }

    /// Fill the slot. The last call wins, so a relaunch that re-wires replaces
    /// a stale handle instead of keeping the first one forever.
    pub(crate) fn register(
        &self,
        transport: Arc<dyn BgTransport>,
        workspace_root: PathBuf,
        request_start: StartRequest,
    ) {
        *self.slot.lock() = SlotState::Registered(Registration {
            transport,
            workspace_root,
            request_start,
        });
    }

    /// Record that there will be no transport, so a window does not wait for
    /// one.
    pub(crate) fn mark_disabled(&self, reason: DisableReason) {
        *self.slot.lock() = SlotState::Disabled(reason);
    }

    /// A copy of the slot, so no lock is held across a wait.
    pub(crate) fn state(&self) -> SlotState {
        self.slot.lock().clone()
    }

    pub(crate) fn is_pending(&self) -> bool {
        matches!(*self.slot.lock(), SlotState::Pending)
    }

    pub(crate) fn log(&self) -> &WindowLog {
        &self.log
    }

    /// Paired peers for the schedulers: `-1` unknown, `0` confirmed zero,
    /// otherwise the count. Read fresh from `<workspace>/.outl/peers.json` on
    /// every call — pairing and peer removal both write that file, so the
    /// count is current even for peers added after the transport booted.
    pub(crate) fn peer_count_or_unknown(&self) -> i32 {
        match self.state() {
            SlotState::Pending => -1,
            SlotState::Disabled(DisableReason::Config) => 0,
            // Not a confirmed zero: Swift cancels its requests on a `0`, and a
            // busy endpoint or a failed build may well work on the next launch.
            SlotState::Disabled(_) => -1,
            SlotState::Registered(reg) => peer_count_at(&reg.workspace_root)
                .map_or(-1, |n| i32::try_from(n).unwrap_or(i32::MAX)),
        }
    }
}

/// The process's one [`BgSync`].
fn global() -> &'static BgSync {
    static GLOBAL: OnceLock<BgSync> = OnceLock::new();
    GLOBAL.get_or_init(BgSync::new)
}

/// Hand the live transport to the background entry points. Called from
/// `iroh_sync::wire_iroh_transport`; the transport is **built but not
/// started** at this point, which is why `request_start` exists.
/// `IrohSyncTransport` is `Clone` (its handles are `Arc`-backed), so the clone
/// drives the same endpoint as `AppState.iroh`.
pub(crate) fn register(
    transport: &IrohSyncTransport,
    workspace_root: PathBuf,
    request_start: StartRequest,
) {
    global().register(Arc::new(transport.clone()), workspace_root, request_start);
}

/// `setup` decided there will be no transport in this process.
pub(crate) fn mark_disabled(reason: DisableReason) {
    global().mark_disabled(reason);
}

/// Where `bg-sync-windows.json` goes: the app local data dir, beside
/// `identity.key`. Set before the transport is built, so a window that ends
/// `NoTransport` is still recorded.
pub(crate) fn set_log_dir(dir: PathBuf) {
    global().log().set_dir(dir);
}

// ── iOS exports (C ABI, bound with `@_silgen_name` in Swift) ─────────────
//
// Each is one call into a helper below, which is compiled and tested on every
// target. Nothing else belongs in these bodies: this is the part no host build
// can type-check.

/// Open the record for one window and return its id (never `0`).
/// `kind` is a `BackgroundWindowKind` raw value.
///
/// Cheap, waits for nothing, and safe to call before Rust has registered the
/// transport. Swift binding: `@_silgen_name("outl_ios_bg_window_begin")`.
#[cfg(target_os = "ios")]
#[no_mangle]
pub extern "C" fn outl_ios_bg_window_begin(kind: u8) -> u64 {
    ffi_window_begin(global(), kind)
}

/// Run the window — wait for the registration, start the transport, force one
/// pass — for at most `seconds` (clamped to [`CAP_BOUNDS`]), close the record
/// and return a [`BgOutcome`] code.
///
/// **One symbol, not one per budget.** Each of the three windows knows its own
/// ceiling — the `BGProcessingTask`'s minutes, the `BGAppRefreshTask`'s ~30s,
/// and the flush's whatever-`backgroundTimeRemaining`-reports — and only the
/// last of those is even knowable at compile time.
///
/// Swift binding: `@_silgen_name("outl_ios_bg_window_run")`.
#[cfg(target_os = "ios")]
#[no_mangle]
pub extern "C" fn outl_ios_bg_window_run(window: u64, seconds: u32) -> i32 {
    ffi_window_run(global(), window, seconds)
}

/// iOS pulled the window: close its record as `expired`. Swift calls it only
/// from whichever of the expiry handler and the run's return reports first.
///
/// Swift binding: `@_silgen_name("outl_ios_bg_window_expired")`.
#[cfg(target_os = "ios")]
#[no_mangle]
pub extern "C" fn outl_ios_bg_window_expired(window: u64) {
    ffi_window_expired(global(), window)
}

/// Paired-peer count for the Swift scheduler: `-1` unknown, `0` confirmed zero.
///
/// Plain C ABI, no arguments, no pointers. Swift binding:
/// `@_silgen_name("outl_ios_peer_count_or_unknown")`.
#[cfg(target_os = "ios")]
#[no_mangle]
pub extern "C" fn outl_ios_peer_count_or_unknown() -> i32 {
    ffi_peer_count_or_unknown(global())
}

// ── Android exports (JNI, bound by `NativeSync` in Kotlin) ───────────────
//
// **DO NOT DELETE EITHER FUNCTION BELOW ON THE EVIDENCE OF A SEARCH.**
// They are declared in
// `gen/android/app/src/main/java/app/outl/mobile_app/NativeSync.kt` as
// `@JvmStatic external fun backgroundSync(): Boolean` and
// `@JvmStatic external fun peerCount(): Int`, and the JVM binds them by
// *mangling* the package, class and method name into the symbol the
// `.so` exports: `app.outl.mobile_app` + `NativeSync` + `backgroundSync`
// becomes `Java_app_outl_mobile_1app_NativeSync_backgroundSync` (the
// `_1` is the escaped `_` in `mobile_app`). Neither side spells the
// other's name in *code*, so the link is invisible to `rg`, to
// `cargo clippy`, to the Kotlin compiler and to every dead-code tool.
// What records it is this comment, the matching one in `NativeSync.kt`
// (which spells both symbols in full so a search from here lands
// there), and the mapping table in `docs/android-platform.md`.
//
// Live consumers: `SyncWorker.kt` calls `NativeSync.backgroundSync()`,
// and `OutlBackgroundSync.kt` gates both WorkManager schedules on
// `NativeSync.peerCount() > 0`. Delete, rename or move either function,
// or change this crate's package or the Kotlin class or method names,
// and Android background sync dies at runtime with an
// `UnsatisfiedLinkError` on first use, after a build that is green in
// every language and a test suite that cannot reach it.
// `proguard-rules.pro` keeps R8 from doing the same thing to the Kotlin
// half in release builds. The iOS set above is spelled out literally
// in Swift, so only this pair is unsearchable.
//
// Same core as iOS, entered differently. `backgroundSync` takes no budget
// (a `Worker` is never told one), so it runs for [`SYNC_WINDOW`], and it does
// NOT wait for a registration: WorkManager's cold process never boots Tauri,
// so a slot still `Pending` will stay so, and waiting would spend the cap on
// nothing. It returns `true` only for an outcome that means peers are up to
// date (`synced`, `nothing_pending`); everything else (no transport, not
// ready, timed out, no peer reachable) is `false`, and `SyncWorker` completes the job either
// way, since a retry would land in the same cold process. It records a window
// of kind `android`; in that cold process no log directory was ever set, so
// the record is skipped and only the log line remains.
//
// `peerCount` is `max(0, peer_count_or_unknown)`: Kotlin has no third state,
// and it asks while the app is in the foreground, when the slot is filled.
//
// The style follows `android_jni.rs` exactly: `EnvUnowned` + `with_env`
// (which wraps the body in `catch_unwind`) + [`jni::errors::LogErrorAndDefault`]
// (which logs, never throws). A thrown exception would surface inside
// `Worker.doWork()` and fail the job; a panic unwinding into the JVM would
// abort the process. Neither is an acceptable outcome for "we could not sync
// right now", so both degrade to the `Default` — `JNI_FALSE` / `0` — which
// every caller already reads as "nothing done".

/// Run one Android window, capped at [`SYNC_WINDOW`]. Called from
/// `SyncFlushWorker` (the went-to-background handover) and
/// `PeriodicSyncWorker`.
///
/// # Safety
///
/// Called by the JVM with a valid JNI env and class.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_app_outl_mobile_1app_NativeSync_backgroundSync<'local>(
    mut unowned_env: jni::EnvUnowned<'local>,
    _class: jni::objects::JClass<'local>,
) -> jni::sys::jboolean {
    unowned_env
        .with_env(|_env: &mut jni::Env| {
            Ok::<_, jni::errors::Error>(jbool(android_background_sync(global())))
        })
        .resolve::<jni::errors::LogErrorAndDefault>()
}

/// Paired-peer count for the Kotlin scheduler.
///
/// Returned as `jint` because Kotlin has no unsigned `Int`; an unknown count
/// reads `0`, which keeps the schedule off until the app is up.
///
/// # Safety
///
/// Called by the JVM with a valid JNI env and class.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_app_outl_mobile_1app_NativeSync_peerCount<'local>(
    mut unowned_env: jni::EnvUnowned<'local>,
    _class: jni::objects::JClass<'local>,
) -> jni::sys::jint {
    unowned_env
        .with_env(|_env: &mut jni::Env| Ok::<_, jni::errors::Error>(android_peer_count(global())))
        .resolve::<jni::errors::LogErrorAndDefault>()
}

/// `bool` → `jboolean`. JNI's boolean is a `u8` whose only valid values are
/// the two constants; casting the `bool` directly happens to work today,
/// which is exactly the kind of thing that stops working quietly.
#[cfg(target_os = "android")]
fn jbool(value: bool) -> jni::sys::jboolean {
    if value {
        jni::sys::JNI_TRUE
    } else {
        jni::sys::JNI_FALSE
    }
}

// ── The bodies the exports call (every target, host-tested) ──────────────

/// Run `body`, and answer `failure` if it panics. The one place a panic is
/// turned into a value before it can reach an FFI boundary.
fn guarded<T>(failure: T, body: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(body)).unwrap_or_else(|_| {
        warn!("bg-sync: a background-window helper panicked; answering its failure value");
        failure
    })
}

/// `outl_ios_bg_window_begin`. `0` only if opening the record panicked, which
/// every other helper treats as "no record".
#[cfg_attr(target_os = "android", allow(dead_code))]
fn ffi_window_begin(bg: &BgSync, kind: u8) -> u64 {
    guarded(0, || bg.log().begin(WindowKind::from_code(kind)))
}

/// `outl_ios_bg_window_run`. A panic answers `transport_not_ready` (code 2):
/// a window that failed must never read as a success, and the record is closed
/// as that same failure. An unknown `window` still runs the pass and records
/// nothing.
#[cfg_attr(target_os = "android", allow(dead_code))]
fn ffi_window_run(bg: &BgSync, window: u64, seconds: u32) -> i32 {
    run_guarded(bg, window, clamp_cap(seconds), RegistrationWait::Wait).code()
}

/// `outl_ios_bg_window_expired`.
#[cfg_attr(target_os = "android", allow(dead_code))]
fn ffi_window_expired(bg: &BgSync, window: u64) {
    guarded((), || bg.log().expired(window));
}

/// `outl_ios_peer_count_or_unknown`. A panic is `-1` (unknown), never `0`: a
/// zero cancels the schedule.
fn ffi_peer_count_or_unknown(bg: &BgSync) -> i32 {
    guarded(-1, || bg.peer_count_or_unknown())
}

/// `NativeSync.backgroundSync`: one window of kind `android`, no registration
/// wait. `true` only when peers are known to be up to date.
#[cfg_attr(target_os = "ios", allow(dead_code))]
fn android_background_sync(bg: &BgSync) -> bool {
    let window = guarded(0, || bg.log().begin(WindowKind::Android));
    run_guarded(bg, window, SYNC_WINDOW, RegistrationWait::DontWait).succeeded()
}

/// `NativeSync.peerCount`: Kotlin has no "unknown", so it reads as zero.
#[cfg_attr(target_os = "ios", allow(dead_code))]
fn android_peer_count(bg: &BgSync) -> i32 {
    ffi_peer_count_or_unknown(bg).max(0)
}

/// Drive the window and close its record, converting a panic into the failure
/// outcome (and closing the record as one) instead of unwinding.
fn run_guarded(bg: &BgSync, window: u64, cap: Duration, wait: RegistrationWait) -> BgOutcome {
    match catch_unwind(AssertUnwindSafe(|| run_window(bg, window, cap, wait))) {
        Ok(outcome) => outcome,
        Err(_) => {
            warn!("bg-sync: the window run panicked; reporting the transport as not ready");
            guarded((), || bg.log().finish(window, WindowResult::failed()));
            BgOutcome::TransportNotReady
        }
    }
}

fn run_window(bg: &BgSync, window: u64, cap: Duration, wait: RegistrationWait) -> BgOutcome {
    let result = drive_sync(bg, cap, wait, window);
    bg.log().finish(window, result);
    result.outcome
}

/// Turn a caller-supplied budget in seconds into a wait cap, bounded by
/// [`CAP_BOUNDS`]. Saturating, never panicking — the argument crosses an FFI
/// from Swift, so it is untrusted input, not a compile-time constant.
///
/// Unconditional for the reason in [`CAP_BOUNDS`]: it is pure core logic, and
/// its test has to find it on every target the test target is built for.
#[cfg_attr(target_os = "android", allow(dead_code))]
fn clamp_cap(seconds: u32) -> Duration {
    Duration::from_secs(u64::from(seconds).clamp(*CAP_BOUNDS.start(), *CAP_BOUNDS.end()))
}

/// Count the paired peers recorded in `<root>/.outl/peers.json`. `None` when
/// the file cannot be read: that is *unknown*, and the old "0 on error" is
/// exactly the confusion that cancelled schedules on a launch with no answer.
fn peer_count_at(root: &Path) -> Option<u32> {
    match PeersStore::load_or_default(&workspace_peers_path(root)) {
        Ok(store) => Some(u32::try_from(store.list().len()).unwrap_or(u32::MAX)),
        Err(e) => {
            warn!("bg-sync: peer count read failed: {e}");
            None
        }
    }
}

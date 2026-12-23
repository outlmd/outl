import BackgroundTasks
import Foundation
import Network
import OutlKit
import UIKit

/// Rust FFI, linked into the app's static library. The background window and
/// peer count symbols are defined in `src/bg_sync.rs`; their outcome and
/// kind codes are `BackgroundSyncOutcome` and `BackgroundWindowKind` in
/// OutlKit.
///
/// Opens the record for one window and returns an opaque id for it. `kind` is
/// a `BackgroundWindowKind` raw value. Cheap and does not wait for anything,
/// so it is safe to call before the Rust side has registered the transport.
@_silgen_name("outl_ios_bg_window_begin")
private func outlIosBgWindowBegin(_ kind: UInt8) -> UInt64

/// Runs the whole window and blocks until it ends or `seconds` elapses: wait
/// for the Rust registration, ask the transport to start, wait for it to be
/// up, then run one forced sync pass against every paired peer, early-exiting
/// the moment that pass lands. Returns a `BackgroundSyncOutcome` code and
/// closes the record.
///
/// `seconds` therefore bounds the registration wait and the transport start
/// as well as the pass, which is what a cold background launch needs: the
/// handler runs before any of that exists. One symbol for all three windows;
/// each caller knows its own ceiling and Rust clamps the argument, so an
/// expired budget or an arithmetic slip here cannot hang the thread.
///
/// Any code `BackgroundSyncOutcome` does not know is a failure.
@_silgen_name("outl_ios_bg_window_run")
private func outlIosBgWindowRun(_ window: UInt64, _ seconds: UInt32) -> Int32

/// Marks the record expired because iOS pulled the window. Call it only from
/// the caller that reported the expiry first; the later return of
/// `outlIosBgWindowRun` for the same window then leaves the record alone.
@_silgen_name("outl_ios_bg_window_expired")
private func outlIosBgWindowExpired(_ window: UInt64)

/// Number of paired peers, read fresh from `<workspace>/.outl/peers.json`.
///
/// Three-valued, and the difference matters: `-1` is unknown (the Rust side
/// has not registered yet, which is every cold background launch, or the file
/// could not be read), `0` is a CONFIRMED zero, and anything above is the
/// count. Only `0` may be read as "no peers"; scheduling goes through
/// `PairedPeersHint` so that `-1` never looks like it.
@_silgen_name("outl_ios_peer_count_or_unknown")
private func outlIosPeerCountOrUnknown() -> Int32

/// Tells the sync transport the app is back: the foreground again, or a
/// network that returned or changed. Does not block, so it is safe on the main
/// thread. `SyncResumeTrigger` decides when to call it.
@_silgen_name("outl_ios_sync_resumed")
private func outlIosSyncResumed()

/// Background work for P2P sync.
///
/// iOS gives apps two kinds of opportunistic background windows; we use
/// both. Each identifier MUST be listed in Info.plist's
/// `BGTaskSchedulerPermittedIdentifiers`, and the matching `UIBackgroundModes`
/// (`fetch` / `processing`) must be declared, or `register`/`submit` fail.
///
/// - `app.outl.mobile-app.refresh` — a short `BGAppRefreshTask`. A handful
///   of windows a day, ~30s each. Drives a forced sync pass capped at
///   [`refreshWindowSeconds`] so even the cheap windows pull fresh ops
///   instead of being wasted on a bare reschedule.
/// - `app.outl.mobile-app.sync` — a longer `BGProcessingTask` that requires
///   network connectivity. iOS grants it when the device is on Wi-Fi (often
///   charging) and it can run for minutes — enough for an iroh pull/push to
///   complete.
///
/// There is **no continuous background P2P on iOS**: the system suspends the
/// app's sockets shortly after it leaves the foreground. These tasks are the
/// only sanctioned way to sync while the app is closed, and the OS — not us —
/// decides when they fire.
///
/// They are also the wrong tool for the *handover*. Neither one covers the
/// exchange already in flight when the user locks the screen — both are
/// requests for a window minutes or hours from now. That gap is
/// [`flushOnBackground`], a `beginBackgroundTask` assertion that keeps the
/// process (and its sockets) alive for one last forced pass. Three pieces,
/// three jobs: flush what is running, refresh cheaply and often, sync deeply
/// when the device is idle on Wi-Fi.
///
/// How the sync actually happens: iOS usually launches the app COLD for one
/// of these tasks, so the handler runs before the Tauri `setup` hook has
/// registered the transport with the Rust side. The handlers therefore never
/// assume Rust is ready:
///
/// 1. **Reschedule first.** Arming the next window depends only on Swift
///    state (see `PairedPeersHint`), so the chain of windows survives a
///    window in which Rust was not ready yet.
/// 2. **Open a window record, then block in one FFI call.**
///    `outlIosBgWindowRun` waits for the registration, starts the transport,
///    waits for it to be up and runs the forced pass, then returns an outcome
///    code. It runs on a background queue, bounded by the window's cap.
/// 3. **Report what actually happened.** The code goes through
///    `BackgroundSyncOutcome`, and iOS is told `success: true` ONLY for a
///    pass that synced or found nothing to send. A transport that was not
///    ready, a missing one, a timeout and any code this build does not know
///    are failures: reporting them as success is how a window that did
///    nothing used to look productive.
///
/// The OS expiration handler and the FFI return race for the one completion
/// report; whichever comes first wins. If the expiry wins it also marks the
/// window record expired, and the FFI's later return changes nothing.
///
/// Scheduling is gated on having at least one paired peer: with zero peers a
/// background wake boots the whole app for nothing. The handlers are ALWAYS
/// registered (mandatory before the end of launch); only the `submit` is
/// conditional. The live peer count reads "unknown" until the Rust side has
/// registered, and a cold launch reads it before that happens, so the gate is
/// `PairedPeersHint` (the last known count, persisted) fed by the live count
/// whenever there is one. The schedule is re-armed on every
/// `didEnterBackground` — which also arms it right after the user pairs
/// their first peer with the app open, no Rust→Swift bridge needed.
@objc(OutlBackgroundRefresh)
public final class OutlBackgroundRefresh: NSObject {

    /// Both must be listed in `BGTaskSchedulerPermittedIdentifiers` or
    /// `register` throws, and that list is spelled
    /// `$(PRODUCT_BUNDLE_IDENTIFIER).<suffix>` in `Info.plist` — so these
    /// derive from the same bundle id instead of repeating it. A preview
    /// build installed beside the real app therefore registers its own
    /// pair, which is also what keeps the two from being one scheduler
    /// entry the OS hands to whichever asked last.
    private static let refreshIdentifier = taskIdentifier("refresh")
    private static let syncIdentifier = taskIdentifier("sync")

    private static func taskIdentifier(_ suffix: String) -> String {
        let base = Bundle.main.bundleIdentifier ?? OutlFlavor.productionBundleId
        return "\(base).\(suffix)"
    }

    /// Floor, not a guarantee — iOS schedules when it can. Kept modest (15 min,
    /// not 1 h) so the scheduler has more latitude to grant a window; a larger
    /// floor is a self-imposed ceiling on how soon a background sync can run.
    private static let interval: TimeInterval = 15 * 60

    /// Cap for the WHOLE Rust call in a `BGAppRefreshTask`: the registration
    /// wait, the transport start and the pass together, not the pass alone.
    /// A cold launch spends the first part of the window before there is
    /// anything to sync, so the cap that fitted the pass by itself (12s) left
    /// nothing for it. The window is ~30s, and this leaves a reserve for the
    /// handler to report completion before iOS expires the task — an expired
    /// task is one iOS grants less often afterwards. The expiration handler
    /// stays the backstop if the device grants less than that.
    private static let refreshWindowSeconds: UInt32 = 25

    /// Cap for the whole Rust call in a `BGProcessingTask`, which iOS grants
    /// minutes for. Cross-network iroh connects can take ~20s (multipath) and
    /// a cold launch adds the registration wait in front of that; with
    /// early-exit this is a ceiling, not the typical duration.
    private static let processingWindowSeconds: UInt32 = 50

    /// The last known "is any peer paired", fed by every live count read here
    /// and consulted when the live count is unknown. Backed by the app's
    /// `UserDefaults`, which is readable on a cold background launch before
    /// the Rust side exists.
    private static let hint = PairedPeersHint()

    /// Single entry point called by `OutlBootstrap.+load` in `main.mm`.
    @objc public static func install() {
        guard #available(iOS 13.0, *) else { return }
        // Register the launch handlers SYNCHRONOUSLY, right here. Apple requires
        // every `BGTaskScheduler` handler to be registered before the app
        // finishes launching — otherwise a COLD background launch for that task
        // can't find its handler and iOS silently drops the window (the likely
        // cause of "doesn't sync while closed"). `register` needs no UIKit state
        // (only `submit`/scheduling touch app state), and `install()` is already
        // hopped onto the main queue by `main.mm`'s `+load`, so the previous
        // extra `DispatchQueue.main.async` here only pushed registration a
        // runloop turn too late. Keep only the observer registration inline too.
        registerTasks()
        // A launch for a BGTask starts in the background and never posts
        // `didEnterBackground`, so the trigger is seeded from the state.
        resumeTrigger = SyncResumeTrigger(
            inBackground: UIApplication.shared.applicationState == .background
        )
        // Re-arm on every backgrounding: at launch `registerTasks` runs BEFORE
        // the Rust side registers the transport (the live count is unknown, so
        // only the persisted hint decides), and pairing the first peer happens
        // with the app open. Here the Rust side is normally registered, so the
        // live count is read, written back to the hint, and decides on its own.
        // Re-submitting an already-pending identifier just replaces the request,
        // so this is idempotent.
        //
        // `queue: nil` is deliberate and load-bearing: it delivers the block
        // SYNCHRONOUSLY on the posting thread. `queue: .main` enqueues it
        // instead, which was harmless while this only submitted BGTask
        // requests, and is not once it takes a background assertion — a
        // runloop turn is exactly the window in which iOS starts suspending us.
        NotificationCenter.default.addObserver(
            forName: UIApplication.didEnterBackgroundNotification,
            object: nil,
            queue: nil
        ) { _ in
            // Assertion FIRST: everything else here can afford a delay, and
            // this is the only part that stops mattering once we are suspended.
            flushOnBackground()
            resumeLock.lock()
            resumeTrigger.enteredBackground()
            resumeLock.unlock()
            scheduleRefresh()
            scheduleSync()
        }
        // Coming back to the foreground ends the flush early. Without this, a
        // background → foreground → background bounce (a glance at a
        // notification, a failed Face ID, a peek in the app switcher) leaves
        // the first flush still holding `flushTaskId`, and the re-entry guard
        // then skips the SECOND backgrounding — the real one — entirely.
        NotificationCenter.default.addObserver(
            forName: UIApplication.willEnterForegroundNotification,
            object: nil,
            queue: nil
        ) { _ in
            endFlush()
            if updateResumeTrigger({ $0.enteredForeground() }) {
                outlIosSyncResumed()
            }
        }
        startPathMonitor()
    }

    // ── Tell the transport the app is back ───────────────────────────────

    /// Guarded by `resumeLock`: path updates arrive on `pathQueue`, the
    /// lifecycle notifications on the main thread.
    private static var resumeTrigger = SyncResumeTrigger()
    private static let resumeLock = NSLock()
    private static let pathMonitor = NWPathMonitor()
    private static let pathQueue = DispatchQueue(label: "app.outl.sync.path", qos: .utility)

    private static func updateResumeTrigger(
        _ event: (inout SyncResumeTrigger) -> Bool
    ) -> Bool {
        resumeLock.lock()
        defer { resumeLock.unlock() }
        return event(&resumeTrigger)
    }

    private static func startPathMonitor() {
        pathMonitor.pathUpdateHandler = { path in
            let state = pathState(path)
            if updateResumeTrigger({ $0.pathChanged(to: state) }) {
                outlIosSyncResumed()
            }
        }
        pathMonitor.start(queue: pathQueue)
    }

    /// Asks which interface types the path uses, not which interface comes
    /// first, so that a VPN in front does not hide a Wi-Fi to cellular move.
    private static func pathState(_ path: NWPath) -> SyncResumeTrigger.PathState {
        guard path.status == .satisfied else { return .unsatisfied }
        if path.usesInterfaceType(.wiredEthernet) { return .satisfied(.wired) }
        if path.usesInterfaceType(.wifi) { return .satisfied(.wifi) }
        if path.usesInterfaceType(.cellular) { return .satisfied(.cellular) }
        return .satisfied(.other)
    }

    // ── Finish the in-flight pass before suspension ──────────────────────

    /// The background-task assertion held while [`flushOnBackground`] runs.
    /// `.invalid` when none is held. Guarded by `flushLock`.
    private static var flushTaskId: UIBackgroundTaskIdentifier = .invalid
    private static let flushLock = NSLock()

    /// The window record of the flush in flight, `0` when there is none (the
    /// Rust side never hands out `0`). Guarded by `flushLock`. Whoever takes
    /// the id out and resets it to `0` is the one reporter allowed to mark the
    /// record expired; the run's normal end resets it too, so a handler that
    /// fires after the run finished finds nothing to report.
    private static var flushWindow: UInt64 = 0

    /// Seconds held back from `backgroundTimeRemaining` so the FFI returns and
    /// the assertion is released *before* the expiration handler is the one
    /// doing it. Ending on our own terms keeps the connection teardown
    /// graceful; ending on iOS's is the tear-down we are trying to avoid.
    private static let handlerReserve: Double = 5

    /// Ceiling regardless of a generous budget. Past this the honest answer is
    /// "this peer isn't reachable right now" — that is what the two
    /// `BGTaskScheduler` windows are for.
    private static let maxFlushSeconds: UInt32 = 20

    /// Threshold below which the pass is not started at all. A same-LAN pass
    /// needs a couple of seconds, so a usable budget under this cannot finish
    /// an exchange — it can only start one and hand the teardown to the
    /// expiration handler, the very failure this flush exists to avoid. When
    /// the budget is this stingy, [`flushOnBackground`] releases the
    /// assertion immediately instead of inflating the cap to this floor.
    private static let minFlushSeconds: UInt32 = 3

    /// Hold a runtime assertion across one last forced sync pass when the app
    /// backgrounds (screen lock, app switcher, home).
    ///
    /// **This is not the same thing as the two `BGTaskScheduler` windows
    /// above, and it is the piece they cannot cover.** `submit` asks iOS for a
    /// window *later* — minutes to hours, at the scheduler's discretion. It
    /// does nothing for the exchange happening at the instant the screen
    /// locks, and iOS suspends the process (and its sockets) within seconds of
    /// `didEnterBackground`. A delta sync torn down at that point is not a
    /// silent partial success: the responder confirms durable ingest by
    /// closing with code 0, so the peer reports
    /// `peer did not confirm durable ingest (closed: timed out)` and re-pushes
    /// on its next tick — correct, but the user sees a red row in the desktop
    /// Sync panel every time they lock their phone.
    ///
    /// `beginBackgroundTask` buys ~30s of runtime for exactly this: the app
    /// stays resident, the QUIC connection stays alive, and both the pass we
    /// drive here *and* any inbound sync a peer is mid-way through get to
    /// finish. It needs no `UIBackgroundModes` entry — it is an assertion, not
    /// a mode.
    ///
    /// Contract, in order of what kills the app if you get it wrong:
    ///
    /// - The assertion MUST be ended exactly once, and the expiration handler
    ///   is the deadline — iOS terminates an app that lets one run out. Both
    ///   paths funnel through [`endFlush`], which is idempotent.
    /// - The full-window FFI (20s cap) is the right one despite the ~30s
    ///   budget: the whole point is to *finish*, a relay pass costs ~20s, and
    ///   the expiration handler is the safety net if this device's budget is
    ///   smaller than usual. The FFI thread unwinds on its own afterwards and
    ///   its late `endFlush()` is a no-op. The flush is the third window kind
    ///   (`BackgroundWindowKind.flush`), so it gets the same per-window record
    ///   as the two BGTask windows, and its expiration handler marks that
    ///   record expired the same way they do. The handler is created before
    ///   the window exists, so the id travels through `flushWindow`, under
    ///   `flushLock`: the run opens the window and publishes the id in one
    ///   locked step, and a flush that already expired opens no window at
    ///   all. Whichever of the handler and the run's normal end clears the id
    ///   first is the only one that touches the record.
    /// - Skipped with a CONFIRMED zero paired peers (nothing to flush) and
    ///   when the assertion is denied (`.invalid`, i.e. iOS is already
    ///   suspending us). An unknown count is not a zero: the Rust side may
    ///   simply not have registered yet, and the FFI waits for that inside
    ///   its own cap.
    /// - A second backgrounding while one is still in flight keeps the first;
    ///   re-entering would leak the earlier identifier.
    private static func flushOnBackground() {
        flushLock.lock()
        guard flushTaskId == .invalid else {
            flushLock.unlock()
            return
        }
        let id = UIApplication.shared.beginBackgroundTask(withName: "app.outl.sync.flush") {
            // iOS is reclaiming the window. Mark its record expired if one is
            // open, then end now or be terminated. Taking the id out under the
            // lock makes this the only reporter; `endFlush()` takes the same
            // lock, so it runs after the unlock below.
            flushLock.lock()
            let window = flushWindow
            flushWindow = 0
            flushLock.unlock()
            if window != 0 {
                outlIosBgWindowExpired(window)
            }
            endFlush()
        }
        guard id != .invalid else {
            flushLock.unlock()
            NSLog("[outl] bg flush: assertion denied, skipping final sync pass")
            return
        }
        // Assigned BEFORE the unlock, and that ordering is the whole reason
        // the expiration handler cannot fire against a still-`.invalid`
        // static and leak this identifier: any handler on another thread
        // blocks on `flushLock` until the id is visible, and one on main
        // cannot run while this function does. Do not reorder these two lines.
        // The window id follows the same rule: the async block below
        // publishes `flushWindow` under `flushLock` before it unlocks.
        flushTaskId = id
        flushLock.unlock()

        // Size the pass against what iOS ACTUALLY granted, read now that the
        // assertion is held. A fixed 20s is wrong in both directions: it
        // overruns a short budget (the expiration handler then tears down the
        // very exchange we are protecting) and it under-uses a long one.
        //
        // The high side is a `min`, not an `isFinite` check. While the app is
        // not yet fully backgrounded, `backgroundTimeRemaining` is
        // `.greatestFiniteMagnitude`, which IS finite — the `min` is what
        // caps it; `isFinite` only catches an actual infinity or NaN.
        //
        // The low side is a guard, not a floor. A usable budget under
        // `minFlushSeconds` (including the negative one a budget smaller than
        // the reserve produces) cannot finish an exchange — inflating the cap
        // to 3s would run the FFI PAST what iOS granted and hand the teardown
        // to the expiration handler, the exact failure this flush exists to
        // avoid. Skip the pass and release the assertion instead; the
        // exchange is no worse off than with no flush at all, and the
        // BGTaskScheduler windows remain the catch-up path.
        let budget = UIApplication.shared.backgroundTimeRemaining
        let usable = budget.isFinite ? budget - handlerReserve : Double(maxFlushSeconds)
        guard usable >= Double(minFlushSeconds) else {
            NSLog("[outl] bg flush: budget too small (\(budget)s), skipping final sync pass")
            endFlush(matching: id)
            return
        }
        let cap = UInt32(min(Double(maxFlushSeconds), usable))

        DispatchQueue.global(qos: .utility).async {
            // Read the peer list HERE, not before taking the assertion: it
            // hits the disk (and an iCloud-hosted workspace can make that
            // slow), and the main thread is being asked to hand control back
            // to iOS. With a confirmed zero there is nothing to flush, so the
            // assertion is released immediately — cheaper than blocking the
            // background transition to find that out. Only `0` is that
            // answer; `-1` (not registered yet) goes on and lets the FFI wait.
            let live = outlIosPeerCountOrUnknown()
            hint.record(liveCount: live)
            if live != 0 {
                // Open the window and publish its id in ONE locked step, for
                // the same reason `flushTaskId` is assigned before its unlock:
                // an expiration handler on another thread blocks on
                // `flushLock` until the id is visible, so it either finds the
                // id and marks the record, or ran first and left
                // `flushTaskId` cleared, in which case no window is opened at
                // all. `outlIosBgWindowBegin` is cheap and waits for nothing,
                // so holding the lock across it does not stall the handler.
                // Do not move the `begin` out of the lock, and do not call
                // `endFlush` while holding it (it takes the same lock).
                flushLock.lock()
                guard flushTaskId == id else {
                    // Expired, or ended by the foreground observer, before
                    // this thread got going. `endFlush(matching:)` would find
                    // the same mismatch and do nothing, so there is nothing
                    // left to release.
                    flushLock.unlock()
                    NSLog("[outl] bg flush: ended before the final pass started")
                    return
                }
                let window = outlIosBgWindowBegin(BackgroundWindowKind.flush.rawValue)
                flushWindow = window
                flushLock.unlock()

                let code = outlIosBgWindowRun(window, cap)
                NSLog("[outl] bg flush: final pass ended (\(outcomeLabel(code))) within \(cap)s cap")

                // The run closed the record itself. Clear the id before the
                // assertion is released so a late handler has nothing to
                // report. Only if it is still ours: after a foreground bounce
                // the next flush may already have published its own id.
                flushLock.lock()
                if flushWindow == window {
                    flushWindow = 0
                }
                flushLock.unlock()
            }
            endFlush(matching: id)
        }
    }

    /// End the flush assertion. Idempotent, and safe against every racer:
    /// the sync thread, the expiration handler, and the foreground observer
    /// all call it, while `endBackgroundTask` must never run twice on one
    /// identifier.
    ///
    /// `matching` guards the one case a bare "end whatever is current" gets
    /// wrong. A foreground bounce ends flush A while its worker is still
    /// blocked in the FFI; the next backgrounding starts flush B; A's worker
    /// then finishes and would end **B's** assertion, suspending the device
    /// mid-exchange — the exact failure this whole mechanism exists to
    /// prevent. Pass the identifier you took; pass `nil` (the expiration
    /// handler, the foreground observer) to end whatever is current.
    ///
    /// `UIApplication` is main-thread API, and the expiration handler is
    /// already on main and cannot afford a deferred hop (it *is* the
    /// deadline), so an off-main call dispatches **synchronously**. No lock is
    /// held across that hop.
    private static func endFlush(matching expected: UIBackgroundTaskIdentifier? = nil) {
        flushLock.lock()
        let id = flushTaskId
        if let expected, id != expected {
            // A newer flush owns the assertion — leave it alone.
            flushLock.unlock()
            return
        }
        flushTaskId = .invalid
        flushLock.unlock()
        guard id != .invalid else { return }
        if Thread.isMainThread {
            UIApplication.shared.endBackgroundTask(id)
        } else {
            DispatchQueue.main.sync { UIApplication.shared.endBackgroundTask(id) }
        }
    }

    @available(iOS 13.0, *)
    private static func registerTasks() {
        let refreshOk = BGTaskScheduler.shared.register(
            forTaskWithIdentifier: refreshIdentifier,
            using: nil
        ) { task in
            // The refresh window is ~30s: run the short-capped call so the
            // sync finishes (or bails) with headroom to report completion.
            handleTask(
                task,
                kind: .refresh,
                seconds: refreshWindowSeconds,
                reschedule: scheduleRefresh
            )
        }

        let syncOk = BGTaskScheduler.shared.register(
            forTaskWithIdentifier: syncIdentifier,
            using: nil
        ) { task in
            handleTask(
                task,
                kind: .processing,
                seconds: processingWindowSeconds,
                reschedule: scheduleSync
            )
        }

        if refreshOk { scheduleRefresh() }
        if syncOk { scheduleSync() }
        NSLog("[outl] background tasks registered (refresh=\(refreshOk) sync=\(syncOk))")
    }

    /// Shared BG-task driver: arm the expiration handler, reschedule, open the
    /// window record, run the window off-thread, report completion exactly
    /// once.
    @available(iOS 13.0, *)
    private static func handleTask(
        _ task: BGTask,
        kind: BackgroundWindowKind,
        seconds: UInt32,
        reschedule: @escaping () -> Void
    ) {
        // Report completion exactly once: the sync work and the OS
        // expiration handler race, and BGTaskScheduler rejects a double
        // `setTaskCompleted`. Only the caller that claims the report may touch
        // the window record, so a late return from the FFI can never overwrite
        // the expiry.
        //
        // `window` is the record id, `0` until `outlIosBgWindowBegin` has
        // returned (the Rust side never hands out `0`). Both it and `reported`
        // are guarded by `lock`, because the handler can fire before the
        // record exists.
        let lock = NSLock()
        var reported = false
        var window: UInt64 = 0
        func claimReport() -> (won: Bool, window: UInt64) {
            lock.lock()
            defer { lock.unlock() }
            guard !reported else { return (false, 0) }
            reported = true
            return (true, window)
        }
        func complete(_ success: Bool) -> Bool {
            guard claimReport().won else { return false }
            task.setTaskCompleted(success: success)
            return true
        }

        // Set FIRST, ahead of the reschedule and of the record, so an expiry
        // that lands while the next request is being submitted is still
        // reported.
        task.expirationHandler = {
            // iOS pulled the window. Report failure now, then mark the
            // record expired if that report was ours and the record exists.
            // When it does not exist yet, the code below closes it as soon as
            // it is opened. The FFI thread unwinds on its own and its later
            // `complete(_:)` is a no-op.
            let claim = claimReport()
            guard claim.won else { return }
            task.setTaskCompleted(success: false)
            if claim.window != 0 {
                outlIosBgWindowExpired(claim.window)
            }
        }

        // Reschedule before anything that touches the Rust side. On a cold
        // launch this handler runs before the transport is registered;
        // gating the next window on that registration (or waiting on it before
        // arming) is what let the chain of windows die on the first cold
        // launch. The decision inside needs no Rust state: it uses the live
        // peer count when there is one and the persisted hint when there
        // is not, and it also leaves a future window armed if the rest of
        // this handler never gets to finish.
        reschedule()

        let openedWindow = outlIosBgWindowBegin(kind.rawValue)
        lock.lock()
        window = openedWindow
        let expiredEarly = reported
        lock.unlock()
        if expiredEarly {
            // The handler already told iOS and could not name the record, so
            // closing it is left to this path. Running the pass now would only
            // spend a window iOS has taken back.
            outlIosBgWindowExpired(openedWindow)
            NSLog("[outl] bg \(task.identifier): expired before the window opened")
            return
        }

        // Drive the actual pull/push on a background queue: the FFI blocks
        // through the registration wait, the transport start and the forced
        // pass, bounded by `seconds`, and returns what happened. The mobile
        // side initiating is NAT-friendly, so this works even when the Mac
        // can't reach the phone directly.
        DispatchQueue.global(qos: .background).async {
            let started = Date()
            let code = outlIosBgWindowRun(openedWindow, seconds)
            let took = String(format: "%.1f", Date().timeIntervalSince(started))
            // Bookkeeping before the report: iOS may suspend the app as soon
            // as `setTaskCompleted` runs, and a hint or a reschedule that has
            // not happened by then never does. `peers.json` is read once and
            // is small. By now the Rust side is registered unless the run
            // itself said it never was, in which case the count is unknown
            // and the hint is left alone.
            hint.record(liveCount: outlIosPeerCountOrUnknown())
            // Arm the next window again now that the hint is fresh. The
            // reschedule at the top of the handler ran while the count was
            // still unknown, and with no hint stored yet (the first background
            // run after an update) that read skipped, so the chain would end
            // here. Submitting the same identifier twice just replaces the
            // request.
            reschedule()
            // Success only for a pass that synced or had nothing to send. Any
            // other code, including one this build does not know, is a
            // failure: iOS grants fewer windows to an app that reports an
            // idle one as productive.
            let reportedHere = complete(BackgroundSyncOutcome.reportsSuccess(code: code))
            NSLog("[outl] bg \(task.identifier): \(outcomeLabel(code)) after \(took)s (reported=\(reportedHere))")
        }
    }

    /// Log label for an outcome code; a code this build does not know keeps
    /// its number.
    private static func outcomeLabel(_ code: Int32) -> String {
        guard let outcome = BackgroundSyncOutcome(code: code) else { return "unknown(\(code))" }
        return "\(outcome)"
    }

    /// Gate for submitting the request `identifier`: with zero paired peers a
    /// background wake boots the whole app for nothing. The answer comes from
    /// `PairedPeersHint`, fed by the live count read here.
    ///
    /// The live count is `-1` until the Rust side registers the transport,
    /// which is every cold background launch and also the early part of a
    /// normal one. That is unknown, not zero, so the persisted hint decides
    /// and nothing is cancelled on a count nobody confirmed. Only a confirmed
    /// zero withdraws the pending request. The `didEnterBackground` re-arm in
    /// `install()` covers the "first peer paired with the app open" case.
    @available(iOS 13.0, *)
    private static func shouldSubmit(_ identifier: String) -> Bool {
        let live = outlIosPeerCountOrUnknown()
        hint.record(liveCount: live)
        switch hint.decision(liveCount: live) {
        case .schedule:
            return true
        case .skip:
            NSLog("[outl] bg schedule skipped for \(identifier): no paired peers on record")
            return false
        case .cancelConfirmedZero:
            BGTaskScheduler.shared.cancel(taskRequestWithIdentifier: identifier)
            NSLog("[outl] bg schedule cancelled for \(identifier): zero paired peers confirmed")
            return false
        }
    }

    @available(iOS 13.0, *)
    private static func scheduleRefresh() {
        guard shouldSubmit(refreshIdentifier) else { return }
        let req = BGAppRefreshTaskRequest(identifier: refreshIdentifier)
        req.earliestBeginDate = Date(timeIntervalSinceNow: interval)
        submit(req)
    }

    @available(iOS 13.0, *)
    private static func scheduleSync() {
        guard shouldSubmit(syncIdentifier) else { return }
        let req = BGProcessingTaskRequest(identifier: syncIdentifier)
        req.requiresNetworkConnectivity = true
        req.requiresExternalPower = false
        req.earliestBeginDate = Date(timeIntervalSinceNow: interval)
        submit(req)
    }

    @available(iOS 13.0, *)
    private static func submit(_ req: BGTaskRequest) {
        do {
            try BGTaskScheduler.shared.submit(req)
        } catch {
            #if targetEnvironment(simulator)
            // No BGTaskScheduler daemon on the sim — submit always fails;
            // swallow so dev builds stay quiet. Registration still works.
            #else
            NSLog("[outl] schedule \(req.identifier) failed: \(error.localizedDescription)")
            #endif
        }
    }
}

// MARK: - C ABI consumed by `bg_sync/console.rs`

/// One line per finished background window, written through `NSLog` so a
/// Console filter on `outl` shows it.
///
/// The Rust side cannot do this itself: `tracing` reaches stderr and a file the
/// next launch truncates, never the unified log, and a cold background launch
/// is exactly the launch that gets overwritten first. The same Rust-calls-Swift
/// shape as `outl_ios_bonjour_publish`; Rust passes a NUL-terminated buffer
/// that is valid for the call, and `String(cString:)` copies out of it.
@_cdecl("outl_ios_log_line")
public func outl_ios_log_line(_ line: UnsafePointer<CChar>?) {
    guard let line else { return }
    NSLog("[outl] %@", String(cString: line))
}

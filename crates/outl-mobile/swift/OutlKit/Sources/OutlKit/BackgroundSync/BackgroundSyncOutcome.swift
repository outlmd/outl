import Foundation

/// How one background sync window ended, as the Rust side reports it.
///
/// The raw values are a wire contract with `bg_sync.rs`: `outl_ios_bg_window_run`
/// returns one of them as an `Int32`, and the Rust test that pins the table
/// reads this file, so every case stays on its own line with its literal
/// value. Renumbering one here without the Rust enum is a window reported to
/// iOS as a success when nothing synced, which is the bug this type exists to
/// prevent.
///
/// `expired` is the one code Rust never returns: it only exists in the
/// per-window log line, written when iOS pulled the window before the pass
/// finished.
///
/// **A code this build does not know is a failure, never a success.** An
/// older app talking to a newer library must not tell iOS "done" for an
/// outcome it cannot read.
public enum BackgroundSyncOutcome: Int32 {
    case synced = 0
    case nothingPending = 1
    case transportNotReady = 2
    case noTransport = 3
    case timedOut = 4
    case expired = 5
    /// The transport was up and at least one peer is paired, but no peer was
    /// reached in this window. A failure: nothing synced.
    case unreachable = 6

    /// `nil` for a code outside the table above.
    public init?(code: Int32) {
        self.init(rawValue: code)
    }

    /// `true` only when the peers are known to be up to date: either a pass
    /// ran, or there was nothing to send. Everything else, including a
    /// transport that was not ready yet, asks iOS to treat the window as
    /// failed so it does not mistake an idle window for a productive one.
    ///
    /// The switch has no `default` on purpose: a new outcome does not
    /// compile until someone decides which side of this line it is on.
    public var reportsSuccess: Bool {
        switch self {
        case .synced, .nothingPending:
            return true
        case .transportNotReady, .noTransport, .timedOut, .expired, .unreachable:
            return false
        }
    }

    /// The answer for a raw code straight off the FFI. An unknown code is
    /// `false`.
    public static func reportsSuccess(code: Int32) -> Bool {
        BackgroundSyncOutcome(code: code)?.reportsSuccess ?? false
    }
}

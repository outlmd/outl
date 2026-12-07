import Foundation

/// The last peer count this app saw, kept on disk so that scheduling the next
/// background window does not depend on the Rust side being up.
///
/// **Why it exists.** iOS usually launches the app cold for a `BGTask`. At
/// that moment the Rust side has not registered the transport yet, so
/// `outl_ios_peer_count_or_unknown` answers `-1` ("unknown"), and the old
/// peer count answered `0` for the same state. Reading that `0` as "no peers"
/// stopped the handler from re-arming itself, and the chain of windows ended
/// on the first cold launch. An unknown count has to be answered by something
/// that was true the last time Rust *was* registered, and that is this hint.
///
/// The hint is a `Bool` in `UserDefaults`, written only from a count that is
/// known (`>= 0`) and read only when the live count is not. A missing key and
/// a `false` both mean "do not schedule", but they are different facts, so
/// the key is read as an optional rather than through `bool(forKey:)`.
///
/// It is a scheduling hint and nothing else. Whether a window actually has
/// anything to sync is decided by Rust once it is registered; a stale `true`
/// costs one window that finds no peers and ends as `nothingPending` or
/// `noTransport`, and a stale `false` is corrected by the next count the app
/// reads while it is running.
public struct PairedPeersHint {
    /// What the scheduler should do with a pending request.
    public enum Decision: Equatable {
        /// Submit the request (or replace the pending one).
        case schedule
        /// Leave things as they are: do not submit, and do not cancel.
        case skip
        /// The live count confirmed zero peers: withdraw the pending request.
        case cancelConfirmedZero
    }

    /// `UserDefaults` key holding the last known answer to "is any peer paired".
    public static let defaultsKey = "outl.bg.hasPairedPeers"

    private let defaults: UserDefaults
    private let key: String

    /// `defaults` is injected so a test gets its own suite instead of the
    /// app's `standard` one.
    public init(defaults: UserDefaults = .standard, key: String = PairedPeersHint.defaultsKey) {
        self.defaults = defaults
        self.key = key
    }

    /// Remember a live count. Only a known count (`>= 0`) is evidence;
    /// `-1` means "not registered yet" and must never overwrite what the last
    /// real answer said.
    public func record(liveCount: Int32) {
        guard liveCount >= 0 else { return }
        defaults.set(liveCount > 0, forKey: key)
    }

    /// Decide what to do with the pending request for the live count just read.
    ///
    /// - A positive count is the live answer: schedule.
    /// - Exactly zero is a **confirmed** zero (Rust is registered and
    ///   `peers.json` was readable and empty): cancel what is pending, so an
    ///   unpaired device stops waking the app for nothing.
    /// - A negative count is unknown, which is what every cold background
    ///   launch reads. The persisted hint decides: `true` keeps the chain
    ///   going, `false` skips without cancelling (the confirmed zero that
    ///   wrote it already cancelled once), and no hint at all skips too,
    ///   because a device that never saw a peer has nothing to arm for. The
    ///   first count the app reads while running writes the hint.
    public func decision(liveCount: Int32) -> Decision {
        if liveCount > 0 { return .schedule }
        if liveCount == 0 { return .cancelConfirmedZero }
        guard let hinted = defaults.object(forKey: key) as? Bool else { return .skip }
        return hinted ? .schedule : .skip
    }
}

import Foundation

/// Reads the toolbar's stored state out of the webview's
/// `localStorage`, which is where **both** the tap counts and the
/// order lock live.
///
/// The bar on iOS is native, but the settings sheet that locks and
/// resets it is web. A `UserDefaults` store on this side would be
/// invisible to that sheet: "Lock button order" would freeze a
/// cold-start row rather than the user's own, and "Reset button order"
/// would do nothing at all. One store, read from here, is what makes
/// those two buttons mean what they say.
///
/// `OutlToolbarView` asks for every key in a single
/// `evaluateJavaScript`, so this parses them together — reading them
/// separately would let the lock come from one moment and the counts
/// from another.
public enum ToolbarStore {

    /// What one read of `localStorage` yielded.
    public struct Pair: Equatable, Sendable {
        /// Tap counts, empty when the key is missing or unreadable.
        public let counts: [String: Int]
        /// The frozen order, or `nil` when the toolbar is not locked.
        public let locked: [ToolbarAction]?

        public init(counts: [String: Int], locked: [ToolbarAction]?) {
            self.counts = counts
            self.locked = locked
        }
    }

    /// The stored state one editing session is resolved from.
    public struct Snapshot: Equatable, Sendable {
        public let counts: [String: Int]
        public let locked: [ToolbarAction]?
        public let config: ToolbarConfig

        public init(
            counts: [String: Int] = [:],
            locked: [ToolbarAction]? = nil,
            config: ToolbarConfig = ToolbarConfig()
        ) {
            self.counts = counts
            self.locked = locked
            self.config = config
        }
    }

    /// The combined read taken when the keyboard appears.
    public struct SessionRead: Equatable, Sendable {
        public let snapshot: Snapshot
        /// `nil` when the state slot is unusable: keep the previous one.
        public let state: ToolbarWebState?

        public init(snapshot: Snapshot, state: ToolbarWebState?) {
            self.snapshot = snapshot
            self.state = state
        }
    }

    /// Parse `JSON.stringify([mfuRaw, lockRaw, configRaw, stateJson])`.
    /// Same contract as `parsePair`: `nil` means the payload itself is
    /// unusable, and a missing key is a valid empty value.
    public static func parseSnapshot(_ raw: String?) -> SessionRead? {
        guard let values = slots(raw, count: 4) else { return nil }
        let snapshot = Snapshot(
            counts: parseCounts(values[0] as? String),
            locked: ToolbarLock.parse(values[1] as? String),
            config: ToolbarConfig.parse(values[2] as? String)
        )
        return SessionRead(
            snapshot: snapshot,
            state: ToolbarWebState.parse(values[3] as? String)
        )
    }

    /// The payload as a JSON array of exactly `count` values.
    private static func slots(_ raw: String?, count: Int) -> [Any]? {
        guard let raw, let data = raw.data(using: .utf8) else { return nil }
        guard
            let parsed = try? JSONSerialization.jsonObject(with: data),
            let array = parsed as? [Any],
            array.count == count
        else { return nil }
        return array
    }

    /// Parse the `JSON.stringify([mfuRaw, lockRaw])` payload the bar
    /// evaluates. Both slots are independently nullable: a device that
    /// has never tapped a button has no counts, and one that never
    /// locked the bar has no lock, and neither is an error.
    ///
    /// Returns `nil` only when the payload itself is unusable, which
    /// the caller treats as "keep what you had" rather than as empty —
    /// clearing on a failed read is how a locked bar silently unlocks.
    public static func parsePair(_ raw: String?) -> Pair? {
        guard let values = slots(raw, count: 2) else { return nil }
        return Pair(
            counts: parseCounts(values[0] as? String),
            locked: ToolbarLock.parse(values[1] as? String)
        )
    }

    /// Parse the counts blob written by `@outl/shared/toolbar`'s
    /// `recordToStore`. Tolerant of a missing key, malformed JSON,
    /// non-object shapes, ids outside `middleOrder` and non-integer values —
    /// any of which contributes nothing rather than failing the read.
    ///
    /// Mirrors the TS `parseCounts`, including truncating a
    /// non-integer number rather than dropping it: JSON has one number
    /// type, so a count that round-tripped through a float must not
    /// vanish.
    public static func parseCounts(_ raw: String?) -> [String: Int] {
        guard let raw, let data = raw.data(using: .utf8) else { return [:] }
        guard
            let parsed = try? JSONSerialization.jsonObject(with: data),
            let object = parsed as? [String: Any]
        else { return [:] }
        var counts: [String: Int] = [:]
        for (key, value) in object {
            guard
                ToolbarAction.middleOrder.contains(where: { $0.rawValue == key }),
                let number = value as? NSNumber,
                // `JSONSerialization` hands back `NSNumber` for both
                // numbers and booleans, and `is Bool` does NOT separate
                // them: an `NSNumber` holding 1 bridges to `true`, so
                // that test would have thrown away every count of 1 —
                // which is every button's first tap. Compare the
                // CoreFoundation type instead, the only check that
                // actually distinguishes the two.
                CFGetTypeID(number) != CFBooleanGetTypeID(),
                number.doubleValue.isFinite,
                // `Int(Double)` traps when the value is outside `Int`'s
                // range, and this is `localStorage` — a corrupted or
                // hand-edited blob must cost the bar one count, not a
                // crash. `Int(exactly:)` returns `nil` instead.
                let count = Int(exactly: number.doubleValue.rounded(.towardZero))
            else { continue }
            counts[key] = count
        }
        return counts
    }
}

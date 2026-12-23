/// Decides, event by event, whether the sync transport should be told that the
/// app is back: a usable network again, a different one, or the foreground.
///
/// It only answers the question. The app target watches the path and the app
/// lifecycle, and makes the call. There is no debounce here on purpose: Rust
/// debounces, so a second window in Swift would only delay the first signal.
///
/// Not thread safe. The path updates and the lifecycle notifications arrive on
/// different threads, so the owner guards it with a lock.
public struct SyncResumeTrigger {
    /// The kind of interface that carries a usable path.
    public enum Interface: Equatable {
        case wifi
        case cellular
        case wired
        case other
    }

    /// The part of a network path the decision depends on.
    public enum PathState: Equatable {
        case unsatisfied
        case satisfied(Interface)
    }

    private var lastPath: PathState?
    private var inBackground: Bool

    /// `inBackground` is true for a process iOS launched straight into the
    /// background, where no "did enter background" notification follows.
    public init(inBackground: Bool = false) {
        self.inBackground = inBackground
    }

    /// Record a path update and answer whether it is worth signalling.
    ///
    /// The first update is the baseline. After it, only a path that became
    /// usable, or that moved to another interface type, counts. In the
    /// background the update is recorded and never signalled.
    public mutating func pathChanged(to path: PathState) -> Bool {
        let previous = lastPath
        lastPath = path
        guard !inBackground, let previous, case .satisfied = path else { return false }
        return previous != path
    }

    public mutating func enteredBackground() {
        inBackground = true
    }

    /// Always worth signalling: the app was suspended or about to be, and the
    /// path looking unchanged says nothing about the connections on it.
    public mutating func enteredForeground() -> Bool {
        inBackground = false
        return true
    }
}

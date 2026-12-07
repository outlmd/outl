import Foundation

/// Which of the three background windows a record belongs to.
///
/// Passed to `outl_ios_bg_window_begin` as a `UInt8`, so the raw values are a
/// wire contract with `bg_sync.rs`, the same as the outcome codes in
/// `BackgroundSyncOutcome`. It lives in its own file so that file holds
/// nothing but the outcome table.
public enum BackgroundWindowKind: UInt8 {
    /// The short `BGAppRefreshTask`.
    case refresh = 0
    /// The long `BGProcessingTask`.
    case processing = 1
    /// The `beginBackgroundTask` assertion held when the app backgrounds.
    case flush = 2
}

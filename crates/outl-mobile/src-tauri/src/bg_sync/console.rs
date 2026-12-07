//! The line a finished window leaves where a person can read it.
//!
//! `tracing` does not reach the iOS unified log: `backend_log.rs` writes
//! stderr (wired to nothing on a device) and a file that the next launch
//! truncates, and a cold background launch is exactly the launch that is
//! overwritten first. So the one line per window also goes through Swift's
//! `NSLog`, which is what a Console filter on `outl` shows.
//!
//! The symbol is defined in `OutlBackgroundRefresh.swift`, the same
//! Rust-calls-Swift shape as `ios_bonjour.rs`. Off iOS there is no sink: the
//! `tracing` line is all there is.

/// Send `line` to the device Console. A line that cannot cross (an interior
/// NUL) is dropped; it is already in the `tracing` output.
#[cfg(target_os = "ios")]
pub(super) fn line(line: &str) {
    use std::ffi::{c_char, CString};

    unsafe extern "C" {
        /// `NSLog("[outl] %@", line)`, defined in `OutlBackgroundRefresh.swift`.
        fn outl_ios_log_line(line: *const c_char);
    }

    let Ok(line) = CString::new(line) else {
        return;
    };
    // SAFETY: `line` is a valid NUL-terminated buffer for the whole call, and
    // Swift copies out of it before returning.
    unsafe { outl_ios_log_line(line.as_ptr()) };
}

/// No Console to write to off iOS.
#[cfg(not(target_os = "ios"))]
pub(super) fn line(_line: &str) {}

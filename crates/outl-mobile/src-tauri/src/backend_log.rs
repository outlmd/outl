//! Somewhere a developer can actually read the backend's `tracing` output.
//!
//! The subscriber in `lib.rs` writes to stderr, with a comment saying that
//! on iOS stderr "surfaces in idevicesyslog / Xcode". It does not. A
//! release build on the simulator emits **nothing** to
//! `simctl launch --console`, `--console-pty` or `log stream`: the only
//! lines that arrive are from dylibs using `NSLog`, which goes through
//! `os_log`. Rust's `io::stderr()` is not wired to anything on either
//! simulator or device.
//!
//! So every `info!` / `warn!` the backend emits — the sync transport, the
//! workspace opener, every boot repair, every projection refusal — has
//! been invisible on the one platform where the app is hardest to debug
//! and where there is no `outl doctor` to fall back on. That is why a
//! blank-screen report could only be narrowed by elimination.
//!
//! `tauri_plugin_log` already owns the `log` crate's slot and writes the
//! **frontend's** lines to a rotating file. Our `tracing::` events
//! deliberately bypass it (see `lib.rs` on why the two logger slots are
//! kept apart), so they need their own sink.
//!
//! This is that sink: `$HOME/Library/Logs/outl-backend.log` inside the app
//! sandbox, **truncated on every launch**. Truncating rather than rotating
//! is the right trade here — what you want from a backend log on a phone
//! is "what did *this* launch do", and a file that only ever holds one
//! launch cannot grow without bound on a device nobody prunes.
//!
//! Read it with:
//!
//! ```text
//! cat "$(xcrun simctl get_app_container <udid> <bundle> data)/Library/Logs/outl-backend.log"
//! ```
//!
//! Writes still go to stderr too, so a desktop-style run is unchanged.
//!
//! The writer itself is `outl_telemetry::BackendLog`, shared with the desktop;
//! this module only says where the mobile file lives.

use std::path::PathBuf;

/// `$HOME/Library/Logs/outl-backend.log`.
///
/// `$HOME` is the app container on iOS and Android, so the path never escapes
/// the sandbox. `None` when there is no `$HOME`, and the caller then uses
/// `BackendLog::stderr_only`, never a panic.
pub fn path() -> Option<PathBuf> {
    Some(
        PathBuf::from(std::env::var_os("HOME")?)
            .join("Library")
            .join("Logs")
            .join("outl-backend.log"),
    )
}

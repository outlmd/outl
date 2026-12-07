//! The record of every background window, kept on the device.
//!
//! A phone that was behind on opening is a question nobody can answer from
//! the app after the fact: the window already ended, in a process the user
//! never saw. So each window leaves one record in `bg-sync-windows.json`,
//! newest first, at most [`MAX_WINDOWS`]:
//!
//! ```json
//! {"version":1,"windows":[{"started_at":"2026-12-07T09:30:00.123Z","duration_ms":3200,
//!   "kind":"refresh","outcome":"synced","started_transport":true,
//!   "peers_reached":1,"ops_received":12,"ops_sent":0}]}
//! ```
//!
//! Where the problem lives now (root `CLAUDE.md` invariant 9), the four
//! questions about this file:
//!
//! - **Who can write it?** This process, through [`WindowLog`], one write at
//!   a time under an in-process lock. Nothing else opens it for writing.
//! - **Who can read it?** [`read`], for the `bg_sync_windows` command. It
//!   refuses what it cannot trust (over [`MAX_FILE_BYTES`], or not this
//!   format) and answers "empty" instead of an error.
//! - **How does a test get its own copy?** Each [`WindowLog`] owns its
//!   directory and its in-flight table; the process global is one instance of
//!   it, reached through `BgSync`.
//! - **What cleans it up?** The list is cut to [`MAX_WINDOWS`] on every
//!   write, the temp file has one fixed name (so a crash leaves at most one
//!   and the next write replaces it), and the in-flight table is bounded.
//!
//! The file is **per device** and lives beside `identity.key`, in the app
//! local data dir, never in the workspace: no sync transport carries it, and
//! it is not state two devices reconcile (invariant 7 does not apply).
//!
//! A record is closed **exactly once**. `finish` and `expired` both take the
//! entry out of the in-flight table, so whichever comes second finds nothing:
//! iOS can pull the window while the FFI thread is still unwinding, and the
//! late return must not write a second record.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use chrono::{SecondsFormat, Utc};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use tracing::{debug, info, warn};

use super::drive::{BgOutcome, WindowResult};

/// The file's name, beside `identity.key`.
pub const LOG_FILE: &str = "bg-sync-windows.json";

/// The temp file a write goes through. One fixed name: a crash between the
/// create and the rename leaves one stale file, which the next write
/// truncates, so they cannot accumulate.
pub const TMP_FILE: &str = "bg-sync-windows.json.tmp";

/// How many windows the log keeps.
pub const MAX_WINDOWS: usize = 20;

/// Twenty records are about 5 KiB. A file past this is not ours.
pub const MAX_FILE_BYTES: u64 = 64 * 1024;

/// The format version written, and the only one read.
const LOG_VERSION: u32 = 1;

/// Windows begun and never closed that a process remembers. A caller that
/// begins and then neither runs nor expires leaks an entry; this is the bound.
pub const MAX_IN_FLIGHT: usize = 32;

/// Which window a record belongs to. `Refresh`, `Processing` and `Flush` are
/// the iOS windows and cross the FFI as a `u8`; `Android` is internal and is
/// never passed over it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowKind {
    Refresh,
    Processing,
    Flush,
    Android,
    /// A code this build does not know, or a name a newer build wrote.
    #[serde(other)]
    Unknown,
}

impl WindowKind {
    /// The kind for a `BackgroundWindowKind` raw value off the FFI. Never
    /// fails: an unknown code is recorded, not refused.
    pub fn from_code(code: u8) -> Self {
        match code {
            0 => WindowKind::Refresh,
            1 => WindowKind::Processing,
            2 => WindowKind::Flush,
            _ => WindowKind::Unknown,
        }
    }

    /// The serialized name, for the log line. A test holds it to serde's.
    pub fn as_str(self) -> &'static str {
        match self {
            WindowKind::Refresh => "refresh",
            WindowKind::Processing => "processing",
            WindowKind::Flush => "flush",
            WindowKind::Android => "android",
            WindowKind::Unknown => "unknown",
        }
    }
}

/// One window, key for key as `bg_sync_windows` hands it to the frontend
/// (`BgSyncWindow` in `src/lib/bg-sync-windows.ts`).
///
/// The three counts are `null` when the transport never came up: that is
/// "unavailable", and a `0` there would claim the window looked and found
/// nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BgSyncWindow {
    /// UTC, RFC 3339, milliseconds, `Z`.
    pub started_at: String,
    #[serde(default)]
    pub duration_ms: u64,
    pub kind: WindowKind,
    pub outcome: BgOutcome,
    #[serde(default)]
    pub started_transport: bool,
    pub peers_reached: Option<u32>,
    pub ops_received: Option<u64>,
    pub ops_sent: Option<u64>,
}

impl BgSyncWindow {
    /// The one line a window leaves in the backend log.
    pub fn log_line(&self) -> String {
        let count = |n: Option<u64>| n.map_or_else(|| "n/a".to_string(), |n| n.to_string());
        format!(
            "bg-sync window kind={} outcome={} dur={:.1}s started_transport={} peers={} rx={} tx={}",
            self.kind.as_str(),
            self.outcome.as_str(),
            self.duration_ms as f64 / 1000.0,
            self.started_transport,
            count(self.peers_reached.map(u64::from)),
            count(self.ops_received),
            count(self.ops_sent),
        )
    }
}

/// The file's shape on disk.
#[derive(Serialize, Deserialize)]
struct LogFile {
    version: u32,
    windows: Vec<BgSyncWindow>,
}

/// A window that has begun and not yet been closed.
struct Open {
    started: Instant,
    started_at: String,
    kind: WindowKind,
    started_transport: bool,
}

/// The log: a directory, the windows in flight, and the lock that serializes
/// writes.
pub struct WindowLog {
    dir: Mutex<Option<PathBuf>>,
    in_flight: Mutex<BTreeMap<u64, Open>>,
    next_id: AtomicU64,
    /// Held across a whole read-modify-write, so two windows closing at once
    /// cannot each read the same file and lose one record.
    write: Mutex<()>,
}

impl WindowLog {
    pub fn new() -> Self {
        WindowLog {
            dir: Mutex::new(None),
            in_flight: Mutex::new(BTreeMap::new()),
            // Ids start at 1: `0` is what a caller holds when it has no
            // record, and it must never name a real one.
            next_id: AtomicU64::new(1),
            write: Mutex::new(()),
        }
    }

    /// Where the file goes. Until this is called, closing a window logs the
    /// line and records nothing: a cold Android process never gets here.
    pub fn set_dir(&self, dir: PathBuf) {
        *self.dir.lock() = Some(dir);
    }

    /// Open a record for a window that is starting now. The id is never `0`.
    pub fn begin(&self, kind: WindowKind) -> u64 {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let mut open = self.in_flight.lock();
        open.insert(
            id,
            Open {
                started: Instant::now(),
                started_at: Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
                kind,
                started_transport: false,
            },
        );
        while open.len() > MAX_IN_FLIGHT {
            open.pop_first();
        }
        id
    }

    /// Remember that this window asked for the transport to start, so a record
    /// closed by [`Self::expired`] still says so. An unknown id is ignored.
    pub fn note_started_transport(&self, window: u64) {
        if let Some(open) = self.in_flight.lock().get_mut(&window) {
            open.started_transport = true;
        }
    }

    /// Close the record with what the run learned. A no-op when the window is
    /// unknown or was already closed (by [`Self::expired`], say).
    pub fn finish(&self, window: u64, result: WindowResult) {
        let Some(open) = self.in_flight.lock().remove(&window) else {
            return;
        };
        self.close(open, result);
    }

    /// Close the record because the OS pulled the window. The counts are
    /// unavailable: the run is still going and cannot say. A no-op when the
    /// window is unknown or was already closed.
    pub fn expired(&self, window: u64) {
        let Some(open) = self.in_flight.lock().remove(&window) else {
            return;
        };
        let result = WindowResult {
            outcome: BgOutcome::Expired,
            started_transport: open.started_transport,
            traffic: None,
        };
        self.close(open, result);
    }

    fn close(&self, open: Open, result: WindowResult) {
        // `None` stays `None` all the way to the JSON `null`: a zero here
        // would claim the window looked and found nothing.
        let traffic = result.traffic;
        let record = BgSyncWindow {
            started_at: open.started_at,
            duration_ms: u64::try_from(open.started.elapsed().as_millis()).unwrap_or(u64::MAX),
            kind: open.kind,
            outcome: result.outcome,
            started_transport: result.started_transport || open.started_transport,
            peers_reached: traffic.map(|t| t.peers_reached),
            ops_received: traffic.map(|t| t.ops_received),
            ops_sent: traffic.map(|t| t.ops_sent),
        };
        let line = record.log_line();
        info!("{line}");
        super::console::line(&line);

        let Some(dir) = self.dir.lock().clone() else {
            debug!("bg-sync: no log directory set, window not recorded");
            return;
        };
        let _serialized = self.write.lock();
        let mut windows = read(&dir);
        windows.insert(0, record);
        windows.truncate(MAX_WINDOWS);
        if let Err(e) = write_atomic(&dir, &windows) {
            warn!("bg-sync: could not record the window in {LOG_FILE}: {e}");
        }
    }
}

impl Default for WindowLog {
    fn default() -> Self {
        Self::new()
    }
}

/// The recorded windows, newest first. Empty when the file is absent, over
/// [`MAX_FILE_BYTES`], or not this format (the next write replaces it with a
/// valid one); a refusal is a `warn!`, never an error to the caller.
pub fn read(dir: &Path) -> Vec<BgSyncWindow> {
    let path = dir.join(LOG_FILE);
    let file = match File::open(&path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(e) => {
            warn!("bg-sync: cannot open {}: {e}", path.display());
            return Vec::new();
        }
    };
    // Bounded by construction, not by a `metadata().len()` check that a file
    // growing in between would defeat.
    let mut bytes = Vec::new();
    if let Err(e) = file.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes) {
        warn!("bg-sync: cannot read {}: {e}", path.display());
        return Vec::new();
    }
    if bytes.len() as u64 > MAX_FILE_BYTES {
        warn!(
            "bg-sync: {} is over {MAX_FILE_BYTES} bytes, ignoring it",
            path.display()
        );
        return Vec::new();
    }
    match serde_json::from_slice::<LogFile>(&bytes) {
        Ok(parsed) if parsed.version == LOG_VERSION => {
            let mut windows = parsed.windows;
            windows.truncate(MAX_WINDOWS);
            windows
        }
        Ok(parsed) => {
            warn!(
                "bg-sync: {} is version {}, this build reads {LOG_VERSION}; ignoring it",
                path.display(),
                parsed.version
            );
            Vec::new()
        }
        Err(e) => {
            warn!(
                "bg-sync: {} does not parse, ignoring it: {e}",
                path.display()
            );
            Vec::new()
        }
    }
}

/// Replace the file with `windows`: write a sibling temp file, `sync_all` it,
/// rename it over the log. A reader sees the old file or the new one, never a
/// torn one. A failure removes the temp file before it is reported.
fn write_atomic(dir: &Path, windows: &[BgSyncWindow]) -> std::io::Result<()> {
    let tmp = dir.join(TMP_FILE);
    let body = serde_json::to_vec(&LogFile {
        version: LOG_VERSION,
        windows: windows.to_vec(),
    })
    .map_err(std::io::Error::other)?;
    let written = (|| {
        let mut file = File::create(&tmp)?;
        file.write_all(&body)?;
        file.sync_all()?;
        std::fs::rename(&tmp, dir.join(LOG_FILE))
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written
}

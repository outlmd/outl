//! The backend's `tracing` output, on stderr **and** in a file.
//!
//! A GUI launched from Finder, the Dock or a phone's home screen has nowhere to
//! send stderr, so every sync, iroh and boot line was lost on exactly the
//! devices where the app is hardest to debug. [`BackendLog`] is the writer for
//! `tracing_subscriber::fmt().with_writer` that fixes that, next to
//! [`lossy_stderr`](crate::lossy_stderr) because it writes to the same stderr
//! and two copies of that rule drift.
//!
//! Both halves are best-effort. A log that cannot be opened, written or rotated
//! drops the file half, says so once on stderr, and the app carries on: a log
//! must never take down the app that was only trying to describe itself.
//!
//! # Two shapes
//!
//! - [`BackendLog::truncate`] (mobile): one file holding one launch. A phone
//!   has nobody pruning it, and "what did *this* launch do" is the question.
//! - [`BackendLog::rotating`] (desktop): appends across launches, and past a
//!   size cap moves the live file to `<name>.1` and starts a fresh one.
//!
//! # When the buffer is flushed
//!
//! The fmt layer formats an event into a buffer and hands it over in a single
//! `write`, so one `write` is one event line. The file half sits behind a
//! `BufWriter`, because the sync path logs at `debug!` and a syscall per event
//! is a cost nobody reads the lines for. It is flushed:
//!
//! - on the line itself for WARN and ERROR, so a warning is on disk before the
//!   crash that usually follows it, and everything buffered before it with it;
//! - for the lower levels, when a second has passed since the last flush, and
//!   whenever the buffer fills.
//!
//! So a crash loses at most about a second of INFO and DEBUG lines and never a
//! warning. A quiet process can hold INFO lines until its next event; they
//! reach disk on that event, on the next warning or on [`Write::flush`].

use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use tracing::{Level, Metadata};
use tracing_subscriber::fmt::MakeWriter;

use crate::stdio::lossy_stderr;

/// The desktop's cap on `outl-backend.log` before it moves to `.1`.
pub const DESKTOP_BACKEND_LOG_CAP: u64 = 5 * 1024 * 1024;

/// How long INFO and DEBUG lines may wait in the buffer.
const FLUSH_EVERY: Duration = Duration::from_secs(1);

/// A `tracing` writer that fans every line out to stderr and the backend log.
///
/// Cheap to clone: every clone is the same sink.
#[derive(Clone)]
pub struct BackendLog {
    sink: Arc<Mutex<Sink>>,
}

struct Sink {
    file: Option<FileHalf>,
    mirror: Box<dyn Write + Send>,
}

struct FileHalf {
    out: BufWriter<File>,
    path: PathBuf,
    /// Bytes in the live file, counting what is still buffered.
    written: u64,
    /// `None` never rotates (the truncate-on-launch shape).
    cap: Option<u64>,
    last_flush: Instant,
}

impl BackendLog {
    /// Stderr only. What the writer degrades to when there is nowhere to put a
    /// file, and what a caller with no path uses.
    pub fn stderr_only() -> Self {
        Self::from_half(None)
    }

    /// Creates the file, **truncating** whatever a previous launch left.
    pub fn truncate(path: &Path) -> Self {
        Self::open_or_degrade(path, None, |path| {
            ensure_parent(path)?;
            File::create(path)
        })
    }

    /// Appends to the file and rotates it to `<path>.1` past `cap` bytes.
    pub fn rotating(path: &Path, cap: u64) -> Self {
        Self::open_or_degrade(path, Some(cap), |path| {
            ensure_parent(path)?;
            OpenOptions::new().create(true).append(true).open(path)
        })
    }

    fn open_or_degrade(
        path: &Path,
        cap: Option<u64>,
        open: impl FnOnce(&Path) -> io::Result<File>,
    ) -> Self {
        let half = open(path).and_then(|file| {
            let written = file.metadata()?.len();
            Ok(FileHalf {
                out: BufWriter::new(file),
                path: path.to_path_buf(),
                written,
                cap,
                last_flush: Instant::now(),
            })
        });
        match half {
            Ok(half) => Self::from_half(Some(half)),
            Err(err) => {
                report(&format!(
                    "outl: cannot open the backend log {}: {err}; logging to stderr only",
                    path.display()
                ));
                Self::from_half(None)
            }
        }
    }

    fn from_half(file: Option<FileHalf>) -> Self {
        Self {
            sink: Arc::new(Mutex::new(Sink {
                file,
                mirror: Box::new(lossy_stderr()),
            })),
        }
    }

    /// Replaces the stderr half, so a test can see what reached it.
    #[cfg(test)]
    fn with_mirror(self, mirror: Box<dyn Write + Send>) -> Self {
        lock(&self.sink).mirror = mirror;
        self
    }
}

fn ensure_parent(path: &Path) -> io::Result<()> {
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => fs::create_dir_all(parent),
        _ => Ok(()),
    }
}

/// One line on stderr, for the single message a dropped file half owes.
fn report(line: &str) {
    let _ = writeln!(lossy_stderr(), "{line}");
}

fn lock(sink: &Mutex<Sink>) -> MutexGuard<'_, Sink> {
    // A panic while logging must not turn every later log line into one.
    sink.lock().unwrap_or_else(PoisonError::into_inner)
}

impl FileHalf {
    /// Writes one event line, rotating first when it would cross the cap.
    fn write_line(&mut self, buf: &[u8], urgent: bool) -> io::Result<()> {
        if self
            .cap
            .is_some_and(|cap| self.written + buf.len() as u64 > cap)
            && self.written > 0
        {
            self.rotate()?;
        }
        self.out.write_all(buf)?;
        self.written += buf.len() as u64;
        if urgent || self.last_flush.elapsed() >= FLUSH_EVERY {
            self.flush()?;
        }
        Ok(())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.last_flush = Instant::now();
        self.out.flush()
    }

    /// Live file to `<path>.1`, then a fresh live file.
    fn rotate(&mut self) -> io::Result<()> {
        self.flush()?;
        let mut older = self.path.clone().into_os_string();
        older.push(".1");
        let older = PathBuf::from(older);
        // Windows refuses to rename onto an existing file.
        let _ = fs::remove_file(&older);
        fs::rename(&self.path, &older)?;
        let fresh = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&self.path)?;
        self.out = BufWriter::new(fresh);
        self.written = 0;
        Ok(())
    }
}

/// One event's writer. Holds the urgency, which only the metadata knows.
pub struct Tee {
    sink: Arc<Mutex<Sink>>,
    urgent: bool,
}

impl Write for Tee {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let mut sink = lock(&self.sink);
        if let Some(half) = sink.file.as_mut() {
            if let Err(err) = half.write_line(buf, self.urgent) {
                let path = half.path.display().to_string();
                sink.file = None;
                report(&format!(
                    "outl: cannot write the backend log {path}: {err}; logging to stderr only"
                ));
            }
        }
        // The line already went to the file; a closed stderr is not news.
        let _ = sink.mirror.write_all(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        let mut sink = lock(&self.sink);
        if let Some(half) = sink.file.as_mut() {
            let _ = half.flush();
        }
        let _ = sink.mirror.flush();
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for BackendLog {
    type Writer = Tee;

    fn make_writer(&'a self) -> Tee {
        // No metadata, so no level to judge by: flush rather than hold a line.
        Tee {
            sink: Arc::clone(&self.sink),
            urgent: true,
        }
    }

    fn make_writer_for(&'a self, meta: &Metadata<'_>) -> Tee {
        Tee {
            sink: Arc::clone(&self.sink),
            // `Level` orders by verbosity: ERROR is the smallest.
            urgent: *meta.level() <= Level::WARN,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stderr stand-in the test can read back.
    #[derive(Clone, Default)]
    struct Capture(Arc<Mutex<Vec<u8>>>);

    impl Write for Capture {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Capture {
        fn text(&self) -> String {
            let bytes = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            String::from_utf8_lossy(&bytes).into_owned()
        }
    }

    fn subscriber(log: BackendLog) -> impl tracing::Subscriber {
        tracing_subscriber::fmt()
            .with_writer(log)
            .with_ansi(false)
            .log_internal_errors(false)
            .finish()
    }

    fn read(path: &Path) -> String {
        fs::read_to_string(path).unwrap_or_default()
    }

    #[test]
    fn one_event_lands_on_both_sinks() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let path = tmp.path().join("outl-backend.log");
        let mirror = Capture::default();
        let log = BackendLog::rotating(&path, DESKTOP_BACKEND_LOG_CAP)
            .with_mirror(Box::new(mirror.clone()));

        tracing::subscriber::with_default(subscriber(log.clone()), || {
            tracing::warn!("sync peer unreachable");
        });

        assert!(read(&path).contains("sync peer unreachable"));
        assert!(mirror.text().contains("sync peer unreachable"));
    }

    #[test]
    fn a_warning_is_on_disk_without_an_explicit_flush() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let path = tmp.path().join("outl-backend.log");
        let log = BackendLog::rotating(&path, DESKTOP_BACKEND_LOG_CAP)
            .with_mirror(Box::new(Capture::default()));

        tracing::subscriber::with_default(subscriber(log.clone()), || {
            tracing::error!("boot failed");
        });

        assert!(read(&path).contains("boot failed"));
    }

    #[test]
    fn an_info_line_is_buffered_until_something_flushes_it() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let path = tmp.path().join("outl-backend.log");
        let log = BackendLog::rotating(&path, DESKTOP_BACKEND_LOG_CAP)
            .with_mirror(Box::new(Capture::default()));

        tracing::subscriber::with_default(subscriber(log.clone()), || {
            tracing::info!("delta applied");
        });
        assert_eq!(read(&path), "", "an INFO line must not cost a syscall");

        // A later warning carries everything buffered before it.
        tracing::subscriber::with_default(subscriber(log.clone()), || {
            tracing::warn!("peer dropped");
        });
        let text = read(&path);
        assert!(text.contains("delta applied") && text.contains("peer dropped"));
    }

    #[test]
    fn writing_past_the_cap_rotates_and_the_live_file_restarts_small() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let path = tmp.path().join("outl-backend.log");
        let older = tmp.path().join("outl-backend.log.1");
        let cap = 1024;
        let log = BackendLog::rotating(&path, cap).with_mirror(Box::new(Capture::default()));

        tracing::subscriber::with_default(subscriber(log.clone()), || {
            for n in 0..40 {
                tracing::warn!("line {n:02} {}", "x".repeat(60));
            }
        });

        let rotated = fs::metadata(&older)
            .expect("the rotated file is <name>.1")
            .len();
        assert!(
            rotated > 0 && rotated <= cap,
            "rotated file holds a full file"
        );
        let live = fs::metadata(&path).expect("live file").len();
        assert!(live < cap, "live file restarted small, was {live}");
        assert!(read(&path).contains("line 39"), "the newest line is live");
    }

    #[test]
    fn rotation_replaces_an_older_rotated_file() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let path = tmp.path().join("outl-backend.log");
        let older = tmp.path().join("outl-backend.log.1");
        fs::write(&older, "stale").expect("seed .1");
        fs::write(&path, vec![b'a'; 100]).expect("seed live");
        let log = BackendLog::rotating(&path, 150).with_mirror(Box::new(Capture::default()));

        tracing::subscriber::with_default(subscriber(log.clone()), || {
            tracing::warn!("{}", "b".repeat(100));
        });

        assert!(!read(&older).contains("stale"));
        assert!(read(&older).starts_with('a'));
    }

    #[test]
    fn rotating_appends_to_what_a_previous_launch_left() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let path = tmp.path().join("outl-backend.log");
        fs::write(&path, "earlier launch\n").expect("seed");
        let log = BackendLog::rotating(&path, DESKTOP_BACKEND_LOG_CAP)
            .with_mirror(Box::new(Capture::default()));

        tracing::subscriber::with_default(subscriber(log.clone()), || {
            tracing::warn!("this launch");
        });

        let text = read(&path);
        assert!(text.starts_with("earlier launch") && text.contains("this launch"));
    }

    #[test]
    fn truncate_clears_what_a_previous_launch_left() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let path = tmp.path().join("nested").join("outl-backend.log");
        fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        fs::write(&path, "earlier launch\n").expect("seed");
        let log = BackendLog::truncate(&path).with_mirror(Box::new(Capture::default()));

        tracing::subscriber::with_default(subscriber(log.clone()), || {
            tracing::warn!("this launch");
        });

        let text = read(&path);
        assert!(!text.contains("earlier launch") && text.contains("this launch"));
    }

    #[test]
    fn a_missing_parent_is_created() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let path = tmp.path().join("a").join("b").join("outl-backend.log");
        let log = BackendLog::rotating(&path, 1024).with_mirror(Box::new(Capture::default()));
        tracing::subscriber::with_default(subscriber(log.clone()), || {
            tracing::warn!("hello");
        });
        assert!(read(&path).contains("hello"));
    }

    /// Both failure shapes must leave a writer that still mirrors to stderr.
    fn assert_degrades(path: &Path) {
        let mirror = Capture::default();
        let log = BackendLog::rotating(path, 1024).with_mirror(Box::new(mirror.clone()));
        tracing::subscriber::with_default(subscriber(log.clone()), || {
            tracing::warn!("still here");
        });
        assert!(mirror.text().contains("still here"));
        assert!(!path.exists());
    }

    #[test]
    fn a_parent_that_is_a_regular_file_degrades_to_stderr() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let blocker = tmp.path().join("not-a-dir");
        fs::write(&blocker, b"x").expect("write blocker");
        assert_degrades(&blocker.join("outl-backend.log"));
    }

    #[cfg(unix)]
    #[test]
    fn an_unwritable_dir_degrades_to_stderr() {
        use std::os::unix::fs::PermissionsExt as _;

        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path().join("logs");
        fs::create_dir(&dir).expect("mkdir");
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o555)).expect("chmod");
        // 0o555 does not stop root, and the assertion would then be about a
        // file that exists.
        let writable = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dir.join("probe"))
            .is_ok();
        if writable {
            fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).expect("chmod");
            eprintln!("skipped: the directory is writable despite 0o555 (root)");
            return;
        }
        assert_degrades(&dir.join("outl-backend.log"));
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).expect("chmod");
    }

    #[test]
    fn stderr_only_mirrors_and_creates_nothing() {
        let mirror = Capture::default();
        let log = BackendLog::stderr_only().with_mirror(Box::new(mirror.clone()));
        tracing::subscriber::with_default(subscriber(log.clone()), || {
            tracing::info!("just stderr");
        });
        assert!(mirror.text().contains("just stderr"));
    }
}

//! Whether the plugin's log file can be opened, decided before the plugin runs.
//!
//! `tauri_plugin_log`'s `LogDir` target creates the OS log directory and opens
//! `<dir>/outl.log` (create + append) inside its setup. When the file is at or
//! over `max_file_size`, the default `KeepOne` strategy then removes it and
//! reopens. Any `io::Error` on that path is returned from the plugin's
//! initialization, `tauri::Builder::build` returns `Err(PluginInitialization)`
//! and the `.expect` in `run()` panics (Sentry OUTL-8). A log file the app
//! cannot open must cost the file target, never the launch.
//!
//! The plugin has to keep owning the `log` crate slot (see `run()`), so the
//! file target is left out when [`probe_log_file`] says it would fail, instead
//! of registering the plugin late and retrying.

use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};

/// `identifier` in `tauri.conf.json`, which Tauri puts in the log directory.
/// A test pins the two together.
pub(crate) const APP_IDENTIFIER: &str = "app.outl.desktop";

/// The plugin's file: `productName` plus `.log`.
pub(crate) const PLUGIN_LOG_FILE: &str = "outl.log";

/// The tracing subscriber's file, in the same folder.
pub(crate) const BACKEND_LOG_FILE: &str = "outl-backend.log";

/// The plugin's default `max_file_size`. `run()` passes it explicitly so the
/// probe and the plugin cannot disagree about when the rotation step runs.
pub(crate) const PLUGIN_MAX_FILE_SIZE: u128 = 40_000;

/// What the plugin's file target should do.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum FileTarget {
    /// The file opens and, if it rotates, can be replaced.
    Keep,
    /// Leave the target out; `path` and `error` say why, for one message.
    Skip { path: PathBuf, error: String },
}

/// The directory `AppHandle::path().app_log_dir()` resolves to, computed
/// without an app so it is known before the Tauri builder exists.
///
/// Same rule as Tauri: `~/Library/Logs/<id>` on macOS, `<local data dir>/<id>/logs`
/// elsewhere. The table in `docs/desktop-troubleshooting.md` lists both.
pub(crate) fn app_log_dir() -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        dirs::home_dir().map(|home| home.join("Library").join("Logs").join(APP_IDENTIFIER))
    } else {
        dirs::data_local_dir().map(|data| data.join(APP_IDENTIFIER).join("logs"))
    }
}

/// The backend's own log, `outl-backend.log` beside the plugin's `outl.log`.
///
/// A different name on purpose: the plugin rotates (and, with `KeepOne`,
/// deletes) its file, and two writers must never share one. Resolved from
/// [`app_log_dir`] before the Tauri app exists. A missing or unwritable folder
/// degrades to stderr only; `BackendLog` reports that once.
pub(crate) fn backend_log(dir: Option<&Path>) -> outl_telemetry::BackendLog {
    match dir {
        Some(dir) => outl_telemetry::BackendLog::rotating(
            &dir.join(BACKEND_LOG_FILE),
            outl_telemetry::DESKTOP_BACKEND_LOG_CAP,
        ),
        None => outl_telemetry::BackendLog::stderr_only(),
    }
}

/// Does what `RotatingFile::new` does, one step ahead of it.
///
/// 1. `create_dir_all(dir)`.
/// 2. open `<dir>/outl.log` with create + append.
/// 3. if the file is already at the size cap, `KeepOne` removes it, which needs
///    write access to the directory. A scratch file proves that without
///    touching the log.
pub(crate) fn probe_log_file(dir: Option<&Path>) -> FileTarget {
    let Some(dir) = dir else {
        return FileTarget::Skip {
            path: PathBuf::from(PLUGIN_LOG_FILE),
            error: "no home directory to put the log folder in".to_string(),
        };
    };
    let path = dir.join(PLUGIN_LOG_FILE);
    match try_open(dir, &path) {
        Ok(()) => FileTarget::Keep,
        Err(err) => FileTarget::Skip {
            path,
            error: err.to_string(),
        },
    }
}

fn try_open(dir: &Path, path: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    let file = OpenOptions::new().create(true).append(true).open(path)?;
    if u128::from(file.metadata()?.len()) >= PLUGIN_MAX_FILE_SIZE {
        let scratch = dir.join(format!("{PLUGIN_LOG_FILE}.probe"));
        // `create_new`: never clobber a file we did not make.
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&scratch)?
            .flush()?;
        fs::remove_file(&scratch)?;
    }
    Ok(())
}

/// Tells the user once that the file target was dropped, through the two
/// places a launch with no terminal can still be read: stderr and `tracing`.
pub(crate) fn report_skipped(target: &FileTarget) {
    let FileTarget::Skip { path, error } = target else {
        return;
    };
    let _ = writeln!(
        outl_telemetry::lossy_stderr(),
        "outl: cannot open the log file {}: {error}; continuing without it",
        path.display()
    );
    tracing::warn!(path = %path.display(), error = %error, "log file unavailable, continuing without it");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skipped(target: &FileTarget) -> bool {
        matches!(target, FileTarget::Skip { .. })
    }

    #[test]
    fn a_writable_dir_keeps_the_file_target() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path().join("logs");
        assert_eq!(probe_log_file(Some(&dir)), FileTarget::Keep);
        assert!(dir.join(PLUGIN_LOG_FILE).exists());
    }

    #[test]
    fn no_home_directory_skips() {
        assert!(skipped(&probe_log_file(None)));
    }

    #[test]
    fn a_log_dir_under_a_regular_file_skips() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let blocker = tmp.path().join("not-a-dir");
        fs::write(&blocker, b"x").expect("write blocker");
        let target = probe_log_file(Some(&blocker.join("logs")));
        let FileTarget::Skip { path, error } = target else {
            panic!("expected Skip");
        };
        assert!(path.ends_with(PLUGIN_LOG_FILE));
        assert!(!error.is_empty());
    }

    #[cfg(unix)]
    mod unix {
        use super::*;
        use std::os::unix::fs::PermissionsExt as _;

        /// A `0o555` directory still lets root write, so those tests would
        /// pass for the wrong reason there.
        fn is_root() -> bool {
            // SAFETY: `geteuid` has no preconditions and cannot fail.
            unsafe { libc::geteuid() == 0 }
        }

        fn read_only(dir: &Path) {
            fs::set_permissions(dir, fs::Permissions::from_mode(0o555)).expect("chmod");
        }

        fn restore(dir: &Path) {
            fs::set_permissions(dir, fs::Permissions::from_mode(0o755)).expect("chmod");
        }

        #[test]
        fn an_unwritable_dir_skips() {
            if is_root() {
                eprintln!("skipped: running as root, 0o555 does not stop root");
                return;
            }
            let tmp = tempfile::tempdir().expect("tempdir");
            read_only(tmp.path());
            let target = probe_log_file(Some(&tmp.path().join("logs")));
            restore(tmp.path());
            assert!(skipped(&target), "{target:?}");
        }

        #[test]
        fn a_full_log_in_a_read_only_dir_skips_because_rotation_would_remove_it() {
            if is_root() {
                eprintln!("skipped: running as root, 0o555 does not stop root");
                return;
            }
            let tmp = tempfile::tempdir().expect("tempdir");
            let log = tmp.path().join(PLUGIN_LOG_FILE);
            fs::write(&log, vec![b'x'; PLUGIN_MAX_FILE_SIZE as usize]).expect("seed log");
            // The file itself stays writable, so opening it works; only the
            // directory entry is protected, which is what `remove_file` needs.
            read_only(tmp.path());
            let target = probe_log_file(Some(tmp.path()));
            restore(tmp.path());
            assert!(skipped(&target), "{target:?}");
        }

        #[test]
        fn a_small_log_in_a_read_only_dir_is_kept() {
            if is_root() {
                eprintln!("skipped: running as root, 0o555 does not stop root");
                return;
            }
            let tmp = tempfile::tempdir().expect("tempdir");
            fs::write(tmp.path().join(PLUGIN_LOG_FILE), b"x").expect("seed log");
            read_only(tmp.path());
            let target = probe_log_file(Some(tmp.path()));
            restore(tmp.path());
            assert_eq!(target, FileTarget::Keep);
        }
    }

    #[test]
    fn the_backend_log_never_shares_the_plugins_file() {
        assert_ne!(BACKEND_LOG_FILE, PLUGIN_LOG_FILE);
    }

    #[test]
    fn the_backend_log_lands_in_the_log_dir_and_a_missing_dir_does_not_panic() {
        use std::io::Write as _;
        use tracing_subscriber::fmt::MakeWriter as _;

        let tmp = tempfile::tempdir().expect("tempdir");
        let log = backend_log(Some(tmp.path()));
        let mut line = log.make_writer();
        line.write_all(b"WARN boot\n").expect("write");
        assert!(fs::read_to_string(tmp.path().join(BACKEND_LOG_FILE))
            .expect("backend log")
            .contains("WARN boot"));

        let mut none = backend_log(None).make_writer();
        none.write_all(b"stderr only\n").expect("write");
    }

    #[test]
    fn the_identifier_matches_tauri_conf() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).expect("tauri.conf.json");
        assert_eq!(conf["identifier"], APP_IDENTIFIER);
    }

    #[test]
    fn the_plugin_file_is_the_product_name() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).expect("tauri.conf.json");
        assert_eq!(
            format!("{}.log", conf["productName"].as_str().unwrap_or_default()),
            PLUGIN_LOG_FILE
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_linux_dir_ends_with_the_identifier_and_logs() {
        if let Some(dir) = app_log_dir() {
            assert!(dir.ends_with("app.outl.desktop/logs"), "{dir:?}");
        }
    }
}

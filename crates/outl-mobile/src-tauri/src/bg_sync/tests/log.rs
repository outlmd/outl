//! The window log: ordering, atomic writes, tolerance of a bad file, and the
//! exactly-once close.

use std::collections::BTreeSet;

use super::super::drive::TrafficDelta;
use super::window_log::{
    BgSyncWindow, WindowLog, LOG_FILE, MAX_FILE_BYTES, MAX_IN_FLIGHT, MAX_WINDOWS, TMP_FILE,
};
use super::*;

fn synced(received: u64) -> WindowResult {
    WindowResult {
        outcome: BgOutcome::Synced,
        started_transport: false,
        traffic: Some(TrafficDelta {
            peers_reached: 1,
            ops_received: received,
            ops_sent: 0,
        }),
    }
}

fn log_in(dir: &Path) -> WindowLog {
    let log = WindowLog::new();
    log.set_dir(dir.to_path_buf());
    log
}

fn file_names(dir: &Path) -> BTreeSet<String> {
    std::fs::read_dir(dir)
        .expect("read_dir")
        .map(|entry| entry.expect("entry").file_name().to_string_lossy().into())
        .collect()
}

fn one_window(log: &WindowLog) {
    let id = log.begin(WindowKind::Refresh);
    log.finish(id, synced(1));
}

#[test]
fn the_log_keeps_the_twenty_newest_windows_newest_first() {
    let dir = tempfile::tempdir().expect("tempdir");
    let log = log_in(dir.path());
    for i in 0..25u64 {
        let id = log.begin(WindowKind::Refresh);
        log.finish(id, synced(i));
    }
    let marks: Vec<Option<u64>> = window_log::read(dir.path())
        .iter()
        .map(|w| w.ops_received)
        .collect();
    let expected: Vec<Option<u64>> = (5..25u64).rev().map(Some).collect();
    assert_eq!(marks.len(), MAX_WINDOWS);
    assert_eq!(marks, expected);
}

#[test]
fn a_write_leaves_one_parseable_file_and_no_temp_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    let log = log_in(dir.path());
    for _ in 0..3 {
        one_window(&log);
    }
    assert_eq!(
        file_names(dir.path()),
        BTreeSet::from([LOG_FILE.to_string()])
    );
    let raw = std::fs::read(dir.path().join(LOG_FILE)).expect("read");
    let parsed: serde_json::Value = serde_json::from_slice(&raw).expect("valid JSON");
    assert_eq!(parsed["version"], 1);
    assert_eq!(parsed["windows"].as_array().map(Vec::len), Some(3));
}

/// One fixed temp name, so a crash between create and rename leaves at most
/// one stale file, and the next write takes it over.
#[test]
fn a_stale_temp_file_is_replaced_not_accumulated() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join(TMP_FILE), "left over from a crash").expect("write");
    let log = log_in(dir.path());
    one_window(&log);
    one_window(&log);
    assert_eq!(
        file_names(dir.path()),
        BTreeSet::from([LOG_FILE.to_string()])
    );
}

#[test]
fn a_corrupt_file_is_tolerated_and_rewritten_valid() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join(LOG_FILE), "{{{ not json").expect("write");
    assert!(window_log::read(dir.path()).is_empty());

    let log = log_in(dir.path());
    one_window(&log);
    assert_eq!(window_log::read(dir.path()).len(), 1);
    let raw = std::fs::read(dir.path().join(LOG_FILE)).expect("read");
    assert!(serde_json::from_slice::<serde_json::Value>(&raw).is_ok());
}

/// Refused on size alone: this file would parse, which is what proves the
/// bound is not the parser's.
#[test]
fn an_oversized_file_is_refused_and_rewritten() {
    let dir = tempfile::tempdir().expect("tempdir");
    let padding = " ".repeat(usize::try_from(MAX_FILE_BYTES).expect("fits") + 1);
    let valid_but_huge = format!(r#"{{"version":1,"windows":[]}}{padding}"#);
    std::fs::write(dir.path().join(LOG_FILE), &valid_but_huge).expect("write");
    assert!(window_log::read(dir.path()).is_empty());

    let log = log_in(dir.path());
    one_window(&log);
    let size = std::fs::metadata(dir.path().join(LOG_FILE))
        .expect("meta")
        .len();
    assert!(size < MAX_FILE_BYTES, "the rewrite replaced the huge file");
    assert_eq!(window_log::read(dir.path()).len(), 1);
}

#[test]
fn a_file_from_another_version_is_ignored() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join(LOG_FILE), r#"{"version":2,"windows":[]}"#).expect("write");
    assert!(window_log::read(dir.path()).is_empty());
}

#[test]
fn expired_then_a_late_finish_leaves_one_expired_record() {
    let dir = tempfile::tempdir().expect("tempdir");
    let log = log_in(dir.path());
    let id = log.begin(WindowKind::Flush);
    log.expired(id);
    log.finish(id, synced(3));
    let windows = window_log::read(dir.path());
    assert_eq!(windows.len(), 1);
    assert_eq!(windows[0].outcome, BgOutcome::Expired);
    assert_eq!(windows[0].peers_reached, None);
    assert_eq!(windows[0].ops_received, None);
    assert_eq!(windows[0].ops_sent, None);
}

#[test]
fn finish_then_expired_leaves_one_record_that_is_not_expired() {
    let dir = tempfile::tempdir().expect("tempdir");
    let log = log_in(dir.path());
    let id = log.begin(WindowKind::Flush);
    log.finish(id, synced(3));
    log.expired(id);
    let windows = window_log::read(dir.path());
    assert_eq!(windows.len(), 1);
    assert_eq!(windows[0].outcome, BgOutcome::Synced);
    assert_eq!(windows[0].ops_received, Some(3));
}

#[test]
fn an_unknown_kind_code_is_recorded_as_unknown_and_never_panics() {
    let dir = tempfile::tempdir().expect("tempdir");
    let log = log_in(dir.path());
    for code in [3u8, 7, 255] {
        let id = log.begin(WindowKind::from_code(code));
        log.finish(id, synced(0));
    }
    let windows = window_log::read(dir.path());
    assert_eq!(windows.len(), 3);
    assert!(windows.iter().all(|w| w.kind == WindowKind::Unknown));
    let raw = std::fs::read_to_string(dir.path().join(LOG_FILE)).expect("read");
    assert!(raw.contains(r#""kind":"unknown""#));
}

#[test]
fn without_a_log_directory_nothing_is_written_and_nothing_panics() {
    let bystander = tempfile::tempdir().expect("tempdir");
    let log = WindowLog::new();
    one_window(&log);
    let id = log.begin(WindowKind::Android);
    log.expired(id);
    assert!(file_names(bystander.path()).is_empty());
}

#[test]
fn the_file_lives_in_the_directory_given_and_nowhere_else() {
    let given = tempfile::tempdir().expect("tempdir");
    let elsewhere = tempfile::tempdir().expect("tempdir");
    let log = log_in(given.path());
    one_window(&log);
    assert_eq!(
        file_names(given.path()),
        BTreeSet::from([LOG_FILE.to_string()])
    );
    assert!(file_names(elsewhere.path()).is_empty());
}

/// A directory that is gone costs the record, not the process.
#[test]
fn a_directory_that_cannot_be_written_is_not_a_panic() {
    let root = tempfile::tempdir().expect("tempdir");
    let missing = root.path().join("not").join("there");
    let log = log_in(&missing);
    one_window(&log);
    assert!(!missing.exists(), "the log never creates the directory");
    assert!(file_names(root.path()).is_empty());
}

#[test]
fn ids_start_at_one_and_are_never_reissued() {
    let log = WindowLog::new();
    let (a, b) = (
        log.begin(WindowKind::Refresh),
        log.begin(WindowKind::Refresh),
    );
    assert_eq!((a, b), (1, 2));
    log.finish(a, synced(0));
    assert_eq!(log.begin(WindowKind::Refresh), 3);
}

#[test]
fn closing_a_window_nobody_opened_records_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let log = log_in(dir.path());
    log.finish(42, synced(1));
    log.expired(42);
    log.finish(0, synced(1));
    assert!(window_log::read(dir.path()).is_empty());
}

/// What cleans up a window that was begun and never closed: the table is
/// bounded, oldest first.
#[test]
fn the_table_of_open_windows_is_bounded() {
    let dir = tempfile::tempdir().expect("tempdir");
    let log = log_in(dir.path());
    let ids: Vec<u64> = (0..MAX_IN_FLIGHT + 8)
        .map(|_| log.begin(WindowKind::Refresh))
        .collect();
    log.finish(ids[0], synced(1));
    assert!(
        window_log::read(dir.path()).is_empty(),
        "evicted, not leaked"
    );
    log.finish(*ids.last().expect("last"), synced(2));
    assert_eq!(window_log::read(dir.path()).len(), 1);
}

#[test]
fn windows_closing_at_once_do_not_lose_a_record() {
    let dir = tempfile::tempdir().expect("tempdir");
    let log = log_in(dir.path());
    std::thread::scope(|scope| {
        for i in 0..16u64 {
            let log = &log;
            scope.spawn(move || {
                let id = log.begin(WindowKind::Processing);
                log.finish(id, synced(i));
            });
        }
    });
    let windows = window_log::read(dir.path());
    assert_eq!(windows.len(), 16);
    let seen: BTreeSet<Option<u64>> = windows.iter().map(|w| w.ops_received).collect();
    assert_eq!(seen.len(), 16, "every window is there exactly once");
}

#[test]
fn a_record_carries_when_it_started_and_how_long_it_took() {
    let dir = tempfile::tempdir().expect("tempdir");
    let log = log_in(dir.path());
    let id = log.begin(WindowKind::Refresh);
    std::thread::sleep(Duration::from_millis(40));
    log.finish(id, synced(0));
    let record: BgSyncWindow = window_log::read(dir.path()).remove(0);
    assert!(record.duration_ms >= 40 && record.duration_ms < 5_000);
    assert!(chrono::DateTime::parse_from_rfc3339(&record.started_at).is_ok());
}

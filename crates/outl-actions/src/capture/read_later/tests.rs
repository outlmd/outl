use std::fs;
use std::path::Path;

use outl_core::hlc::HlcGenerator;
use outl_core::workspace::Workspace;
use ulid::Ulid;

use super::super::tests::{day_of, stage_capture, texts, ws, T0};
use super::super::*;
use crate::dates::journal_slug;
use crate::page::find_by_slug;

const LINK: &str = "https://example.com/post?id=7";

/// A drain that lands through the real actions, with `verdict` answering
/// every read-later record and counting how often it was asked.
fn drain_with(
    w: &mut Workspace,
    hlc: &HlcGenerator,
    dir: &Path,
    verdict: ReadLaterVerdict,
    asked: &mut Vec<String>,
) -> DrainReport {
    drain_captures_with_read_later(
        dir,
        day_of,
        &mut |c| {
            asked.push(c.url().unwrap_or_default().to_string());
            verdict
        },
        |capture, day| {
            let page = capture_page(w, hlc, day)?;
            land_capture(w, hlc, page, capture)?;
            Ok::<_, ActionError>(page)
        },
    )
    .unwrap()
}

#[test]
fn a_capture_file_without_kind_lands_as_a_line() {
    // What every Swift-written file and every file from before
    // read-later looks like: three keys, no `kind`, no `url`.
    let dir = tempfile::tempdir().unwrap();
    let id = Ulid::from_datetime(capture_instant(T0));
    fs::write(
        dir.path().join(format!("{id}.json")),
        br#"{"text":"call the venue","captured_at_ms":1760000000000,"source":"intent"}"#,
    )
    .unwrap();

    let (pending, skipped) = pending_captures(dir.path());
    assert_eq!(skipped, 0);
    assert_eq!(pending[0].kind(), CaptureKind::Line);
    assert_eq!(pending[0].url(), None);

    let (mut w, hlc) = ws();
    let mut asked = Vec::new();
    drain_with(
        &mut w,
        &hlc,
        dir.path(),
        ReadLaterVerdict::Handled,
        &mut asked,
    );

    let page = find_by_slug(&w, &journal_slug(day_of(T0))).unwrap();
    assert_eq!(texts(&w, page), ["call the venue"]);
    assert!(
        asked.is_empty(),
        "a line never reaches the read-later callback"
    );
}

#[test]
fn a_line_record_serializes_without_kind_or_url() {
    let record = CaptureRecord {
        text: "call the venue".to_string(),
        captured_at_ms: T0,
        source: "intent".to_string(),
        kind: CaptureKind::Line,
        url: None,
    };

    assert_eq!(
        serde_json::to_string(&record).unwrap(),
        r#"{"text":"call the venue","captured_at_ms":1760000000000,"source":"intent"}"#,
        "a line must stay byte-identical to the format before `kind`"
    );
    let back: CaptureRecord =
        serde_json::from_slice(&serde_json::to_vec(&record).unwrap()).unwrap();
    assert_eq!(back, record);
}

#[test]
fn a_read_later_file_carries_kind_url_and_the_url_as_text() {
    let dir = tempfile::tempdir().unwrap();

    let path = write_read_later(dir.path(), &format!("  {LINK}\n"), "cli", T0).unwrap();

    let raw: serde_json::Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(raw["kind"], "read-later");
    assert_eq!(raw["url"], LINK);
    assert_eq!(raw["text"], LINK, "an old reader lands the link as a line");
    assert_eq!(raw["source"], "cli");
    let (pending, _) = pending_captures(dir.path());
    assert_eq!(pending[0].kind(), CaptureKind::ReadLater);
    assert_eq!(pending[0].url(), Some(LINK));
}

#[test]
fn only_http_and_https_links_are_written() {
    let dir = tempfile::tempdir().unwrap();
    for bad in [
        "ftp://example.com/file",
        "file:///etc/passwd",
        "javascript:alert(1)",
        "example.com/post",
        "https://",
        "https:///path",
        "https://exa mple.com",
        "https://example.com\nhttps://other.example",
    ] {
        assert!(
            matches!(
                write_read_later(dir.path(), bad, "cli", T0),
                Err(ActionError::InvalidReadLaterUrl(_))
            ),
            "{bad:?} must be refused"
        );
    }
    assert!(matches!(
        write_read_later(dir.path(), "  ", "cli", T0),
        Err(ActionError::EmptyCapture)
    ));
    assert!(write_read_later(dir.path(), "HTTP://Example.com", "cli", T0).is_ok());
    assert_eq!(
        fs::read_dir(dir.path()).unwrap().count(),
        1,
        "a refused link leaves nothing behind"
    );
}

#[test]
fn a_read_later_fallback_lands_the_url_as_a_line() {
    let dir = tempfile::tempdir().unwrap();
    write_read_later(dir.path(), LINK, "cli", T0).unwrap();
    let (mut w, hlc) = ws();
    let mut asked = Vec::new();

    let report = drain_with(
        &mut w,
        &hlc,
        dir.path(),
        ReadLaterVerdict::Fallback,
        &mut asked,
    );

    let page = find_by_slug(&w, &journal_slug(day_of(T0))).unwrap();
    assert_eq!(texts(&w, page), [LINK]);
    assert_eq!(asked, [LINK]);
    assert_eq!(report.landed.len(), 1);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn a_handled_read_later_is_deleted_without_landing() {
    let dir = tempfile::tempdir().unwrap();
    write_read_later(dir.path(), LINK, "cli", T0).unwrap();
    let (mut w, hlc) = ws();
    let mut asked = Vec::new();

    let report = drain_with(
        &mut w,
        &hlc,
        dir.path(),
        ReadLaterVerdict::Handled,
        &mut asked,
    );

    assert!(report.landed.is_empty());
    assert_eq!(report.skipped, 0);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    assert!(find_by_slug(&w, &journal_slug(day_of(T0))).is_none());
}

#[test]
fn a_kept_read_later_stays_and_is_counted() {
    let dir = tempfile::tempdir().unwrap();
    write_read_later(dir.path(), LINK, "cli", T0).unwrap();
    stage_capture(dir.path(), T0 + 1_000, "a plain line");
    let (mut w, hlc) = ws();
    let mut asked = Vec::new();

    let report = drain_with(&mut w, &hlc, dir.path(), ReadLaterVerdict::Keep, &mut asked);

    assert_eq!(report.skipped, 1);
    assert_eq!(report.landed.len(), 1, "the line beside it still lands");
    let (left, _) = pending_captures(dir.path());
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].kind(), CaptureKind::ReadLater);
}

#[test]
fn replaying_a_read_later_drain_lands_one_block() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_read_later(dir.path(), LINK, "cli", T0).unwrap();
    let saved = fs::read(&path).unwrap();
    let (mut w, hlc) = ws();
    let mut asked = Vec::new();
    drain_with(
        &mut w,
        &hlc,
        dir.path(),
        ReadLaterVerdict::Fallback,
        &mut asked,
    );
    // The delete never happened: the file is back for a second drain.
    fs::write(&path, saved).unwrap();

    drain_with(
        &mut w,
        &hlc,
        dir.path(),
        ReadLaterVerdict::Fallback,
        &mut asked,
    );

    let page = find_by_slug(&w, &journal_slug(day_of(T0))).unwrap();
    assert_eq!(texts(&w, page), [LINK]);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn the_plain_drain_treats_read_later_as_a_line() {
    let dir = tempfile::tempdir().unwrap();
    write_read_later(dir.path(), LINK, "cli", T0).unwrap();
    let (mut w, hlc) = ws();

    drain_capture_dir(&mut w, &hlc, dir.path(), day_of).unwrap();

    let page = find_by_slug(&w, &journal_slug(day_of(T0))).unwrap();
    assert_eq!(texts(&w, page), [LINK]);
}

#[test]
fn the_attempt_counter_counts_persists_and_reads_garbage_as_zero() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_read_later(dir.path(), LINK, "cli", T0).unwrap();

    assert_eq!(read_later_attempts(&path), 0);
    assert_eq!(record_read_later_attempt(&path).unwrap(), 1);
    assert_eq!(record_read_later_attempt(&path).unwrap(), 2);
    assert_eq!(read_later_attempts(&path), 2, "a fresh read sees the file");

    fs::write(path.with_extension("attempts"), "not a number").unwrap();
    assert_eq!(read_later_attempts(&path), 0);
    assert_eq!(record_read_later_attempt(&path).unwrap(), 1);
}

#[test]
fn the_counter_is_never_read_as_a_capture() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_read_later(dir.path(), LINK, "cli", T0).unwrap();
    record_read_later_attempt(&path).unwrap();

    let (pending, skipped) = pending_captures(dir.path());

    assert_eq!(pending.len(), 1);
    assert_eq!(skipped, 0);
}

#[test]
fn a_drain_removes_the_counter_with_the_capture() {
    for verdict in [ReadLaterVerdict::Handled, ReadLaterVerdict::Fallback] {
        let dir = tempfile::tempdir().unwrap();
        let path = write_read_later(dir.path(), LINK, "cli", T0).unwrap();
        record_read_later_attempt(&path).unwrap();
        let (mut w, hlc) = ws();

        drain_with(&mut w, &hlc, dir.path(), verdict, &mut Vec::new());

        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0, "{verdict:?}");
    }
}

#[test]
fn a_kept_capture_keeps_its_counter() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_read_later(dir.path(), LINK, "cli", T0).unwrap();
    record_read_later_attempt(&path).unwrap();
    let (mut w, hlc) = ws();

    drain_with(
        &mut w,
        &hlc,
        dir.path(),
        ReadLaterVerdict::Keep,
        &mut Vec::new(),
    );

    assert_eq!(read_later_attempts(&path), 1);
}

//! Read-later captures: a link saved to the inbox for a client to fetch.
//!
//! **The compatibility rule.** `text` always holds the line the capture
//! becomes, so a record with no `kind` is a line capture, and a
//! read-later record written as `text = url` lands as an ordinary
//! journal line on a reader that has never heard of `kind`. serde
//! ignores unknown keys, which is why the Swift writer and every build
//! older than this one keep working in both directions. Nothing here
//! may make `text` optional or move the line into `url`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{publish, CaptureRecord, PendingCapture};
use crate::error::ActionError;

/// What a capture file holds, as the `kind` key spells it.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum CaptureKind {
    /// One line of text. The default, and what a file with no `kind`
    /// key is.
    #[default]
    Line,
    /// A link a client may fetch before it lands. `text` is the URL
    /// itself, so a reader that does not fetch lands a usable line.
    ReadLater,
}

impl CaptureKind {
    /// `skip_serializing_if` predicate: a line capture writes no `kind`
    /// key, so its file is byte-identical to the pre-`kind` format.
    pub fn is_line(&self) -> bool {
        *self == Self::Line
    }
}

/// What the drain does with a [`CaptureKind::ReadLater`] file once the
/// caller has looked at it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadLaterVerdict {
    /// The caller did everything it was going to do with the link.
    /// Delete the file and land nothing.
    Handled,
    /// The caller declines. Land the `text` line like any capture, then
    /// delete the file.
    Fallback,
    /// Not yet (the caller wants to retry later). Leave the file and
    /// count it in `DrainReport::skipped`.
    Keep,
}

impl PendingCapture {
    /// What this capture is. A file with no `kind` key is a line.
    pub fn kind(&self) -> CaptureKind {
        self.record.kind
    }

    /// The link of a read-later capture, as written. `None` for a line,
    /// and for a read-later file a hand-written producer left without
    /// one: a caller that gets `None` there answers
    /// [`ReadLaterVerdict::Fallback`] and the `text` line lands.
    pub fn url(&self) -> Option<&str> {
        self.record.url.as_deref()
    }
}

/// Write a read-later capture for `url` into `dir` and return the file
/// it published.
///
/// Same publication as [`super::write_capture`] (create-temp, fsync,
/// rename, ULID from `captured_at_ms`). Only `http` and `https` links
/// are accepted, because a fetcher will act on what this file says and
/// the inbox is read by processes this crate did not run. The record
/// carries `kind: read-later`, `url`, and `text = url`.
pub fn write_read_later(
    dir: &Path,
    url: &str,
    source: &str,
    captured_at_ms: i64,
) -> Result<PathBuf, ActionError> {
    let url = url.trim();
    if url.is_empty() {
        return Err(ActionError::EmptyCapture);
    }
    if !is_web_url(url) {
        return Err(ActionError::InvalidReadLaterUrl(url.to_string()));
    }
    publish(
        dir,
        &CaptureRecord {
            text: url.to_string(),
            captured_at_ms,
            source: source.to_string(),
            kind: CaptureKind::ReadLater,
            url: Some(url.to_string()),
        },
    )
}

/// How many times a read-later capture may fail to deliver before the
/// drain gives up on it and lands the `text` line.
pub const MAX_READ_LATER_ATTEMPTS: u32 = 3;

/// The counter file that sits beside a capture: `<ULID>.attempts`.
///
/// It is a sibling and never part of the record, because the inbox is
/// written by processes this crate did not run (an iOS extension) and the
/// record format must stay byte-identical. `pending_captures` only reads
/// `<ULID>.json`, so the counter can never be mistaken for a capture, and
/// `remove_capture` deletes it with the capture on every drain.
pub(super) fn attempts_path(capture: &Path) -> PathBuf {
    capture.with_extension("attempts")
}

/// Failed deliveries recorded for `capture`. A missing or unreadable
/// counter reads as 0: the cap is a courtesy to the user, so a damaged
/// file must not freeze a link.
pub fn read_later_attempts(capture: &Path) -> u32 {
    std::fs::read_to_string(attempts_path(capture))
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(0)
}

/// Count one more failed delivery for `capture` and return the new total.
/// Written atomically, so a crash leaves the old count or the new one.
pub fn record_read_later_attempt(capture: &Path) -> std::io::Result<u32> {
    let next = read_later_attempts(capture).saturating_add(1);
    outl_md::atomic::write_atomic(attempts_path(capture), next.to_string().as_bytes())?;
    Ok(next)
}

/// `http://` or `https://` (scheme case-insensitive), a non-empty host,
/// and no whitespace or control character anywhere: a link is one token,
/// and `text` has to stay the one line it becomes.
fn is_web_url(url: &str) -> bool {
    if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let Some((scheme, rest)) = url.split_once("://") else {
        return false;
    };
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return false;
    }
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    !host.is_empty()
}

#[cfg(test)]
mod tests;

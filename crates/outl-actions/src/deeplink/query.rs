//! The `?append=…` half of `outl://daily/…`: a strict query-string reader.
//!
//! A link can **propose** a block, never write one. Everything this module
//! returns is still untrusted text that a client has to put in front of the
//! user before anything reaches the op log (see `docs/deep-links.md`).
//!
//! Decoding is strict RFC 3986 percent-decoding: `%XX` with two hex digits
//! and nothing else. **`+` stays a literal plus**, it is not a space. The
//! `application/x-www-form-urlencoded` reading would turn `C++` into `C  `,
//! and an integrator that encodes with `encodeURIComponent` / `urlencode`
//! `quote` never emits `+` for a space anyway.

use chrono::{Datelike, NaiveDate};

use super::{DailyAppend, DeepLinkError, DeepLinkTarget};

/// The whole raw URL, before any decoding.
pub(super) const MAX_URL_BYTES: usize = 16 * 1024;
/// The decoded `append` value.
pub(super) const MAX_APPEND_BYTES: usize = 8 * 1024;
/// Longest accepted `key`, in characters.
pub(super) const MAX_KEY_CHARS: usize = 128;
/// Longest accepted `source`, in characters.
pub(super) const MAX_SOURCE_CHARS: usize = 32;
/// Earliest and latest year a dated append may name.
const YEARS: std::ops::RangeInclusive<i32> = 1900..=2999;

/// Parse the payload of `outl://daily/<payload>` when it holds a `?`.
///
/// `payload` is everything after `daily/`. A query without `append` is
/// rejected with the same [`DeepLinkError::InvalidDate`] a `?` has always
/// produced, so a link that never asked to write behaves as before.
pub(super) fn parse_daily_query(
    payload: &str,
    raw_len: usize,
) -> Result<DeepLinkTarget, DeepLinkError> {
    if raw_len > MAX_URL_BYTES {
        return Err(DeepLinkError::TooLong);
    }
    let (date_part, query) = payload.split_once('?').unwrap_or((payload, ""));
    // `#` would start a fragment and cut the query in any URL library,
    // silently dropping the rest of the markdown. Refuse it so the
    // integrator learns to send `%23`.
    if query.contains('#') {
        return Err(DeepLinkError::Malformed);
    }
    let params = collect_params(query)?;
    let Some(append) = params.append else {
        return Err(DeepLinkError::InvalidDate(payload.to_string()));
    };

    let date = parse_date(date_part)?;
    let markdown = decode_text(append)?;
    if markdown.len() > MAX_APPEND_BYTES {
        return Err(DeepLinkError::AppendTooLarge);
    }
    if markdown.trim().is_empty() {
        return Err(DeepLinkError::EmptyAppend);
    }
    let key = decode_text(params.key.ok_or(DeepLinkError::MissingKey)?)?;
    if !valid_key(&key) {
        return Err(DeepLinkError::InvalidKey);
    }
    let source = match params.source {
        Some(raw) => {
            let source = decode_text(raw)?;
            if !valid_source(&source) {
                return Err(DeepLinkError::InvalidSource);
            }
            Some(source)
        }
        None => None,
    };
    Ok(DeepLinkTarget::DailyAppend(DailyAppend {
        date,
        markdown,
        key,
        source,
    }))
}

/// `today` (→ `None`) or a canonical `YYYY-MM-DD` inside [`YEARS`].
fn parse_date(part: &str) -> Result<Option<NaiveDate>, DeepLinkError> {
    if part == "today" {
        return Ok(None);
    }
    let invalid = || DeepLinkError::InvalidDate(part.to_string());
    let date = NaiveDate::parse_from_str(part, "%Y-%m-%d").map_err(|_| invalid())?;
    // chrono takes `2026-1-5` and `+02026-01-05`; the slug and the dialog
    // both want exactly one spelling of a day.
    if date.format("%Y-%m-%d").to_string() != part {
        return Err(invalid());
    }
    if !YEARS.contains(&date.year()) {
        return Err(DeepLinkError::DateOutOfRange(part.to_string()));
    }
    Ok(Some(date))
}

/// The raw (still percent-encoded) values of the three params we read.
#[derive(Default)]
struct Params<'a> {
    append: Option<&'a str>,
    key: Option<&'a str>,
    source: Option<&'a str>,
}

/// Split on `&` and the first `=`; unknown names are ignored, a repeated
/// known name rejects the link.
fn collect_params(query: &str) -> Result<Params<'_>, DeepLinkError> {
    let mut params = Params::default();
    for pair in query.split('&').filter(|p| !p.is_empty()) {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        // A name that is not valid percent-encoding cannot be one of ours.
        let Ok(name) = decode_text(name) else {
            continue;
        };
        let slot = match name.as_str() {
            "append" => &mut params.append,
            "key" => &mut params.key,
            "source" => &mut params.source,
            _ => continue,
        };
        if slot.replace(value).is_some() {
            return Err(DeepLinkError::DuplicateParam(name));
        }
    }
    Ok(params)
}

/// Strict percent-decoding, then UTF-8.
pub(super) fn decode_text(raw: &str) -> Result<String, DeepLinkError> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = bytes
                .get(i + 1..i + 3)
                .ok_or(DeepLinkError::BadPercentEncoding)?;
            let hi = hex_digit(hex[0]).ok_or(DeepLinkError::BadPercentEncoding)?;
            let lo = hex_digit(hex[1]).ok_or(DeepLinkError::BadPercentEncoding)?;
            out.push(hi << 4 | lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).map_err(|_| DeepLinkError::InvalidUtf8)
}

fn hex_digit(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn valid_key(key: &str) -> bool {
    (1..=MAX_KEY_CHARS).contains(&key.chars().count())
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | ':' | '@' | '|' | '-'))
}

fn valid_source(source: &str) -> bool {
    (1..=MAX_SOURCE_CHARS).contains(&source.chars().count())
        && source
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

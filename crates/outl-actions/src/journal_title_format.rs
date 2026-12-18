//! How a journal's date is **shown**, from `[calendar] journal_title_format`.
//!
//! Display only. A journal is identified by its date, so its file is always
//! `journals/YYYY-MM-DD.md`, its slug is always `YYYY-MM-DD`, and a date ref
//! in text is always stored as `[[YYYY-MM-DD]]` ([`crate::journal_ref`]).
//! [`crate::journal_title`] therefore stays canonical too: `open_journal`
//! stores it as the page title, and baking a device's preference in there
//! would persist it. The format is applied only at render time, by the
//! functions below, so two devices with different formats never disagree about
//! anything that syncs.
//!
//! ## Syntax
//!
//! A subset of date-fns, which is what Logseq's `:journal/page-title-format`
//! speaks, so a Logseq user's pattern works unchanged.
//!
//! | Token | Meaning | Example |
//! |---|---|---|
//! | `yyyy` / `YYYY` | year | `2026` |
//! | `MMMM` | month, long name | `December` |
//! | `MMM` | month, short name | `Dec` |
//! | `MM` / `M` | month, padded / unpadded | `03` / `3` |
//! | `dd` / `DD` | day, padded | `04` |
//! | `d` / `D` | day, unpadded | `4` |
//! | `do` / `Do` | day, ordinal | `1st`, `22nd`, `11th` |
//! | `EEEE` | weekday, long name | `Monday` |
//! | `EEE` / `E` | weekday, short name | `Mon` |
//!
//! Any other non-letter character is a literal. `'quoted text'` is a literal
//! too (letters allowed), and `''` is one single quote. Names are English.
//!
//! A pattern is **invalid** when it is empty, holds a letter run that is not a
//! token (`yy`, `Q`, `ddd`), leaves a quote open, or lacks a year, a month or a
//! day. [`JournalTitleFormat::from_config`] logs a warning and treats an
//! invalid pattern as unset.
//!
//! `@outl/shared/journal/title-format` is a declared mirror of the formatter,
//! pinned by `tests/fixtures/journal_title_cases.json`.

use chrono::{Datelike, NaiveDate};

use crate::dates::{iso_date_from_slug, journal_title};

/// The patterns the settings screens offer as one-tap choices; `""` is
/// "unset" (the plain `YYYY-MM-DD`). Declared mirror:
/// `JOURNAL_TITLE_PRESETS` in `@outl/shared/journal`, both pinned by the
/// `presets` key of `tests/fixtures/journal_title_cases.json`.
pub const JOURNAL_TITLE_PRESETS: &[&str] = &[
    "",
    "MMM do, yyyy",
    "MMMM d, yyyy",
    "EEEE, MMM d, yyyy",
    "dd/MM/yyyy",
];

/// Why a pattern is not a usable `journal_title_format`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum JournalTitleFormatError {
    /// The pattern is empty.
    #[error("the format is empty")]
    Empty,
    /// A letter run that is not a token, e.g. `yy` or `Q`.
    #[error("unknown token `{0}`")]
    UnknownToken(String),
    /// A `'` that is never closed.
    #[error("a quote is not closed")]
    UnclosedQuote,
    /// No year, month or day token, so the title could not name one date.
    #[error("the format has no {0}")]
    Missing(&'static str),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    Year,
    MonthLong,
    MonthShort,
    MonthPadded,
    MonthPlain,
    DayPadded,
    DayPlain,
    DayOrdinal,
    WeekdayLong,
    WeekdayShort,
    Literal(String),
}

/// Longest first, so `MMMM` is never read as `MMM` + `M`.
const TOKENS: [(&str, Token); 15] = [
    ("yyyy", Token::Year),
    ("YYYY", Token::Year),
    ("MMMM", Token::MonthLong),
    ("EEEE", Token::WeekdayLong),
    ("MMM", Token::MonthShort),
    ("EEE", Token::WeekdayShort),
    ("MM", Token::MonthPadded),
    ("dd", Token::DayPadded),
    ("DD", Token::DayPadded),
    ("do", Token::DayOrdinal),
    ("Do", Token::DayOrdinal),
    ("M", Token::MonthPlain),
    ("d", Token::DayPlain),
    ("D", Token::DayPlain),
    ("E", Token::WeekdayShort),
];

/// A validated `journal_title_format` pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JournalTitleFormat {
    pattern: String,
    tokens: Vec<Token>,
}

impl JournalTitleFormat {
    /// Validate `pattern` and keep its tokens.
    pub fn parse(pattern: &str) -> Result<Self, JournalTitleFormatError> {
        if pattern.is_empty() {
            return Err(JournalTitleFormatError::Empty);
        }
        let tokens = tokenize(pattern)?;
        let has = |f: fn(&Token) -> bool| tokens.iter().any(f);
        if !has(|t| matches!(t, Token::Year)) {
            return Err(JournalTitleFormatError::Missing("year"));
        }
        if !has(|t| {
            matches!(
                t,
                Token::MonthLong | Token::MonthShort | Token::MonthPadded | Token::MonthPlain
            )
        }) {
            return Err(JournalTitleFormatError::Missing("month"));
        }
        if !has(|t| matches!(t, Token::DayPadded | Token::DayPlain | Token::DayOrdinal)) {
            return Err(JournalTitleFormatError::Missing("day"));
        }
        Ok(Self {
            pattern: pattern.to_string(),
            tokens,
        })
    }

    /// The config value as a client should treat it: `None` when unset, and
    /// `None` with a warning when the pattern is invalid, so a typo degrades to
    /// the default display instead of failing the load.
    pub fn from_config(raw: Option<&str>) -> Option<Self> {
        let raw = raw?;
        match Self::parse(raw) {
            Ok(f) => Some(f),
            Err(e) => {
                tracing::warn!(
                    "[calendar] journal_title_format {raw:?} is ignored: {e}; showing YYYY-MM-DD"
                );
                None
            }
        }
    }

    /// A value typed into a settings screen, checked before it may be saved.
    ///
    /// Blank (empty or whitespace) is `Ok(None)`: unset, so the default
    /// `YYYY-MM-DD`. Anything else must [`Self::parse`], and a pattern that
    /// does not comes back as the error instead of being saved.
    pub fn from_setting(raw: &str) -> Result<Option<Self>, JournalTitleFormatError> {
        let raw = raw.trim();
        if raw.is_empty() {
            return Ok(None);
        }
        Self::parse(raw).map(Some)
    }

    /// The pattern as written.
    pub fn pattern(&self) -> &str {
        &self.pattern
    }

    /// `date` rendered with this pattern.
    pub fn format(&self, date: NaiveDate) -> String {
        let mut out = String::new();
        for t in &self.tokens {
            match t {
                Token::Year => out.push_str(&format!("{:04}", date.year())),
                Token::MonthLong => out.push_str(&date.format("%B").to_string()),
                Token::MonthShort => out.push_str(&date.format("%b").to_string()),
                Token::MonthPadded => out.push_str(&format!("{:02}", date.month())),
                Token::MonthPlain => out.push_str(&date.month().to_string()),
                Token::DayPadded => out.push_str(&format!("{:02}", date.day())),
                Token::DayPlain => out.push_str(&date.day().to_string()),
                Token::DayOrdinal => {
                    out.push_str(&format!("{}{}", date.day(), ordinal_suffix(date.day())))
                }
                Token::WeekdayLong => out.push_str(&date.format("%A").to_string()),
                Token::WeekdayShort => out.push_str(&date.format("%a").to_string()),
                Token::Literal(s) => out.push_str(s),
            }
        }
        out
    }

    /// The inverse of [`Self::format`]: the date `text` names, or `None`.
    ///
    /// Strict: the whole string must match, so `Dec 14th, 2026 notes` is not a
    /// date. Names are case-insensitive. A weekday is consumed and ignored.
    pub fn parse_date(&self, text: &str) -> Option<NaiveDate> {
        match_tokens(&self.tokens, text, Fields::default())
    }
}

/// `1st`, `2nd`, `3rd`, `4th`, `11th`, `12th`, `13th`, `21st`, ...
fn ordinal_suffix(day: u32) -> &'static str {
    match (day % 10, day % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    }
}

fn tokenize(pattern: &str) -> Result<Vec<Token>, JournalTitleFormatError> {
    let mut tokens = Vec::new();
    let mut lit = String::new();
    let flush = |lit: &mut String, tokens: &mut Vec<Token>| {
        if !lit.is_empty() {
            tokens.push(Token::Literal(std::mem::take(lit)));
        }
    };
    let mut rest = pattern;
    while let Some(c) = rest.chars().next() {
        if c == '\'' {
            let after = &rest[1..];
            if let Some(tail) = after.strip_prefix('\'') {
                lit.push('\'');
                rest = tail;
                continue;
            }
            rest = quoted(after, &mut lit)?;
        } else if c.is_ascii_alphabetic() {
            let Some((name, token)) = TOKENS.iter().find(|(n, _)| rest.starts_with(n)) else {
                return Err(JournalTitleFormatError::UnknownToken(c.to_string()));
            };
            let tail = &rest[name.len()..];
            // `ddd`, `MMMMM`, `yyyyy`: a token followed by more of its own
            // letter is a run date-fns rejects, and reading it as two tokens
            // would hide the typo.
            if tail.starts_with(c) {
                let run: String = rest.chars().take_while(|x| *x == c).collect();
                return Err(JournalTitleFormatError::UnknownToken(run));
            }
            flush(&mut lit, &mut tokens);
            tokens.push(token.clone());
            rest = tail;
        } else {
            lit.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    flush(&mut lit, &mut tokens);
    Ok(tokens)
}

/// Read a quoted literal whose opening `'` is already consumed. Returns what
/// follows the closing quote.
fn quoted<'a>(mut s: &'a str, lit: &mut String) -> Result<&'a str, JournalTitleFormatError> {
    loop {
        let Some(c) = s.chars().next() else {
            return Err(JournalTitleFormatError::UnclosedQuote);
        };
        s = &s[c.len_utf8()..];
        if c != '\'' {
            lit.push(c);
        } else if let Some(tail) = s.strip_prefix('\'') {
            lit.push('\'');
            s = tail;
        } else {
            return Ok(s);
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct Fields {
    year: Option<i32>,
    month: Option<u32>,
    day: Option<u32>,
}

fn set<T: PartialEq>(slot: &mut Option<T>, v: T) -> bool {
    match slot {
        Some(old) => *old == v,
        None => {
            *slot = Some(v);
            true
        }
    }
}

/// `rest` split after `n` bytes when they are all ASCII digits.
fn digits(rest: &str, n: usize) -> Option<(u32, &str)> {
    let head = rest.get(..n)?;
    if !head.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((head.parse().ok()?, &rest[n..]))
}

fn strip_name<'a>(rest: &'a str, name: &str) -> Option<&'a str> {
    let head = rest.get(..name.len())?;
    head.eq_ignore_ascii_case(name).then(|| &rest[name.len()..])
}

fn month_name(m: u32, long: bool) -> String {
    let d = NaiveDate::from_ymd_opt(2000, m, 1).expect("months 1..=12 exist");
    d.format(if long { "%B" } else { "%b" }).to_string()
}

fn match_tokens(tokens: &[Token], rest: &str, f: Fields) -> Option<NaiveDate> {
    let Some((tok, tail)) = tokens.split_first() else {
        let (y, m, d) = (f.year?, f.month?, f.day?);
        return if rest.is_empty() {
            NaiveDate::from_ymd_opt(y, m, d)
        } else {
            None
        };
    };
    // One try per way the token can consume text; the first that lets the rest
    // of the pattern match wins (`d` before `M` may take one digit or two).
    let attempts: Vec<(Fields, &str)> = match tok {
        Token::Literal(s) => rest
            .strip_prefix(s.as_str())
            .map(|r| (f, r))
            .into_iter()
            .collect(),
        Token::Year => digits(rest, 4)
            .and_then(|(v, r)| {
                let mut g = f;
                set(&mut g.year, v as i32).then_some((g, r))
            })
            .into_iter()
            .collect(),
        Token::MonthPadded => numeric(rest, f, 2, 2, |g, v| set(&mut g.month, v)),
        Token::MonthPlain => numeric(rest, f, 1, 2, |g, v| set(&mut g.month, v)),
        Token::DayPadded => numeric(rest, f, 2, 2, |g, v| set(&mut g.day, v)),
        Token::DayPlain => numeric(rest, f, 1, 2, |g, v| set(&mut g.day, v)),
        Token::DayOrdinal => (1..=2)
            .rev()
            .filter_map(|n| {
                let (v, r) = digits(rest, n)?;
                let r = strip_name(r, ordinal_suffix(v))?;
                let mut g = f;
                set(&mut g.day, v).then_some((g, r))
            })
            .collect(),
        Token::MonthLong | Token::MonthShort => (1..=12)
            .filter_map(|m| {
                let r = strip_name(rest, &month_name(m, matches!(tok, Token::MonthLong)))?;
                let mut g = f;
                set(&mut g.month, m).then_some((g, r))
            })
            .collect(),
        Token::WeekdayLong | Token::WeekdayShort => {
            let long = matches!(tok, Token::WeekdayLong);
            (0..7)
                .filter_map(|i| {
                    let d = NaiveDate::from_ymd_opt(2000, 1, 2 + i).expect("a week in Jan 2000");
                    let name = d.format(if long { "%A" } else { "%a" }).to_string();
                    strip_name(rest, &name).map(|r| (f, r))
                })
                .collect()
        }
    };
    attempts
        .into_iter()
        .find_map(|(g, r)| match_tokens(tail, r, g))
}

fn numeric(
    rest: &str,
    f: Fields,
    min: usize,
    max: usize,
    apply: impl Fn(&mut Fields, u32) -> bool,
) -> Vec<(Fields, &str)> {
    (min..=max)
        .rev()
        .filter_map(|n| {
            let (v, r) = digits(rest, n)?;
            let mut g = f;
            apply(&mut g, v).then_some((g, r))
        })
        .collect()
}

/// `date` for display: the configured pattern, else the canonical
/// [`journal_title`] (`YYYY-MM-DD`).
pub fn journal_title_display(date: NaiveDate, format: Option<&JournalTitleFormat>) -> String {
    match format {
        Some(f) => f.format(date),
        None => journal_title(date),
    }
}

/// The label for a `[[target]]` ref, or `None` to show `target` as written.
///
/// `Some` only when a format is set **and** `target` is a canonical journal
/// slug, so a page named `2026-1-5` or `Project` is never touched. The ref
/// itself stays `[[YYYY-MM-DD]]`; only what is drawn changes.
pub fn journal_ref_label(target: &str, format: Option<&JournalTitleFormat>) -> Option<String> {
    let date = iso_date_from_slug(target)?;
    format.map(|f| f.format(date))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fmt(p: &str) -> JournalTitleFormat {
        JournalTitleFormat::parse(p).unwrap_or_else(|e| panic!("{p}: {e}"))
    }

    #[test]
    fn from_setting_blank_is_unset_valid_is_kept_invalid_is_refused() {
        assert_eq!(JournalTitleFormat::from_setting(""), Ok(None));
        assert_eq!(JournalTitleFormat::from_setting("   "), Ok(None));
        let f = JournalTitleFormat::from_setting("  MMM do, yyyy ")
            .unwrap()
            .expect("a valid pattern");
        assert_eq!(f.pattern(), "MMM do, yyyy");
        assert!(matches!(
            JournalTitleFormat::from_setting("Q-MM-dd"),
            Err(JournalTitleFormatError::UnknownToken(_))
        ));
    }

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn default_shape_is_the_canonical_title() {
        assert_eq!(fmt("YYYY-MM-DD").format(d(2026, 3, 4)), "2026-03-04");
        assert_eq!(
            journal_title_display(d(2026, 3, 4), None),
            journal_title(d(2026, 3, 4))
        );
    }

    #[test]
    fn logseq_style_pattern_formats() {
        let f = fmt("MMM do, yyyy");
        assert_eq!(f.format(d(2026, 12, 14)), "Dec 14th, 2026");
        assert_eq!(f.format(d(2026, 12, 1)), "Dec 1st, 2026");
        assert_eq!(
            fmt("EEEE, MMMM d, yyyy").format(d(2026, 12, 14)),
            "Monday, December 14, 2026"
        );
    }

    #[test]
    fn ordinals_handle_the_teens() {
        let f = fmt("yyyy MMM do");
        let got: Vec<_> = [1, 2, 3, 4, 11, 12, 13, 21, 22, 23, 31]
            .iter()
            .map(|n| f.format(d(2026, 1, *n)).replace("2026 Jan ", ""))
            .collect();
        assert_eq!(
            got,
            ["1st", "2nd", "3rd", "4th", "11th", "12th", "13th", "21st", "22nd", "23rd", "31st"]
        );
    }

    #[test]
    fn quotes_make_literals() {
        let f = fmt("'Week of' d MMM yyyy");
        assert_eq!(f.format(d(2026, 12, 14)), "Week of 14 Dec 2026");
        assert_eq!(fmt("d MMM yyyy ''").format(d(2026, 1, 5)), "5 Jan 2026 '");
    }

    #[test]
    fn invalid_patterns_are_refused() {
        for bad in [
            "",
            "yy-MM-dd",
            "yyyy-MM-ddd",
            "Q yyyy MM dd",
            "yyyy-MM",
            "MM-dd",
            "yyyy-dd",
            "yyyy-MM-dd 'open",
        ] {
            assert!(JournalTitleFormat::parse(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn from_config_falls_back_on_invalid() {
        assert!(JournalTitleFormat::from_config(None).is_none());
        assert!(JournalTitleFormat::from_config(Some("nope")).is_none());
        assert!(JournalTitleFormat::from_config(Some("d/M/yyyy")).is_some());
    }

    #[test]
    fn parse_date_inverts_format() {
        let f = fmt("EEE, MMMM do, yyyy");
        let day = d(2026, 12, 14);
        assert_eq!(f.parse_date(&f.format(day)), Some(day));
        assert_eq!(f.parse_date("mon, december 14TH, 2026"), Some(day));
        assert_eq!(fmt("d/M/yyyy").parse_date("4/3/2026"), Some(d(2026, 3, 4)));
        assert_eq!(fmt("dMyyyy").parse_date("1122026"), Some(d(2026, 2, 11)));
    }

    #[test]
    fn parse_date_is_strict() {
        let f = fmt("MMM do, yyyy");
        assert_eq!(f.parse_date("Dec 14th, 2026 notes"), None);
        assert_eq!(f.parse_date("Dec 14nd, 2026"), None);
        assert_eq!(f.parse_date("Feb 30th, 2026"), None);
        assert_eq!(f.parse_date("Dec 14th, 26"), None);
        assert_eq!(fmt("yyyy-MM-dd").parse_date("2026-1-5"), None);
    }

    #[test]
    fn ref_label_only_for_canonical_slugs_with_a_format() {
        let f = fmt("MMM do, yyyy");
        assert_eq!(
            journal_ref_label("2026-12-14", Some(&f)).as_deref(),
            Some("Dec 14th, 2026")
        );
        assert_eq!(journal_ref_label("2026-12-14", None), None);
        assert_eq!(journal_ref_label("2026-1-5", Some(&f)), None);
        assert_eq!(journal_ref_label("Project", Some(&f)), None);
    }
}

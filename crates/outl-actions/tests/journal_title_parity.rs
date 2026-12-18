//! `JournalTitleFormat` answers every case in
//! `fixtures/journal_title_cases.json`.
//!
//! The file is the contract: `@outl/shared/journal/title-format` reads the
//! same cases, because the GUI clients draw a journal's date in TypeScript and
//! two formatters for one pattern drift. Every format case also round-trips
//! through `parse_date`, the importer's inverse.

use std::path::PathBuf;

use chrono::NaiveDate;
use outl_actions::JournalTitleFormat;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct Fixture {
    format: Vec<FormatCase>,
    invalid: Vec<InvalidCase>,
    presets: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct FormatCase {
    why: String,
    pattern: String,
    date: String,
    want: String,
}

#[derive(Debug, Deserialize)]
struct InvalidCase {
    why: String,
    pattern: String,
}

fn fixture() -> Fixture {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/journal_title_cases.json");
    let raw = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    serde_json::from_str(&raw).expect("the fixture is valid JSON")
}

#[test]
fn format_cases_match() {
    for c in fixture().format {
        let f = JournalTitleFormat::parse(&c.pattern)
            .unwrap_or_else(|e| panic!("{}: {:?} is invalid: {e}", c.why, c.pattern));
        let date = NaiveDate::parse_from_str(&c.date, "%Y-%m-%d").expect("fixture date");
        assert_eq!(f.format(date), c.want, "{}", c.why);
    }
}

#[test]
fn format_cases_round_trip_through_parse_date() {
    for c in fixture().format {
        let f = JournalTitleFormat::parse(&c.pattern).expect("valid");
        let date = NaiveDate::parse_from_str(&c.date, "%Y-%m-%d").expect("fixture date");
        assert_eq!(f.parse_date(&c.want), Some(date), "{}", c.why);
    }
}

#[test]
fn invalid_cases_are_refused() {
    for c in fixture().invalid {
        assert!(
            JournalTitleFormat::parse(&c.pattern).is_err(),
            "{}: {:?} should be refused",
            c.why,
            c.pattern
        );
    }
}

#[test]
fn presets_match_the_fixture_and_every_one_is_valid() {
    let presets = fixture().presets;
    assert_eq!(presets, outl_actions::JOURNAL_TITLE_PRESETS);
    for p in &presets {
        let parsed = JournalTitleFormat::from_setting(p)
            .unwrap_or_else(|e| panic!("preset {p:?} is invalid: {e}"));
        assert_eq!(
            parsed.is_none(),
            p.is_empty(),
            "only the blank preset is unset"
        );
    }
}

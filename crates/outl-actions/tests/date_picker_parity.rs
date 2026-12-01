//! `date_picker::step` and `date_picker::month_grid` answer every case in
//! `fixtures/date_picker_cases.json`.
//!
//! That file is the contract, not this test: `@outl/shared/date-picker`
//! reads the same cases, because the GUI pickers move their cursor in
//! TypeScript and two implementations of "a month after January 31st"
//! drift. chrono clamps to the month's last day; JavaScript's `Date`
//! rolls over into March. The grid has its own history of being wrong
//! (#94, the week that started on the wrong day), so it is pinned the
//! same way. The cases were computed with Python's `calendar`, an
//! oracle that is neither chrono nor `Date`.

use std::path::PathBuf;

use chrono::{NaiveDate, Weekday};
use outl_actions::date_picker::{month_grid, step, PickMove};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct Fixture {
    steps: Vec<StepCase>,
    grids: Vec<GridCase>,
}

#[derive(Debug, Deserialize)]
struct StepCase {
    why: String,
    cursor: String,
    today: String,
    #[serde(rename = "move")]
    kind: String,
    by: i64,
    want: String,
}

#[derive(Debug, Deserialize)]
struct GridCase {
    why: String,
    year: i32,
    month: u32,
    week_start: String,
    rows: Vec<[Option<String>; 7]>,
}

fn fixture() -> Fixture {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/date_picker_cases.json");
    let raw = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    serde_json::from_str(&raw).expect("the fixture is valid JSON")
}

fn day(slug: &str) -> NaiveDate {
    NaiveDate::parse_from_str(slug, "%Y-%m-%d")
        .unwrap_or_else(|e| panic!("fixture slug {slug:?} is not a day: {e}"))
}

fn pick_move(case: &StepCase) -> PickMove {
    match case.kind.as_str() {
        "days" => PickMove::Days(case.by),
        "months" => PickMove::Months(
            i32::try_from(case.by).unwrap_or_else(|_| panic!("{}: month step too big", case.why)),
        ),
        "today" => PickMove::Today,
        other => panic!("{}: unknown move {other:?}", case.why),
    }
}

fn week_start(name: &str) -> Weekday {
    match name {
        "monday" => Weekday::Mon,
        "sunday" => Weekday::Sun,
        other => panic!("unknown week start {other:?}"),
    }
}

#[test]
fn step_answers_every_shared_case() {
    let cases = fixture().steps;
    assert!(
        cases.len() >= 10,
        "only {} step cases — a shrunken fixture is a pin that stopped pinning",
        cases.len()
    );
    for case in &cases {
        let got = step(day(&case.cursor), pick_move(case), day(&case.today));
        assert_eq!(got, day(&case.want), "{}", case.why);
    }
}

#[test]
fn month_grid_answers_every_shared_case() {
    let cases = fixture().grids;
    assert!(
        cases.len() >= 4,
        "only {} grid cases — a shrunken fixture is a pin that stopped pinning",
        cases.len()
    );
    for case in &cases {
        let got = month_grid(case.year, case.month, week_start(&case.week_start));
        let want: Vec<[Option<NaiveDate>; 7]> = case
            .rows
            .iter()
            .map(|row| row.clone().map(|cell| cell.as_deref().map(day)))
            .collect();
        assert_eq!(got, want, "{}", case.why);
    }
}

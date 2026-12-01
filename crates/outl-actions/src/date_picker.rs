//! The arithmetic behind the `/date` picker: where the cursor goes on a
//! key, and which days a month's grid shows.
//!
//! What a picked day *inserts* is not here: the picker hands its slug to
//! [`crate::insert::resolve`], which owns the `[[YYYY-MM-DD]]` text. This
//! module only moves a cursor and lays out a month, so every client's
//! picker steps and draws the same days.
//!
//! The TypeScript mirror is `@outl/shared/date-picker`. Both run
//! `tests/fixtures/date_picker_cases.json`, because the month step is
//! exactly where the two languages disagree by default: chrono clamps
//! January 31st plus a month to February's last day, while JavaScript's
//! `Date` rolls over into March.
//!
//! "Today" is a parameter, never read here: a client passes the backend's
//! day (`clock::today()`), so the picker opens on the user's journal day
//! rather than the machine's.

use chrono::{Datelike, Duration, Months, NaiveDate, Weekday};

/// One move of the picker's cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickMove {
    /// This many days, either way: ±1 for a day, ±7 for a week.
    Days(i64),
    /// This many calendar months, the day clamped to the target month's
    /// last day (January 31st + 1 → February 28th or 29th).
    Months(i32),
    /// Jump to the day the caller says is today.
    Today,
}

/// The cursor after `mv`.
///
/// A move that would leave chrono's range answers `cursor` unchanged:
/// a picker that stops at the edge is better than one that panics.
pub fn step(cursor: NaiveDate, mv: PickMove, today: NaiveDate) -> NaiveDate {
    let moved = match mv {
        PickMove::Today => Some(today),
        PickMove::Days(n) => Duration::try_days(n).and_then(|d| cursor.checked_add_signed(d)),
        PickMove::Months(n) => {
            let months = Months::new(n.unsigned_abs());
            if n >= 0 {
                cursor.checked_add_months(months)
            } else {
                cursor.checked_sub_months(months)
            }
        }
    };
    moved.unwrap_or(cursor)
}

/// The weeks of `month` (1-12) in `year`, each row starting on `first`.
///
/// Days outside the month are `None`, and the grid is whole weeks: as
/// many rows as the month needs (four to six), never padded to a fixed
/// six. An invalid `month` is an empty grid.
pub fn month_grid(year: i32, month: u32, first: Weekday) -> Vec<[Option<NaiveDate>; 7]> {
    let Some(first_day) = NaiveDate::from_ymd_opt(year, month, 1) else {
        return Vec::new();
    };
    let lead = first_day.weekday().days_since(first) as usize;
    let mut cells: Vec<Option<NaiveDate>> = vec![None; lead];
    cells.extend(
        first_day
            .iter_days()
            .take_while(|d| d.month() == month)
            .map(Some),
    );
    cells.resize(cells.len().div_ceil(7) * 7, None);
    cells.as_chunks::<7>().0.to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).expect("a real day")
    }

    #[test]
    fn a_move_past_the_calendar_edge_stays_put() {
        let edge = NaiveDate::MAX;
        assert_eq!(step(edge, PickMove::Days(1), edge), edge);
        assert_eq!(step(edge, PickMove::Months(1), edge), edge);
        assert_eq!(
            step(NaiveDate::MIN, PickMove::Months(-1), edge),
            NaiveDate::MIN
        );
        assert_eq!(step(edge, PickMove::Days(i64::MAX), edge), edge);
    }

    #[test]
    fn an_invalid_month_is_an_empty_grid() {
        assert!(month_grid(2026, 0, Weekday::Mon).is_empty());
        assert!(month_grid(2026, 13, Weekday::Mon).is_empty());
    }

    /// Every day of the month appears exactly once, in order, for every
    /// week start: the property a grid bug (#94) breaks first.
    #[test]
    fn every_day_appears_once_whatever_the_week_start() {
        for first in [Weekday::Mon, Weekday::Sun, Weekday::Sat] {
            let days: Vec<NaiveDate> = month_grid(2026, 3, first)
                .into_iter()
                .flatten()
                .flatten()
                .collect();
            let want: Vec<NaiveDate> = (1..=31).map(|d| day(2026, 3, d)).collect();
            assert_eq!(days, want, "week starting {first:?}");
            let grid = month_grid(2026, 3, first);
            let first_cell = grid[0].iter().position(Option::is_some);
            assert_eq!(
                grid[0][first_cell.expect("a first day")].map(|d| d.weekday()),
                Some(Weekday::Sun),
                "March 1st 2026 is a Sunday"
            );
        }
    }
}

//! The `/date` picker: a month grid over the Insert buffer that inserts
//! the picked day's `[[YYYY-MM-DD]]` at the caret.
//!
//! Opened by `commands::builtins::dates` when a command that
//! `picks_date()` runs with no argument in Insert mode. The `/date`
//! token is already gone by then (the slash accept erased it), and the
//! Insert buffer stays alive underneath: the picker owns the keyboard,
//! never the text.
//!
//! **Nothing here owns a date or a string.** Where the cursor goes on a
//! key is `outl_actions::date_picker::step`, the grid is
//! `outl_actions::date_picker::month_grid` (drawn by
//! `view/date_picker.rs`), and the inserted text is
//! `outl_actions::insert::resolve_named` fed the picked slug, so the
//! terminal and the GUI clients insert the same bytes for the same day.
//!
//! **An accept that finds no Insert buffer inserts nothing.** `Ctrl+S`
//! runs before the overlay router and commits Insert underneath an open
//! overlay, so by the time `Enter` lands there may be no caret to write
//! into. Re-entering the block would edit text the user did not aim at;
//! the picker says so and closes instead.

use chrono::{NaiveDate, Weekday};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use outl_actions::date_picker::{step, PickMove};
use outl_actions::{clock, dates, insert};

use crate::state::{App, CommandState, Mode, Overlay};

/// What the picker shows and where its cursor sits.
#[derive(Debug)]
pub(crate) struct DatePickerState {
    /// The highlighted day; `Enter` inserts it.
    pub(crate) cursor: NaiveDate,
    /// The journal's today (`clock::today()`), read once on open: the
    /// grid rings it and `t` jumps back to it.
    pub(crate) today: NaiveDate,
    /// First column of the grid, from `[calendar] week_start`.
    pub(crate) week_start: Weekday,
    /// The catalog command being answered (`date`), resolved by name on
    /// accept and pre-filled on the `:` fallback.
    pub(crate) command: &'static str,
}

impl App {
    /// Open the picker on today for `command`. The caller has checked
    /// that this is Insert mode.
    pub(crate) fn open_date_picker(&mut self, command: &'static str) {
        let today = clock::today();
        let week_start = match self.calendar_week_start {
            outl_config::WeekStart::Monday => Weekday::Mon,
            outl_config::WeekStart::Sunday => Weekday::Sun,
        };
        self.overlay = Some(Overlay::DatePicker(DatePickerState {
            cursor: today,
            today,
            week_start,
            command,
        }));
    }

    fn step_date_picker(&mut self, mv: PickMove) {
        if let Some(Overlay::DatePicker(p)) = self.overlay.as_mut() {
            p.cursor = step(p.cursor, mv, p.today);
        }
    }

    /// `Enter`: insert the highlighted day at the caret and close.
    pub(crate) fn accept_date_picker(&mut self) {
        let Some(Overlay::DatePicker(state)) = self.overlay.take() else {
            return;
        };
        let name = state.command;
        let Mode::Insert { buffer, .. } = &mut self.mode else {
            self.status =
                format!("/{name} closed: the block is no longer being edited, nothing inserted");
            return;
        };
        let slug = dates::journal_slug(state.cursor);
        match insert::resolve_named(name, &slug, clock::now_local()) {
            Ok(text) => buffer.insert_str(&text),
            Err(e) => self.status = e.to_string(),
        }
    }

    /// `:`: swap to the command line with `date ` typed, so an offset
    /// (`+3d`, `-1w`) or an absolute day is one keystroke away.
    fn date_picker_to_command_line(&mut self) {
        let Some(Overlay::DatePicker(state)) = self.overlay.take() else {
            return;
        };
        self.overlay = Some(Overlay::Command(CommandState {
            buffer: format!("{} ", state.command),
        }));
    }
}

/// Key router for `Overlay::DatePicker`. The table is the one the plan
/// and `docs/tui-overlays.md` publish: vim letters and arrows both.
pub(crate) fn handle_key(app: &mut App, key: KeyEvent) -> anyhow::Result<bool> {
    // The same allowlist `input::is_typed_text` applies: a Ctrl / Alt
    // chord is never a letter key here.
    if let KeyCode::Char(_) = key.code {
        if !key.modifiers.difference(KeyModifiers::SHIFT).is_empty() {
            return Ok(false);
        }
    }
    let mv = match key.code {
        KeyCode::Esc | KeyCode::Char('q') => {
            app.overlay = None;
            return Ok(false);
        }
        KeyCode::Enter => {
            app.accept_date_picker();
            return Ok(false);
        }
        KeyCode::Char(':') => {
            app.date_picker_to_command_line();
            return Ok(false);
        }
        KeyCode::Left | KeyCode::Char('h') => PickMove::Days(-1),
        KeyCode::Right | KeyCode::Char('l') => PickMove::Days(1),
        KeyCode::Up | KeyCode::Char('k') => PickMove::Days(-7),
        KeyCode::Down | KeyCode::Char('j') => PickMove::Days(7),
        KeyCode::PageUp | KeyCode::Char('H') => PickMove::Months(-1),
        KeyCode::PageDown | KeyCode::Char('L') => PickMove::Months(1),
        KeyCode::Char('t') => PickMove::Today,
        _ => return Ok(false),
    };
    app.step_date_picker(mv);
    Ok(false)
}

#[cfg(test)]
mod tests;

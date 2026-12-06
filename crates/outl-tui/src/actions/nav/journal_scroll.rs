//! Continuing a journal into its neighbouring day when the cursor runs
//! off the end of the page.
//!
//! The TUI draws one day at a time, so the honest version of the
//! desktop's journal stream is cursor-driven: `j` past the last block
//! opens the previous day that has something written, `k` past the first
//! block walks back toward today. Which day comes next is
//! `outl_actions::journal_neighbour`, the same answer the other clients
//! ask, so empty and never-written days are skipped.
//!
//! Crossing is a **read**: it opens the day without `ensure_view_file_exists`
//! (nothing is created) and through `load_current_no_autorun` (a day you
//! only passed through does not run its `auto-run` blocks).

use crate::state::{App, Mode, View};
use outl_actions::{clock, journal_neighbour, Dir};

#[cfg(not(test))]
thread_local! {
    /// `[tui] journal_stream`, read from the config once. It lives here
    /// and not on `App` because it is a boot-time preference no render
    /// path asks.
    static ENABLED: std::cell::OnceCell<bool> = const { std::cell::OnceCell::new() };
}

#[cfg(not(test))]
fn stream_enabled() -> bool {
    ENABLED.with(|e| *e.get_or_init(|| outl_config::load().tui.journal_stream))
}

// Tests never read the user's `config.toml`: each test thread owns this
// switch and starts with the shipped default.
#[cfg(test)]
thread_local! {
    pub(super) static TEST_ENABLED: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

#[cfg(test)]
fn stream_enabled() -> bool {
    TEST_ENABLED.with(std::cell::Cell::get)
}

impl App {
    /// Called when a one-step `j` / `k` found no block to move to.
    /// Returns `true` when the view changed to the neighbouring day.
    pub(super) fn cross_journal_edge(&mut self, dir: Dir) -> bool {
        let View::Journal(date) = self.view else {
            return false;
        };
        if !matches!(self.mode, Mode::Normal) || !self.zoom_stack.is_empty() || !stream_enabled() {
            return false;
        }
        let Some(next) = journal_neighbour(&self.workspace, date, dir, clock::today()) else {
            return false;
        };
        self.view = View::Journal(next);
        self.selected = 0;
        self.cursor_col = 0;
        self.load_current_no_autorun();
        if dir == Dir::Newer {
            self.select_last_visible_block();
        }
        self.status = next.format("%a %-d %b").to_string();
        true
    }

    /// Walking back up into a newer day lands on its bottom, the way
    /// scrolling up lands on the end of the day above. The bottom is the
    /// last row `j` can reach (outline, then the day's linked
    /// references), so `k` then `j` is a round trip.
    fn select_last_visible_block(&mut self) {
        let last = (0..self.flat_len)
            .rev()
            .find(|i| !self.hidden_by_collapse.get(*i).copied().unwrap_or(false));
        self.selected = last.unwrap_or(0);
        while self.step_forward() {}
    }
}

#[cfg(test)]
mod tests;

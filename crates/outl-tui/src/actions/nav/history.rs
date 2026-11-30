//! Browser-style back / forward over the places the user has been.
//!
//! `[` / `]` walk it everywhere except a journal with no zoom, where they
//! step days instead (`outl_actions::BracketWalk`).
//!
//! The location is `(view, zoom_stack)`, and it is recorded by
//! **observation**, not at the ~15 sites that assign `self.view`: the
//! event loop calls [`App::observe_navigation`] once per iteration and a
//! change since the last look becomes one history entry. Intermediate
//! states inside a single event (a view switch that clears the zoom,
//! then a restore) collapse for free, and a reload of the same location
//! changes nothing, so it records nothing.
//!
//! Never record from `load_current`: it also runs on peer, external and
//! auto-run reloads. A reload while zoomed does record one entry,
//! because `load_current` clears `zoom_stack` and the zoom really is
//! gone; `[` brings it back.
//!
//! The stacks are `outl_actions::NavHistory`, the same type the GUIs
//! mirror in TypeScript; this module only supplies the TUI's location
//! type and the "does this entry still open" rule.

use crate::state::{App, View};
use outl_actions::{BracketWalk, NavHistory};

/// One place the user was: the open view and the zoom inside it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct NavEntry {
    pub(crate) view: View,
    pub(crate) zoom: Vec<Vec<usize>>,
}

/// Back / forward stacks plus the last location the observer saw.
#[derive(Debug, Default)]
pub(crate) struct NavState {
    history: NavHistory<NavEntry>,
    /// What the history already accounts for. `None` until the first
    /// observation, which only takes the baseline.
    committed: Option<NavEntry>,
}

impl NavEntry {
    /// Back must never create a page: a journal day is seeded like any
    /// other journal open, but a page whose file is gone is skipped.
    fn still_opens(&self) -> bool {
        match &self.view {
            View::Journal(_) => true,
            View::Page(path) => path.exists(),
        }
    }
}

impl App {
    fn nav_current(&self) -> NavEntry {
        NavEntry {
            view: self.view.clone(),
            zoom: self.zoom_stack.clone(),
        }
    }

    /// Record the move since the last call, if there was one.
    ///
    /// Compares in place first: this runs every loop iteration, and
    /// almost every one of them changes nothing.
    pub(crate) fn observe_navigation(&mut self) {
        let unchanged = self
            .nav
            .committed
            .as_ref()
            .is_some_and(|c| c.view == self.view && c.zoom == self.zoom_stack);
        if unchanged {
            return;
        }
        let now = self.nav_current();
        if let Some(from) = self.nav.committed.take() {
            self.nav.history.visit(from, &now);
        }
        self.nav.committed = Some(now);
    }

    /// `[`: a day back on a journal with no zoom, history back anywhere
    /// else. The rule is `outl_actions::BracketWalk`, shared with the GUIs.
    pub(crate) fn bracket_back(&mut self) {
        self.bracket_step(-1);
    }

    /// `]`: the mirror of [`App::bracket_back`].
    pub(crate) fn bracket_forward(&mut self) {
        self.bracket_step(1);
    }

    fn bracket_step(&mut self, dir: i64) {
        let journal = matches!(self.view, View::Journal(_));
        match BracketWalk::at(journal, !self.zoom_stack.is_empty()) {
            // A day step is a navigation like any other: the event loop's
            // next `observe_navigation` records it.
            BracketWalk::Days => {
                if let Err(e) = self.shift_journal(dir) {
                    self.status = format!("cannot open journal: {e}");
                }
            }
            BracketWalk::History => self.nav_step(dir < 0),
        }
    }

    fn nav_step(&mut self, back: bool) {
        // Fold in whatever happened since the loop last looked, so the
        // location we leave is the real one.
        self.observe_navigation();
        loop {
            let next = if back {
                self.nav.history.back_entries().last()
            } else {
                self.nav.history.forward_entries().last()
            };
            let Some(next) = next else {
                self.status = if back {
                    "nothing to go back to".into()
                } else {
                    "nothing to go forward to".into()
                };
                return;
            };
            if !next.still_opens() {
                if back {
                    self.nav.history.drop_back();
                } else {
                    self.nav.history.drop_forward();
                }
                continue;
            }
            let current = self.nav_current();
            let target = if back {
                self.nav.history.back(current)
            } else {
                self.nav.history.forward(current)
            };
            if let Some(target) = target {
                self.restore_nav_entry(target);
            }
            return;
        }
    }

    fn restore_nav_entry(&mut self, target: NavEntry) {
        self.view = target.view.clone();
        self.selected = 0;
        self.cursor_col = 0;
        if matches!(self.view, View::Journal(_)) {
            if let Err(e) = self.ensure_view_file_exists() {
                self.status = format!("cannot open journal: {e}");
            }
        }
        self.load_current();
        // After the load: it clears the zoom, because a zoom path means
        // nothing on a freshly loaded page.
        self.zoom_stack = target.zoom.clone();
        if let Some(root) = self.zoom_root_index() {
            self.selected = root;
        }
        self.nav.committed = Some(target);
    }
}

#[cfg(test)]
mod tests;

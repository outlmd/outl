//! Find in page: `Ctrl+F` (or `/find-in-page`) opens a bar at the
//! bottom, and the selection follows the first match as you type.
//!
//! - **What it searches:** the raw text of the open page's blocks, so
//!   `todo` matches a `TODO ` prefix. While zoomed, only the zoomed
//!   subtree, the same rows `j` / `k` walk. Properties, embeds and
//!   backlinks are not searched.
//! - **Typing writes nothing.** A folded match is counted and can be
//!   stepped to, but the preview stays put; only `Enter` unfolds the
//!   blocks above it, through [`App::reveal_row`].
//! - **`Esc`** puts the selection, cursor, focus and scroll back where
//!   the bar opened.
//! - **`Enter`** keeps the match and remembers the query as
//!   [`LastSearch::Page`], so `n` / `N` repeat it and the matches stay
//!   highlighted until `Esc` in Normal.
//! - **A reload under the bar re-matches.** An external edit, a peer
//!   sync or `Ctrl+L` can reparse the page while the bar is open, and a
//!   flat index from before it names another block: `Enter` on one would
//!   unfold that block's ancestors, a synced op nobody asked for.
//!
//! The matcher is `outl_md::find`, the one owner of where a query
//! occurs; this module only decides what the TUI does with the answer.

use crate::actions::nav::search::LastSearch;
use crate::edit_buffer::EditBuffer;
use crate::state::{App, Focus, Overlay};
use anyhow::Result;
use crossterm::event::{KeyCode, KeyEvent};
use outl_md::find::{find_in_outline, landing_index, FindMatch};

#[cfg(test)]
mod tests;

/// Where the bar was opened from, restored on `Esc`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Origin {
    pub(crate) selected: usize,
    pub(crate) cursor_col: usize,
    pub(crate) focus: Focus,
    pub(crate) scroll_y: u16,
}

/// Payload for [`Overlay::Find`].
#[derive(Debug)]
pub(crate) struct FindState {
    pub(crate) query: EditBuffer,
    /// `query` as text, kept in step on every edit: the outline reads
    /// it once per row, and must not build a string each time.
    pub(crate) needle: String,
    pub(crate) origin: Origin,
    /// Every match in the searched window, folded ones included.
    pub(crate) matches: Vec<FindMatch>,
    /// Index into `matches` of the one the selection previews.
    pub(crate) current: Option<usize>,
    /// How many of `matches` sit under a folded block.
    pub(crate) folded: usize,
}

impl App {
    /// Open the find bar over the page, empty.
    pub(crate) fn open_find(&mut self) {
        let origin = Origin {
            selected: self.selected,
            cursor_col: self.cursor_col,
            focus: self.focus.clone(),
            scroll_y: self.scroll_y,
        };
        self.overlay = Some(Overlay::Find(FindState {
            query: EditBuffer::default(),
            needle: String::new(),
            origin,
            matches: Vec::new(),
            current: None,
            folded: 0,
        }));
    }

    /// Every match of `query` in the rows `j` / `k` can reach.
    pub(crate) fn page_matches(&self, query: &str) -> Vec<FindMatch> {
        let (start, end) = self.zoom_root_window();
        let mut matches = find_in_outline(&self.page.blocks, query);
        matches.retain(|m| (start..end).contains(&m.flat_index));
        matches
    }

    /// Re-match after the query changed, then preview the first visible
    /// match at or after where the bar opened. One page walk per edit.
    pub(crate) fn refresh_find(&mut self) {
        let Some(Overlay::Find(f)) = self.overlay.as_ref() else {
            return;
        };
        let needle = f.query.as_string();
        let here = (f.origin.selected, f.origin.cursor_col);
        let matches = self.page_matches(&needle);
        let folded = matches.iter().filter(|m| self.is_hidden(m)).count();
        let current = landing_index(&matches, Some(here), |m| !self.is_hidden(m));
        if let Some(Overlay::Find(f)) = self.overlay.as_mut() {
            f.needle = needle;
            f.matches = matches;
            f.current = current;
            f.folded = folded;
        }
        self.preview_find();
    }

    /// The page was reparsed under an open bar: every stored index is
    /// against the old page, so match again. Called by
    /// `load_current_no_autorun`, the one sink of every reload.
    pub(crate) fn rematch_find_after_reload(&mut self) {
        let last = self.flat_len.saturating_sub(1);
        let Some(Overlay::Find(f)) = self.overlay.as_mut() else {
            return;
        };
        f.origin.selected = f.origin.selected.min(last);
        self.refresh_find();
    }

    /// `↓` / `↑` in the bar: the next or previous match, wrapping,
    /// folded ones included.
    pub(crate) fn step_find(&mut self, forward: bool) {
        let Some(Overlay::Find(f)) = self.overlay.as_mut() else {
            return;
        };
        let len = f.matches.len();
        if len == 0 {
            return;
        }
        f.current = Some(match (f.current, forward) {
            (Some(i), true) => (i + 1) % len,
            (Some(i), false) => (i + len - 1) % len,
            (None, _) => 0,
        });
        self.preview_find();
    }

    /// `Enter`: keep the match, unfolding the blocks above it if it is
    /// folded, and remember the query for `n` / `N`.
    pub(crate) fn accept_find(&mut self) {
        let Some(Overlay::Find(f)) = self.overlay.take() else {
            return;
        };
        if f.needle.is_empty() {
            self.restore_origin(&f.origin);
            return;
        }
        self.last_search = Some(LastSearch::Page {
            query: f.needle.clone(),
            highlight: true,
        });
        let Some((i, m)) = f.current.and_then(|i| Some((i, f.matches.get(i)?))) else {
            self.restore_origin(&f.origin);
            self.status = format!("no match for {}", f.needle);
            return;
        };
        if self.land_on_match(m) {
            self.status = format!("match {}/{}", i + 1, f.matches.len());
        } else {
            // `reveal_row` said why in the status line.
            self.restore_origin(&f.origin);
        }
    }

    /// `Esc` in the bar: close it and put everything back.
    pub(crate) fn cancel_find(&mut self) {
        if let Some(Overlay::Find(f)) = self.overlay.take() {
            self.restore_origin(&f.origin);
        }
    }

    /// `Esc` in Normal: stop painting the last page search. `n` turns
    /// it back on.
    pub(crate) fn clear_find_highlight(&mut self) {
        if let Some(LastSearch::Page { highlight, .. }) = self.last_search.as_mut() {
            *highlight = false;
        }
    }

    /// The query the outline paints, if any: the open bar's, else the
    /// last page search while its highlight is on.
    pub(crate) fn find_highlight(&self) -> Option<&str> {
        if let Some(Overlay::Find(f)) = &self.overlay {
            return (!f.needle.is_empty()).then_some(f.needle.as_str());
        }
        match &self.last_search {
            Some(LastSearch::Page {
                query,
                highlight: true,
            }) => Some(query.as_str()),
            _ => None,
        }
    }

    /// Select `m`, revealing it if it is folded. `false` when it could
    /// not be shown.
    pub(crate) fn land_on_match(&mut self, m: &FindMatch) -> bool {
        if !self.reveal_row(m.flat_index) {
            return false;
        }
        self.cursor_col = m.range.start;
        self.focus = Focus::Outline;
        true
    }

    fn is_hidden(&self, m: &FindMatch) -> bool {
        self.hidden_by_collapse
            .get(m.flat_index)
            .copied()
            .unwrap_or(false)
    }

    /// Move the selection to the current match when it is visible, else
    /// back to the origin. Writes nothing: a folded match waits for `Enter`.
    fn preview_find(&mut self) {
        let Some(Overlay::Find(f)) = self.overlay.as_ref() else {
            return;
        };
        let target = f.current.and_then(|i| f.matches.get(i)).cloned();
        let origin = f.origin.clone();
        match target {
            Some(m) if !self.is_hidden(&m) => {
                self.selected = m.flat_index.min(self.flat_len.saturating_sub(1));
                self.cursor_col = m.range.start;
                self.focus = Focus::Outline;
            }
            _ => self.restore_origin(&origin),
        }
    }

    /// Clamped: the page may have shrunk since the bar opened.
    fn restore_origin(&mut self, origin: &Origin) {
        self.selected = origin.selected.min(self.flat_len.saturating_sub(1));
        self.cursor_col = origin.cursor_col;
        self.focus = origin.focus.clone();
        self.scroll_y = origin.scroll_y;
        if self.focus == Focus::Outline {
            self.clamp_cursor_col();
        }
    }
}

/// The bar's own keys: everything the line editor leaves.
pub(crate) fn handle_key(app: &mut App, key: KeyEvent) -> Result<bool> {
    match key.code {
        KeyCode::Esc => app.cancel_find(),
        KeyCode::Enter => app.accept_find(),
        KeyCode::Down => app.step_find(true),
        KeyCode::Up => app.step_find(false),
        _ => {}
    }
    Ok(false)
}

//! `*` / `#` — search the workspace for the word under the cursor —
//! and `n` / `N`, which repeat whichever search ran last.
//!
//! The workspace search itself belongs to the `/search` overlay and the
//! page match to `actions::find`; this module only extracts the word,
//! remembers the last search, and walks it, so neither can disagree
//! with `n` about what a hit is.

use crate::state::{App, Focus, SearchHit, View};
use anyhow::Result;

/// What `n` / `N` repeat (vim: the last search, of either kind).
#[derive(Debug, Clone)]
pub(crate) enum LastSearch {
    /// `/search`, `:search`, `*`, `#`: the hits as the overlay closed
    /// on them. `cursor` is the hit last shown.
    Workspace { hits: Vec<SearchHit>, cursor: usize },
    /// Find in page. Only the query: each `n` re-matches whatever page
    /// is open, so there is no index to go stale and nothing for a
    /// rename to repoint. `highlight` is off after `Esc` in Normal.
    Page { query: String, highlight: bool },
}

impl App {
    /// `n` — the next hit or match of the last search, wrapping.
    pub(crate) fn search_next(&mut self) -> Result<()> {
        self.step_last_search(true)
    }

    /// `N` — the previous one, wrapping.
    pub(crate) fn search_prev(&mut self) -> Result<()> {
        self.step_last_search(false)
    }

    fn step_last_search(&mut self, forward: bool) -> Result<()> {
        match self.last_search.as_mut() {
            None => self.status = "no previous search".into(),
            Some(LastSearch::Page { query, highlight }) => {
                *highlight = true;
                let query = query.clone();
                self.step_page_match(&query, forward);
            }
            Some(LastSearch::Workspace { hits, cursor }) => {
                if hits.is_empty() {
                    return Ok(());
                }
                let len = hits.len();
                *cursor = if forward {
                    (*cursor + 1) % len
                } else {
                    (*cursor + len - 1) % len
                };
                let (hit, at) = (hits[*cursor].clone(), *cursor);
                // On a refusal the status line already says why.
                if self.jump_to_search_hit(&hit)? {
                    self.status = format!("hit {}/{len}", at + 1);
                }
            }
        }
        Ok(())
    }

    /// The page match after (or before) the cursor, re-matched now.
    fn step_page_match(&mut self, query: &str, forward: bool) {
        let matches = self.page_matches(query);
        if matches.is_empty() {
            self.status = format!("no match for {query}");
            return;
        }
        let here = (self.selected, self.cursor_col);
        let at = |m: &outl_md::find::FindMatch| (m.flat_index, m.range.start);
        let i = if forward {
            matches.iter().position(|m| at(m) > here).unwrap_or(0)
        } else {
            let before = matches.iter().rposition(|m| at(m) < here);
            before.unwrap_or(matches.len() - 1)
        };
        if self.land_on_match(&matches[i]) {
            self.status = format!("match {}/{}", i + 1, matches.len());
        }
    }

    /// Open the page a workspace hit lives on and select its block,
    /// unfolding the blocks above it when it is folded away. `false`
    /// when the fold could not be opened; see `land_on_hit_row`.
    pub(crate) fn jump_to_search_hit(&mut self, h: &SearchHit) -> Result<bool> {
        if h.md_path.starts_with(self.workspace_root.join("journals")) {
            if let Some(stem) = h.md_path.file_stem().and_then(|s| s.to_str()) {
                if let Ok(date) = chrono::NaiveDate::parse_from_str(stem, "%Y-%m-%d") {
                    self.view = View::Journal(date);
                }
            }
        } else {
            self.view = View::Page(h.md_path.clone());
        }
        self.cursor_col = 0;
        self.focus = Focus::Outline;
        self.ensure_view_file_exists()?;
        self.load_current();
        // Resolved *after* the load: the path is only meaningful
        // against the page now in memory, and a flat index captured at
        // search time goes stale when the page changed in between.
        let row = outl_md::outline_ops::index_for_path(&self.page.blocks, &h.block_path)
            .unwrap_or(0)
            .min(self.flat_len.saturating_sub(1));
        Ok(self.land_on_hit_row(row))
    }

    /// Select `row` through `reveal_row`. When its fold cannot be
    /// opened, park on the nearest drawn row above it (the folded block
    /// hiding it) rather than on whatever the load left, and keep
    /// `reveal_row`'s reason in the status line. `false` in that case.
    pub(crate) fn land_on_hit_row(&mut self, row: usize) -> bool {
        if self.reveal_row(row) {
            return true;
        }
        let hidden = |i: usize| self.hidden_by_collapse.get(i).copied().unwrap_or(false);
        let parked = (0..=row).rev().find(|&i| !hidden(i)).unwrap_or(0);
        self.selected = parked;
        false
    }

    /// `*` / `#` — extract the word under the cursor and feed it to
    /// the workspace search. Direction is `forward = true` for `*`,
    /// `false` for `#`. No-op when the cursor isn't sitting on a word.
    pub(crate) fn search_word_under_cursor(&mut self, forward: bool) -> Result<()> {
        let text = self.current_block_text();
        let Some(word) = word_under_cursor(&text, self.cursor_col) else {
            self.status = "no word under cursor".into();
            return Ok(());
        };
        self.run_inline_search(&word, forward)
    }

    /// Build a search the same way the `/` overlay does, jump straight
    /// to the first hit, persist the rest into `last_search` so
    /// `n`/`N` can walk through them. Used by `*` / `#`.
    fn run_inline_search(&mut self, query: &str, forward: bool) -> Result<()> {
        // Reuse the overlay's machinery: open, set query, refresh,
        // accept. Cheaper than reimplementing the workspace walk.
        self.open_search();
        if let Some(crate::state::Overlay::Search(ref mut s)) = self.overlay {
            s.query = crate::edit_buffer::EditBuffer::from_text(query);
        }
        self.refresh_search();
        self.accept_search()?;
        if forward {
            // `accept_search` already lands on hit 0; nothing else to do.
        } else {
            // `accept_search` set `last_search.cursor = 0`. `search_prev`
            // wraps 0 → len-1, which is exactly the last hit `#` wants.
            self.search_prev()?;
        }
        Ok(())
    }
}

/// Extract the word under `cursor` from `text`. A "word" is a
/// contiguous run of non-whitespace chars. Returns `None` on
/// whitespace / empty text.
fn word_under_cursor(text: &str, cursor: usize) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return None;
    }
    let pos = cursor.min(chars.len().saturating_sub(1));
    if chars[pos].is_whitespace() {
        return None;
    }
    let mut start = pos;
    while start > 0 && !chars[start - 1].is_whitespace() {
        start -= 1;
    }
    let mut end = pos;
    while end < chars.len() && !chars[end].is_whitespace() {
        end += 1;
    }
    let word: String = chars[start..end].iter().collect();
    if word.is_empty() {
        None
    } else {
        Some(word)
    }
}

#[cfg(test)]
mod word_tests {
    use super::word_under_cursor;

    #[test]
    fn returns_word_under_cursor() {
        assert_eq!(
            word_under_cursor("hello world", 2),
            Some("hello".to_string())
        );
        assert_eq!(
            word_under_cursor("hello world", 6),
            Some("world".to_string())
        );
    }

    #[test]
    fn returns_none_on_whitespace_or_empty() {
        assert_eq!(word_under_cursor("hello world", 5), None);
        assert_eq!(word_under_cursor("", 0), None);
        assert_eq!(word_under_cursor("   ", 1), None);
    }

    #[test]
    fn clamps_past_end() {
        assert_eq!(
            word_under_cursor("hello", 99),
            Some("hello".to_string()),
            "cursor past EOL still picks up the last word"
        );
    }
}

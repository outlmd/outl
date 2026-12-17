//! `g b`: the blocks that cite the selected block.
//!
//! The count drawn at the end of a cited block's row and the list this
//! overlay shows are `outl_actions::block_refs`' answer, never this
//! crate's: it owns what "cited" means (distinct citing blocks, a `((x))`
//! and a `!((x))` alike) and rebuilds each citing block as the same
//! `Backlink` row the page backlinks panel uses.
//!
//! The list is read once when the overlay opens, for the reason
//! `RemindersState` gives: nothing can change while the overlay owns the
//! keyboard. Opening it reads the citing pages from disk, so it is a
//! chord's cost and never a frame's; the per-row count in
//! `view::row_chrome` is a hash lookup in the in-memory index.

use crossterm::event::{KeyCode, KeyEvent};
use outl_actions::{block_ref_backlinks, find_by_slug, page_meta, Backlink};

use crate::state::{App, Focus, Mode, Overlay, SearchHit};

/// What the overlay shows: one row per citing block, and the highlight.
#[derive(Debug)]
pub(crate) struct BlockRefsState {
    /// Citing blocks, by page then outline order.
    pub(crate) rows: Vec<Backlink>,
    /// Index into [`Self::rows`] of the highlighted row.
    pub(crate) selected: usize,
}

impl BlockRefsState {
    /// Clamped cursor move.
    fn step(&mut self, delta: i32) {
        let last = self.rows.len().saturating_sub(1) as i32;
        self.selected = (self.selected as i32 + delta).clamp(0, last) as usize;
    }
}

impl App {
    /// `g b` - list the blocks that cite the selected block.
    ///
    /// Zero citations opens nothing and says so, so the chord never
    /// looks broken. While the index is still building the answer is
    /// not known, which is not the same as zero.
    pub(crate) fn open_block_refs(&mut self) {
        if !matches!(self.focus, Focus::Outline) || !matches!(self.mode, Mode::Normal) {
            self.status = "block references need a block in the outline - press Esc first".into();
            return;
        }
        if self.has_pending_index() {
            self.status = "block references are still being indexed".into();
            return;
        }
        // The citing pages are read from disk, and the index was patched
        // at the last save: flush so an edit a keystroke ago is in both.
        self.flush_pending_save();
        let Some(&id) = self.id_by_flat.get(self.selected) else {
            self.status = "this block has no id yet - save it first".into();
            return;
        };
        let workspace = &self.workspace;
        let rows = block_ref_backlinks(&self.index, &self.workspace_root, id, |slug| {
            find_by_slug(workspace, slug).and_then(|page| page_meta(workspace, page))
        });
        if rows.is_empty() {
            self.status = "No blocks reference this block".into();
            return;
        }
        self.overlay = Some(Overlay::BlockRefs(BlockRefsState { rows, selected: 0 }));
    }

    /// `Enter` - close the overlay and land on the highlighted citing
    /// block, through the same jump a workspace search hit takes: it
    /// opens the page, resolves the path against the page now in
    /// memory, and unfolds what hides the block.
    fn open_selected_block_ref(&mut self) {
        let Some(Overlay::BlockRefs(state)) = self.overlay.take() else {
            return;
        };
        let Some(row) = state.rows.get(state.selected) else {
            return;
        };
        let Some(md_path) = row.source_path.clone() else {
            self.status = "that block is not on a page".into();
            return;
        };
        let hit = SearchHit {
            page_label: row
                .source_page
                .as_ref()
                .map(|p| p.title.clone())
                .unwrap_or_default(),
            page_icon: None,
            md_path,
            snippet: row.block_text.clone(),
            block_path: row.source_block_path.clone(),
            score: 0,
        };
        if let Err(e) = self.jump_to_search_hit(&hit) {
            self.status = format!("could not open {}: {e}", hit.page_label);
        }
    }
}

/// Keys while the overlay is open.
pub(crate) fn handle_key(app: &mut App, key: KeyEvent) -> anyhow::Result<bool> {
    let delta = match key.code {
        KeyCode::Esc | KeyCode::Char('q') => {
            app.overlay = None;
            return Ok(false);
        }
        KeyCode::Enter => {
            app.open_selected_block_ref();
            return Ok(false);
        }
        KeyCode::Up | KeyCode::Char('k') => -1,
        KeyCode::Down | KeyCode::Char('j') => 1,
        _ => return Ok(false),
    };
    if let Some(Overlay::BlockRefs(state)) = app.overlay.as_mut() {
        state.step(delta);
    }
    Ok(false)
}

#[cfg(test)]
mod tests;

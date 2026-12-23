//! The Unlinked references section: whether it is open, what it lists,
//! moving through it and linking a mention.
//!
//! Closed by default and opened per page visit, so opening a page never
//! pays for the matching scan. Matching and rewriting are
//! `outl_actions`'; this module only asks.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use outl_actions::{ActionError, Backlink};

use crate::actions::block::backlink_gesture::BacklinkGesture;
use crate::actions::block::backlink_target::BacklinkTarget;
use crate::state::{App, Focus};
use crate::view::backlinks::Panel;

/// Most rows drawn; a short page title can match thousands of blocks.
const ROW_CAP: usize = 200;

/// The rows of one page, sorted and capped.
pub(crate) struct Listing {
    pub(crate) rows: Vec<Backlink>,
    /// How many matched before the cap.
    pub(crate) total: usize,
}

#[derive(Clone, PartialEq, Eq)]
struct ListingKey {
    generation: u64,
    slug: String,
    newest_first: bool,
}

/// Everything the drawn lines read.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct LinesKey {
    pub(crate) generation: u64,
    pub(crate) slug: String,
    pub(crate) epoch: u64,
    pub(crate) width: u16,
    pub(crate) newest_first: bool,
    pub(crate) focused: Option<usize>,
}

/// One field on `App`.
#[derive(Default)]
pub(crate) struct UnlinkedSection {
    /// Slug of the page the section is open on.
    open_for: Option<String>,
    /// The latest index build matches unlinked mentions.
    pub(crate) building: bool,
    /// Bumped whenever the backlink index changes.
    generation: Cell<u64>,
    memo: RefCell<Option<(ListingKey, Rc<Listing>)>>,
    lookups: Cell<u64>,
    /// The drawn lines; see `view::unlinked`.
    pub(crate) lines: RefCell<Option<(LinesKey, Panel)>>,
}

impl UnlinkedSection {
    pub(crate) fn is_open(&self, slug: &str) -> bool {
        self.open_for.as_deref() == Some(slug)
    }

    /// A view was loaded: a different page closes the section.
    pub(crate) fn on_load(&mut self, slug: &str) {
        if !self.is_open(slug) {
            self.open_for = None;
        }
    }

    /// The index changed: what was memoised may be stale.
    pub(crate) fn invalidate(&self) {
        self.generation.set(self.generation.get().wrapping_add(1));
    }

    pub(crate) fn generation(&self) -> u64 {
        self.generation.get()
    }

    /// How many times the index was asked. A test seam.
    #[cfg(test)]
    pub(crate) fn lookups(&self) -> u64 {
        self.lookups.get()
    }
}

impl App {
    pub(crate) fn unlinked_is_open(&self) -> bool {
        self.unlinked.is_open(&self.current_slug())
    }

    /// `g u`: open the section, or close it.
    pub(crate) fn toggle_unlinked_references(&mut self) {
        if !self.page_sections_visible() {
            self.status = "zoom out to see unlinked references".into();
            return;
        }
        if self.unlinked_is_open() && self.show_backlinks {
            self.unlinked.open_for = None;
            if matches!(self.focus, Focus::Unlinked { .. }) {
                self.focus = Focus::Outline;
            }
            return;
        }
        // Asking for references brings a hidden panel back.
        self.show_backlinks = true;
        self.unlinked.open_for = Some(self.current_slug());
        self.request_unlinked_index();
    }

    /// Start a build with unlinked matching when the open section has
    /// none to read and none on the way. The current index stays live.
    pub(super) fn request_unlinked_index(&mut self) {
        let has = self
            .backlink_index
            .borrow()
            .as_ref()
            .is_some_and(|i| i.has_unlinked());
        let coming = self.unlinked.building && self.backlink_index_rx.is_some();
        if self.unlinked_is_open() && !has && !coming {
            self.spawn_backlink_index_rebuild();
        }
    }

    /// The open page's mentions, memoised. `None` while the index that
    /// can answer is still being built.
    pub(crate) fn unlinked_listing(&self) -> Option<Rc<Listing>> {
        let key = ListingKey {
            generation: self.unlinked.generation(),
            slug: self.current_slug(),
            newest_first: self.backlinks_newest_first,
        };
        if let Some((k, listing)) = self.unlinked.memo.borrow().as_ref() {
            if *k == key {
                return Some(listing.clone());
            }
        }
        let borrow = self.backlink_index.borrow();
        let index = borrow.as_ref().filter(|i| i.has_unlinked())?;
        let meta = outl_actions::find_by_slug(&self.workspace, &key.slug)
            .and_then(|id| outl_actions::page_meta(&self.workspace, id));
        self.unlinked.lookups.set(self.unlinked.lookups.get() + 1);
        let mut rows: Vec<Backlink> = meta
            .map(|m| index.unlinked_for_page(&self.workspace, &m))
            .unwrap_or_default()
            .into_iter()
            .map(|r| r.backlink)
            .collect();
        outl_actions::sort_backlinks(&mut rows, key.newest_first);
        let total = rows.len();
        rows.truncate(ROW_CAP);
        let listing = Rc::new(Listing { rows, total });
        *self.unlinked.memo.borrow_mut() = Some((key, listing.clone()));
        Some(listing)
    }

    /// How many rows the cursor can land on.
    pub(super) fn unlinked_rows_navigable(&self) -> usize {
        if !self.show_backlinks || !self.page_sections_visible() || !self.unlinked_is_open() {
            return 0;
        }
        self.unlinked_listing().map_or(0, |l| l.rows.len())
    }

    /// Step from what is above the section onto its first row.
    pub(super) fn enter_unlinked(&mut self) -> bool {
        if self.unlinked_rows_navigable() == 0 {
            return false;
        }
        self.focus = Focus::Unlinked { idx: 0 };
        self.cursor_col = 0;
        true
    }

    pub(super) fn unlinked_step_forward(&mut self, idx: usize) -> bool {
        if idx + 1 >= self.unlinked_rows_navigable() {
            return false;
        }
        self.focus = Focus::Unlinked { idx: idx + 1 };
        true
    }

    /// Up one row, then the last backlink stop, then the outline.
    pub(super) fn unlinked_step_backward(&mut self, idx: usize) -> bool {
        self.cursor_col = 0;
        if idx > 0 {
            self.focus = Focus::Unlinked { idx: idx - 1 };
            return true;
        }
        self.focus = Focus::Outline;
        if self.backlinks_navigable() {
            let rows = self.backlinks_for_current();
            if let Some(bl) = rows.last() {
                self.focus = Focus::Backlink {
                    idx: rows.len() - 1,
                    node: self.backlink_row_stops(bl).last().copied().flatten(),
                };
            }
        }
        true
    }

    /// `Focus::Unlinked { idx }` pulled back inside the list.
    pub(crate) fn clamp_unlinked_focus(&self, idx: usize) -> Focus {
        match self.unlinked_rows_navigable() {
            0 => Focus::Outline,
            rows => Focus::Unlinked {
                idx: idx.min(rows - 1),
            },
        }
    }

    /// `Enter` on a row: turn its mention into a link to this page.
    pub(crate) fn link_focused_unlinked(&mut self) {
        let Focus::Unlinked { idx } = self.focus else {
            return;
        };
        let Some(row) = self
            .unlinked_listing()
            .and_then(|l| l.rows.get(idx).cloned())
        else {
            return;
        };
        let meta = outl_actions::find_by_slug(&self.workspace, &self.current_slug())
            .and_then(|id| outl_actions::page_meta(&self.workspace, id));
        let source = row.source_page.as_ref();
        let target = source.and_then(|p| {
            Some(BacklinkTarget {
                page: crate::actions::node_id(&p.id)?,
                block: crate::actions::node_id(&row.block_id)?,
            })
        });
        let (Some(meta), Some(target), Some(source)) = (meta, target, source) else {
            self.status = outl_actions::refusal::unlinked_mention_gone_text().into();
            return;
        };
        let mut gone = false;
        let linked = self.commit_backlink_mutation(
            target,
            BacklinkGesture::MarkerFromLoggedText,
            |ws, hlc, block| match outl_actions::link_unlinked_mention(ws, hlc, block, &meta)? {
                Some(_) => Ok(()),
                // An error stops the commit before it records anything.
                None => {
                    gone = true;
                    Err(ActionError::NotInTree(block.to_string()))
                }
            },
        );
        if gone {
            self.status = outl_actions::refusal::unlinked_mention_gone_text().into();
        } else if linked {
            self.status = "linked".into();
        }
        if !linked {
            // The row was stale: re-read its page so it is redrawn.
            self.reindex_backlinks_for_slug(&source.slug);
            self.focus = self.clamp_unlinked_focus(idx);
        }
    }
}

#[cfg(test)]
#[path = "unlinked_tests.rs"]
mod tests;

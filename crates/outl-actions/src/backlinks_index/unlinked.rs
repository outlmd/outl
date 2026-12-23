//! The opt-in unlinked-references half of [`BacklinkIndex`].
//!
//! The matching lives in [`crate::unlinked`]; this is how the index turns
//! it on, feeds it from its two walkers and answers a page from it.

use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

use outl_core::workspace::Workspace;

use super::{disk, keys_for_page, BacklinkIndex, PageMeta, TargetKey};
use crate::page::{find_by_slug, read_text_prop};
use crate::unlinked::{BlockRecord, UnlinkedIndex, UnlinkedRef, UNLINKED_REFERENCES_KEY};

/// [`crate::build_backlink_index`], also matching unlinked references.
pub fn build_backlink_index_with_unlinked(workspace: &Workspace, root: &Path) -> BacklinkIndex {
    finish(super::build_from_workspace(workspace, root, collecting()))
}

/// [`crate::build_backlink_index_from_disk`], also matching unlinked
/// references.
pub fn build_backlink_index_from_disk_with_unlinked(
    metas: &[PageMeta],
    root: &Path,
) -> BacklinkIndex {
    finish(disk::build_into(metas, root, collecting()))
}

fn collecting() -> BacklinkIndex {
    BacklinkIndex {
        unlinked: Some(UnlinkedIndex::default()),
        ..BacklinkIndex::default()
    }
}

/// One scan once every page is in, so each block is scanned once.
fn finish(mut index: BacklinkIndex) -> BacklinkIndex {
    if let Some(unlinked) = index.unlinked.as_mut() {
        unlinked.rebuild(&index.claims);
    }
    index
}

impl BacklinkIndex {
    /// Whether this index was built with unlinked matching.
    pub fn has_unlinked(&self) -> bool {
        self.unlinked.is_some()
    }

    /// Blocks naming `meta`'s page in plain text: none from the page
    /// itself, none that already link it, and none at all when the page
    /// sets `unlinked-references:: false` or the index was not built with
    /// unlinked matching. Display order is the caller's job, as with
    /// [`Self::for_page`].
    pub fn unlinked_for_page(&self, workspace: &Workspace, meta: &PageMeta) -> Vec<UnlinkedRef> {
        let Some(unlinked) = &self.unlinked else {
            return Vec::new();
        };
        let opted_out = find_by_slug(workspace, &meta.slug)
            .and_then(|id| read_text_prop(workspace, id, UNLINKED_REFERENCES_KEY))
            .is_some_and(|v| v.trim().eq_ignore_ascii_case("false"));
        if opted_out {
            return Vec::new();
        }
        let mut keys = keys_for_page(workspace, meta, &self.claims);
        keys.retain(|k| !matches!(k, TargetKey::Namespace(_)));
        let linked: HashSet<String> = self.hit_ids(&keys).into_iter().collect();
        unlinked.lookup(&meta.slug, &linked)
    }

    /// Drop everything about a deleted page, or the old slug of a renamed
    /// one.
    pub fn forget_page(&mut self, slug: &str) {
        Arc::make_mut(&mut self.claims).remove_page(slug);
        self.remove_page(slug);
        if let Some(unlinked) = self.unlinked.as_mut() {
            unlinked.remove_page(slug, &self.claims);
        }
    }

    /// Hand one freshly walked page to the unlinked half, re-scanning.
    pub(super) fn rescan_unlinked(
        &mut self,
        meta: &PageMeta,
        source_path: &Path,
        blocks: Vec<BlockRecord>,
    ) {
        if let Some(unlinked) = self.unlinked.as_mut() {
            unlinked.replace_page(meta, source_path.to_path_buf(), blocks, &self.claims);
        }
    }
}

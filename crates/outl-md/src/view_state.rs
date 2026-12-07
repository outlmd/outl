//! Names of the synced backlinks-view keys (RFC 0683).
//!
//! The filter, the sort order and the three section folds are stored as
//! `Op::SetProp` under these hidden keys, so they converge through the op
//! log like any property. They never belong in a `.md`: the renderers hide
//! them (`outl_actions::tree::is_page_model_key`) and the `.md` -> tree
//! direction ([`skipped_on_md_read`]) never emits a `SetProp` for them, so a
//! hand-typed `outl-backlinks-filter:: x` line cannot overwrite the synced value.
//!
//! The `outl-` prefix is what makes them reserved: a person (or an import)
//! can type `backlinks-order:: oldest` as an ordinary page property, and that
//! line must keep reaching the op log and the `.md`. Plain names would have
//! been skipped on read and hidden on render, deleting the line silently.
//!
//! The strings live here, not in `outl-actions`, because `diff.rs` has to
//! skip them and `outl-md` cannot depend on `outl-actions`. The only reader
//! and writer is `outl_actions::view_prefs`. Precedent:
//! [`crate::frontmatter::PAGE_FRONTMATTER_KEY`].

/// The page's backlinks filter. Anchored on the page root.
pub const BACKLINKS_FILTER_KEY: &str = "outl-backlinks-filter";
/// Backlinks sort order. Anchored on `NodeId::root()`.
pub const BACKLINKS_ORDER_KEY: &str = "outl-backlinks-order";
/// Whether the Backlinks section is folded. Anchored on `NodeId::root()`.
pub const SECTION_FOLD_BACKLINKS_KEY: &str = "outl-section-fold-backlinks";
/// Whether the Nested pages section is folded. Anchored on `NodeId::root()`.
pub const SECTION_FOLD_NESTED_PAGES_KEY: &str = "outl-section-fold-nested-pages";
/// Whether the Mentions section is folded. Anchored on `NodeId::root()`.
pub const SECTION_FOLD_NAMESPACE_MENTIONS_KEY: &str = "outl-section-fold-namespace-mentions";

/// Every synced view-state key.
pub const VIEW_STATE_KEYS: [&str; 5] = [
    BACKLINKS_FILTER_KEY,
    BACKLINKS_ORDER_KEY,
    SECTION_FOLD_BACKLINKS_KEY,
    SECTION_FOLD_NESTED_PAGES_KEY,
    SECTION_FOLD_NAMESPACE_MENTIONS_KEY,
];

/// Exact match, like `is_page_model_key`.
pub fn is_view_state_key(key: &str) -> bool {
    VIEW_STATE_KEYS.contains(&key)
}

/// The keys `.md` -> tree never emits a `SetProp` for.
///
/// `page-slug` / `page-kind` are owned by `outl-actions::page` (inlined: no
/// dep on `outl-actions`; keep in sync with `outl_actions::page::{SLUG_KEY,
/// KIND_KEY}`). `page-frontmatter` is written only by
/// `reconcile::page_root::sync_page_frontmatter` from the real `---` fence;
/// a typed `page-frontmatter::` line would replace the fence body and the
/// next projection would clobber the YAML. The view-state keys are synced
/// state, never a `.md` fact.
pub fn skipped_on_md_read(key: &str) -> bool {
    key == "page-slug"
        || key == "page-kind"
        || key == crate::frontmatter::PAGE_FRONTMATTER_KEY
        || is_view_state_key(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn view_state_keys_match_exactly() {
        for k in VIEW_STATE_KEYS {
            assert!(is_view_state_key(k));
        }
        assert!(!is_view_state_key("outl-backlinks-filter "));
        assert!(!is_view_state_key("title"));
    }

    #[test]
    fn skipped_covers_the_book_keeping_keys_too() {
        for k in ["page-slug", "page-kind", "page-frontmatter"] {
            assert!(skipped_on_md_read(k));
        }
        assert!(!skipped_on_md_read("title"));
    }
}

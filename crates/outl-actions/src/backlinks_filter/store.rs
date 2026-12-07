//! Where a device keeps its backlinks filters.
//!
//! `<root>/.outl/state/backlink-filters-<actor>.json`: one file per device,
//! the `merges-<actor>.json` rule. A transport that copies `.outl/state/`
//! (Syncthing, a shared folder) therefore never makes two devices overwrite,
//! or prune, each other's filters.
//!
//! ## Root invariants 7 and 9
//!
//! - **Not an `Op`, not a page property (invariant 7).** Nothing here has
//!   to converge: a filter is how one device looks at a page. A page
//!   property would write `key::` into the `.md`, run `commit_page` and drop
//!   the backlink index on every click.
//! - **Who writes:** only [`BacklinkFilterBook::set`], reached through the
//!   `set_backlinks_filter` command, into this device's own file.
//! - **Who reads:** `page_backlinks`, through an in-memory copy the caller
//!   keeps (the file is read once per root and actor).
//! - **How a test gets its own copy:** `root` and `actor` are parameters,
//!   there is no global.
//! - **What cleans it up:** an empty filter removes its key; a key whose
//!   page id is no longer live is pruned on the next write; and only from
//!   this device's own file. Losing the file is harmless: the filters are
//!   gone and every backlink is listed.
//!
//! Keyed by the page's **id**, so a filter follows its page through a rename.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use outl_core::id::ActorId;
use serde::Serialize;
use tracing::warn;

use super::BacklinkFilter;

const VERSION: u32 = 1;

/// `<root>/.outl/state/backlink-filters-<actor>.json`.
pub fn backlink_filters_path(root: &Path, actor: &ActorId) -> PathBuf {
    root.join(".outl")
        .join("state")
        .join(format!("backlink-filters-{actor}.json"))
}

/// This device's per-page filters for one workspace, keyed by **page id**.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BacklinkFilterBook {
    by_page: BTreeMap<String, BacklinkFilter>,
}

#[derive(Serialize)]
struct OnDisk<'a> {
    version: u32,
    pages: &'a BTreeMap<String, BacklinkFilter>,
}

impl BacklinkFilterBook {
    /// Missing file: empty. Corrupt JSON: empty plus a `warn!`. An entry that
    /// fails to parse (blank text, invalid slug) is dropped, the rest kept.
    pub fn load(root: &Path, actor: &ActorId) -> Self {
        let path = backlink_filters_path(root, actor);
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Self::default(),
            Err(e) => {
                warn!("backlink filters: could not read {}: {e}", path.display());
                return Self::default();
            }
        };
        let value: serde_json::Value = match serde_json::from_slice(&bytes) {
            Ok(v) => v,
            Err(e) => {
                warn!("backlink filters: {} is not JSON: {e}", path.display());
                return Self::default();
            }
        };
        let mut by_page = BTreeMap::new();
        let pages = value.get("pages").and_then(|p| p.as_object());
        for (id, raw) in pages.into_iter().flatten() {
            match serde_json::from_value::<BacklinkFilter>(raw.clone()) {
                Ok(f) => {
                    let f = f.normalized();
                    if !f.is_empty() {
                        by_page.insert(id.clone(), f);
                    }
                }
                Err(e) => warn!("backlink filters: dropping the entry for {id}: {e}"),
            }
        }
        Self { by_page }
    }

    /// The filter saved for `page_id`; empty when none.
    pub fn get(&self, page_id: &str) -> BacklinkFilter {
        self.by_page.get(page_id).cloned().unwrap_or_default()
    }

    /// Normalize and store `filter` for `page_id` (empty removes the key),
    /// drop keys whose page is not in `live_page_ids`, and write the file
    /// atomically. Memory is updated before the write; a write error is
    /// returned and the caller logs it (losing the file is harmless).
    pub fn set<'a>(
        &mut self,
        root: &Path,
        actor: &ActorId,
        page_id: &str,
        filter: BacklinkFilter,
        live_page_ids: impl IntoIterator<Item = &'a str>,
    ) -> std::io::Result<BacklinkFilter> {
        let filter = filter.normalized();
        if filter.is_empty() {
            self.by_page.remove(page_id);
        } else {
            self.by_page.insert(page_id.to_string(), filter.clone());
        }
        let live: HashSet<&str> = live_page_ids.into_iter().collect();
        self.by_page
            .retain(|id, _| id == page_id || live.contains(id.as_str()));

        let path = backlink_filters_path(root, actor);
        let body = serde_json::to_vec_pretty(&OnDisk {
            version: VERSION,
            pages: &self.by_page,
        })
        .map_err(std::io::Error::other)?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        outl_md::write_atomic(&path, &body)?;
        Ok(filter)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backlinks_filter::{BacklinkFilterClause, BacklinkFilterFacet};

    fn filter(slug: &str) -> BacklinkFilter {
        BacklinkFilter {
            clauses: vec![BacklinkFilterClause {
                facet: BacklinkFilterFacet::page(slug, "", Some(format!("id-{slug}"))).unwrap(),
                exclude: false,
            }],
        }
    }

    fn book_with(
        root: &Path,
        actor: &ActorId,
        page: &str,
        f: BacklinkFilter,
    ) -> BacklinkFilterBook {
        let mut book = BacklinkFilterBook::load(root, actor);
        book.set(root, actor, page, f, [page]).unwrap();
        book
    }

    #[test]
    fn the_file_lives_under_state_and_is_named_by_actor() {
        let actor = ActorId::new();
        let p = backlink_filters_path(Path::new("/w"), &actor);
        assert_eq!(
            p,
            Path::new("/w/.outl/state").join(format!("backlink-filters-{actor}.json"))
        );
    }

    #[test]
    fn round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let actor = ActorId::new();
        let book = book_with(dir.path(), &actor, "p1", filter("ops"));
        let loaded = BacklinkFilterBook::load(dir.path(), &actor);
        assert_eq!(loaded, book);
        assert_eq!(loaded.get("p1"), filter("ops"));
        assert!(loaded.get("p2").is_empty());
    }

    #[test]
    fn an_empty_filter_removes_its_key() {
        let dir = tempfile::tempdir().unwrap();
        let actor = ActorId::new();
        let mut book = book_with(dir.path(), &actor, "p1", filter("ops"));
        book.set(dir.path(), &actor, "p1", BacklinkFilter::default(), ["p1"])
            .unwrap();
        let text = std::fs::read_to_string(backlink_filters_path(dir.path(), &actor)).unwrap();
        assert!(!text.contains("p1"), "{text}");
        assert!(BacklinkFilterBook::load(dir.path(), &actor)
            .get("p1")
            .is_empty());
    }

    #[test]
    fn dead_page_ids_are_pruned_on_write() {
        let dir = tempfile::tempdir().unwrap();
        let actor = ActorId::new();
        let mut book = book_with(dir.path(), &actor, "gone", filter("ops"));
        book.set(dir.path(), &actor, "p1", filter("ops"), ["p1"])
            .unwrap();
        let loaded = BacklinkFilterBook::load(dir.path(), &actor);
        assert!(loaded.get("gone").is_empty());
        assert!(!loaded.get("p1").is_empty());
    }

    #[test]
    fn a_corrupt_file_reads_as_empty_not_as_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let actor = ActorId::new();
        let path = backlink_filters_path(dir.path(), &actor);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"{ not json").unwrap();
        assert_eq!(
            BacklinkFilterBook::load(dir.path(), &actor),
            BacklinkFilterBook::default()
        );
    }

    #[test]
    fn an_invalid_entry_is_dropped_and_the_rest_kept() {
        let dir = tempfile::tempdir().unwrap();
        let actor = ActorId::new();
        let path = backlink_filters_path(dir.path(), &actor);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let body = r#"{"version":1,"pages":{
            "bad-text":{"clauses":[{"facet":{"kind":"text","query":"  "},"exclude":false}]},
            "bad-slug":{"clauses":[{"facet":{"kind":"page","slug":"a/b"},"exclude":false}]},
            "good":{"clauses":[{"facet":{"kind":"page","slug":"ops"},"exclude":true}]}}}"#;
        std::fs::write(&path, body).unwrap();
        let book = BacklinkFilterBook::load(dir.path(), &actor);
        assert!(book.get("bad-text").is_empty());
        assert!(book.get("bad-slug").is_empty());
        assert_eq!(book.get("good").clauses.len(), 1);
        assert!(book.get("good").clauses[0].exclude);
    }

    #[test]
    fn two_roots_are_two_books() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let actor = ActorId::new();
        book_with(a.path(), &actor, "p1", filter("ops"));
        assert!(BacklinkFilterBook::load(b.path(), &actor)
            .get("p1")
            .is_empty());
    }

    #[test]
    fn two_actors_on_one_root_are_two_books() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (ActorId::new(), ActorId::new());
        book_with(dir.path(), &a, "pa", filter("ops"));
        let before = std::fs::read(backlink_filters_path(dir.path(), &a)).unwrap();
        // B neither reads A's entry nor prunes it.
        let mut book_b = BacklinkFilterBook::load(dir.path(), &b);
        assert!(book_b.get("pa").is_empty());
        book_b
            .set(dir.path(), &b, "pb", filter("ops"), ["pb"])
            .unwrap();
        assert_eq!(
            std::fs::read(backlink_filters_path(dir.path(), &a)).unwrap(),
            before
        );
        assert!(!BacklinkFilterBook::load(dir.path(), &a)
            .get("pa")
            .is_empty());
    }
}

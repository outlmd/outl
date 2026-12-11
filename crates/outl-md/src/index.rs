//! Workspace-wide derived index.
//!
//! Walks the `pages/` and `journals/` directories, parses each `.md`,
//! and builds in-memory maps the TUI / GUI / mobile can query without
//! re-walking the filesystem:
//!
//! - `slug → PageEntry` (filename without `.md`).
//! - `title → slug` (the `title::` property plus every `alias::` name; falls back to slug).
//! - block-level lookup (`((blk-XXXXXX))` → block, reverse refs, etc).
//!
//! **Backlinks live in `outl_actions::backlinks`**, not here. Both the
//! TUI and the mobile client compute them straight from the
//! `Workspace` so policy (self-refs, dedup) never drifts between
//! surfaces. The earlier parallel cache on this index was the bug
//! that hid self-references on the TUI panel while the mobile path
//! showed them.
//!
//! A full [`WorkspaceIndex::build`] reads and parses every page: cheap
//! for hundreds, ~0.8 s at 3,500. A caller that asks more than once
//! keeps a [`crate::index_cache::DiskIndexCache`], which revalidates by
//! file fingerprint and re-reads only what changed (issue #690). The
//! TUI calls `rebuild()` at startup and on a debounce after writes.

use crate::block_index::{BlockEntry, BlockIndex, BlockReference, IdentifiedNode};
use crate::parse::parse;
use crate::sidecar::{self, Sidecar};
use outl_core::id::NodeId;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// One entry in the index — the data we want to know about a page
/// without re-reading its file.
#[derive(Debug, Clone)]
pub struct PageEntry {
    /// Filesystem path, e.g. `pages/avelino.md`.
    pub path: PathBuf,
    /// Slug (filename without extension).
    pub slug: String,
    /// User-visible title (from `title::` property, or `slug` if unset).
    pub title: String,
    /// Optional decoration from the `icon::` property — usually a
    /// single emoji or short string the UI prepends to the title.
    /// `None` when the page has no `icon::` set.
    pub icon: Option<String>,
    /// Whether the file lives in `journals/`.
    pub is_journal: bool,
    /// `pinned:: true` page-level property. Surfaces that ship a
    /// sidebar (TUI, future Tauri) list pinned pages prominently so
    /// frequently-touched notes are a single click away.
    pub pinned: bool,
    /// `type::` page-level property, lowercased+trimmed. `None` when
    /// unset. Powers `pages_by_type` — the `@` mention autocomplete
    /// filters on `Some("person")` to surface only people pages.
    pub page_type: Option<String>,
    /// `alias::` page-level property — alternative names the page
    /// answers to (issue #302). Comma-separated on disk, trimmed,
    /// empties dropped; empty when unset. Each name resolves through
    /// [`WorkspaceIndex::by_title`] and matches beside the title in
    /// [`WorkspaceIndex::search_pages`].
    pub aliases: Vec<String>,
}

/// Full workspace index.
#[derive(Debug, Default, Clone)]
pub struct WorkspaceIndex {
    pages: HashMap<String, PageEntry>,
    title_to_slug: HashMap<String, String>,
    /// `alias::` names → slug. Kept separate from [`title_to_slug`] so
    /// an alias can never shadow a page's real title in
    /// [`by_title`](Self::by_title) — titles win, checked first.
    alias_to_slug: HashMap<String, String>,
    /// Block-level index — owns the `((blk-XXXXXX))` lookup machinery.
    /// Kept private so the public surface stays a single `WorkspaceIndex`.
    blocks: BlockIndex,
}

impl WorkspaceIndex {
    /// Walk `pages/` and `journals/` under `workspace_root`, parse every
    /// `.md`, and return the populated index. Files that fail to parse
    /// are skipped with no error — the index is best-effort.
    ///
    /// Block-level indexing runs in two passes (register every block
    /// first, then collect reverse references) so a page B citing a
    /// block of page A still wins an edge even when B is walked first.
    pub fn build(workspace_root: &Path) -> Self {
        let mut idx = WorkspaceIndex::default();
        // Buffer of (slug, parsed AST, sidecar). Populated alongside
        // the `pages` map; consumed below for the block-index pass 2.
        let mut parsed_pages: Vec<(String, crate::parse::ParsedPage, Option<Sidecar>)> =
            Vec::with_capacity(64);

        for (path, is_journal) in page_files(workspace_root) {
            let path = path.as_path();
            let Some(slug) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let Ok(text) = std::fs::read_to_string(path) else {
                continue;
            };
            let parsed = parse(&text);
            let entry = page_entry(path, slug, is_journal, &parsed);
            idx.title_to_slug
                .insert(entry.title.clone(), slug.to_string());
            for alias in &entry.aliases {
                idx.alias_to_slug.insert(alias.clone(), slug.to_string());
            }
            idx.pages.insert(slug.to_string(), entry);

            // Block-level indexing pass 1: register every block (id,
            // handle, text, subtree) without recording reverse refs
            // yet. Pass 2 below scans citations once all handles are
            // known.
            let cached_sidecar = read_sidecar_best_effort(path);
            if let Some(sc) = &cached_sidecar {
                idx.blocks
                    .collect_page_blocks(slug, path, &parsed.blocks, &sc.blocks);
            }

            parsed_pages.push((slug.to_string(), parsed, cached_sidecar));
        }

        // Pass 2 of block indexing: now that every handle is in
        // `handle_to_block`, scan each page's blocks for
        // `((blk-XXXXXX))` and record the reverse edges.
        for (slug, parsed, cached_sidecar) in &parsed_pages {
            if let Some(sc) = cached_sidecar {
                idx.blocks
                    .collect_page_refs(slug, &parsed.blocks, &sc.blocks);
            }
        }

        idx
    }

    /// Insert (or replace) a page entry and its `title → slug` alias.
    ///
    /// The building block of the **tree-derived** build path: a caller
    /// holding a `Workspace` reads page metadata straight off the page
    /// root's properties and hands the result here, instead of this
    /// module walking `pages/` and parsing every `.md` to recover the
    /// same four values. See `outl_actions::index::derive`.
    ///
    /// Replaces any previous alias for this slug so a renamed title
    /// can't leave a stale entry shadowing the new one — the same rule
    /// [`patch_page`](Self::patch_page) follows.
    pub fn insert_page(&mut self, entry: PageEntry) {
        let slug = entry.slug.clone();
        let title = entry.title.clone();
        let aliases = entry.aliases.clone();
        self.title_to_slug.retain(|_, s| s != &slug);
        self.alias_to_slug.retain(|_, s| s != &slug);
        self.pages.insert(slug.clone(), entry);
        self.title_to_slug.insert(title, slug.clone());
        for alias in aliases {
            self.alias_to_slug.insert(alias, slug.clone());
        }
    }

    /// Pass 1 of the tree-derived block build: register every block of
    /// a page. Forwards to
    /// [`BlockIndex::collect_page_blocks_from_tree`].
    pub fn collect_page_blocks_from_tree(
        &mut self,
        slug: &str,
        path: &Path,
        blocks: &[IdentifiedNode],
    ) {
        self.blocks
            .collect_page_blocks_from_tree(slug, path, blocks);
    }

    /// Pass 2 of the tree-derived block build: record reverse refs for
    /// every block already indexed. Forwards to
    /// [`BlockIndex::collect_refs_from_indexed`] — call once, after
    /// every page's blocks are in.
    pub fn collect_refs_from_indexed(&mut self) {
        self.blocks.collect_refs_from_indexed();
    }

    /// Look up a page by its slug.
    pub fn by_slug(&self, slug: &str) -> Option<&PageEntry> {
        self.pages.get(slug)
    }

    /// Look up a page by its `title::`, one of its `alias::` names, or
    /// the slug fallback. Match is case-sensitive — use
    /// `search_pages` for autocomplete.
    ///
    /// Titles win over aliases: a page's real `title::` is matched
    /// before any `alias::` name, so an alias can never steal a lookup
    /// from a page that owns the name as its title.
    pub fn by_title(&self, title: &str) -> Option<&PageEntry> {
        let slug = self
            .title_to_slug
            .get(title)
            .or_else(|| self.alias_to_slug.get(title))?;
        self.pages.get(slug)
    }

    /// Iterate every page entry in unspecified order.
    pub fn pages(&self) -> impl Iterator<Item = &PageEntry> {
        self.pages.values()
    }

    /// Number of pages indexed.
    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    /// Re-index a single page in place — replacement for the global
    /// scan when only one page changed.
    ///
    /// Refreshes the `PageEntry` metadata (title/icon/pinned) and
    /// rebuilds the block-level entries for this slug. `is_journal`
    /// is inferred from the parent directory of `path`
    /// (`journals/...` vs anything else).
    ///
    /// Roughly `O(blocks_in_this_page)` — orders of magnitude cheaper
    /// than `build`, which walks every `.md` in the workspace. Use
    /// this on every page save so the index stays fresh without
    /// paying for a full rescan.
    pub fn patch_page(&mut self, path: &Path, page: &crate::parse::ParsedPage) {
        // A one-page patch is not cached by anyone, so there is nobody
        // to hand the unread sidecar to.
        let _unread = self.patch_pages(&[(path, page)]);
    }

    /// [`patch_page`](Self::patch_page) for several pages at once, in
    /// the same two passes [`build`](Self::build) runs: every page's
    /// blocks are registered before any page's citations are read, so
    /// a changed page citing a block another changed page just gained
    /// records the edge whatever order the pages come in.
    ///
    /// Each slug is forgotten once, before any page is read back, so
    /// two files sharing a slug (`pages/2024-06-24.md` beside
    /// `journals/2024-06-24.md`) both land, the way a full build lands
    /// them: blocks and title rows from both, the entry from the last.
    /// A caller patching one of them must pass both.
    ///
    /// Citations held by pages **not** in `pages` are not re-read, so
    /// an unchanged page that cites a block which only now exists gains
    /// no reverse edge until that page changes or a full build runs.
    ///
    /// Returns the pages whose sidecar exists but could not be read for
    /// a reason that may pass (an I/O error: `EIO`, a permission blip, an
    /// iCloud placeholder not yet downloaded). Those are indexed without
    /// blocks, like a fresh build indexes them, and a caller that caches
    /// the result must read them again rather than trust it. A corrupt
    /// or too-new sidecar is not in the list: reading it again gives the
    /// same answer.
    pub fn patch_pages(&mut self, pages: &[(&Path, &crate::parse::ParsedPage)]) -> Vec<PathBuf> {
        let slug_of = |path: &Path| {
            path.file_stem()
                .and_then(|s| s.to_str())
                .map(str::to_string)
        };
        let slugs: std::collections::HashSet<String> =
            pages.iter().filter_map(|(path, _)| slug_of(path)).collect();
        // Forget what these slugs used to contribute: the title and
        // alias rows (a renamed title or a dropped alias must not keep
        // shadowing the new one for `by_title`) and every block.
        self.title_to_slug.retain(|_, s| !slugs.contains(s));
        self.alias_to_slug.retain(|_, s| !slugs.contains(s));
        for slug in &slugs {
            self.blocks.forget_page(slug);
        }

        let mut sidecars: Vec<(String, &crate::parse::ParsedPage, Sidecar)> =
            Vec::with_capacity(pages.len());
        let mut unread = Vec::new();
        for (path, page) in pages {
            let Some(slug) = slug_of(path) else {
                continue;
            };
            let is_journal = path
                .parent()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                == Some("journals");
            let entry = page_entry(path, &slug, is_journal, page);
            self.title_to_slug.insert(entry.title.clone(), slug.clone());
            for alias in &entry.aliases {
                self.alias_to_slug.insert(alias.clone(), slug.clone());
            }
            self.pages.insert(slug.clone(), entry);
            match sidecar::read(&sidecar::sidecar_path_for(path)) {
                Ok(sc) => {
                    self.blocks
                        .collect_page_blocks(&slug, path, &page.blocks, &sc.blocks);
                    sidecars.push((slug, page, sc));
                }
                Err(sidecar::SidecarError::Io(e)) if e.kind() != std::io::ErrorKind::NotFound => {
                    unread.push(path.to_path_buf());
                }
                Err(_) => {}
            }
        }
        for (slug, page, sc) in &sidecars {
            self.blocks
                .collect_page_refs(slug, &page.blocks, &sc.blocks);
        }
        unread
    }

    /// Drop a page from the index entirely. Use when a `.md` is
    /// deleted on disk. Removes the `PageEntry`, its title alias,
    /// and every block the page contributed to the block index.
    pub fn remove_page(&mut self, slug: &str) {
        self.pages.remove(slug);
        self.title_to_slug.retain(|_, s| s != slug);
        self.alias_to_slug.retain(|_, s| s != slug);
        self.blocks.forget_page(slug);
    }

    /// Resolve `((blk-XXXXXX))` to the indexed block, if known.
    ///
    /// `O(1)`. Returns `None` for handles that don't match any
    /// indexed block — orphan references are surfaced this way for
    /// the doctor pass to flag.
    pub fn resolve_block_ref(&self, handle: &str) -> Option<&BlockEntry> {
        self.blocks.resolve(handle)
    }

    /// Look up a block by its `NodeId`.
    pub fn block_by_id(&self, id: NodeId) -> Option<&BlockEntry> {
        self.blocks.get(id)
    }

    /// Blocks that cite `id` via `((blk-XXXXXX))`. May be empty.
    pub fn block_refs_to(&self, id: NodeId) -> &[BlockReference] {
        self.blocks.refs_to(id)
    }

    /// Iterate every indexed block in unspecified order. Used by
    /// callers that scan block text themselves; the `((` autocomplete
    /// goes through [`Self::search_block_text`].
    pub fn iter_blocks(&self) -> impl Iterator<Item = &BlockEntry> {
        self.blocks.iter_blocks()
    }

    /// Search indexed blocks: every word of `query` must appear in the
    /// block text, in any order, ignoring case.
    ///
    /// Powers the `((` autocomplete in any UI surface (TUI today,
    /// Tauri / mobile later). Returns up to `limit` `BlockEntry`s
    /// ranked by match tier (exact, prefix, contains, scattered), then
    /// match position, then text length.
    pub fn search_block_text(&self, query: &str, limit: usize) -> Vec<&BlockEntry> {
        self.blocks.search_text(query, limit)
    }

    /// Borrow the inner block-level index directly.
    ///
    /// Lets a consumer that already builds a `WorkspaceIndex` reuse the
    /// `BlockIndex` primitives (`iter_blocks`, `search_text`) through one
    /// value instead of the forwarding shims above — e.g. the desktop's
    /// `((` block-ref autocomplete, whose selection logic is unit-tested
    /// against a `BlockIndex` built in-memory.
    pub fn block_index(&self) -> &BlockIndex {
        &self.blocks
    }

    /// Find the block at `(slug, dfs_path)` in O(1).
    ///
    /// Backs `yr` / `/refer` / `/refer-embed` so the TUI doesn't
    /// scan `iter_blocks()` linearly per chord press.
    pub fn block_at_location(&self, slug: &str, path: &[usize]) -> Option<&BlockEntry> {
        self.blocks.at_location(slug, path)
    }

    /// Total indexed blocks. Tests and the future bench (#12) read
    /// this to sanity-check workspace coverage.
    pub fn block_count(&self) -> usize {
        self.blocks.block_count()
    }

    /// Pages matching `query`: every word must appear in the title, the
    /// slug or an alias, in any order, ignoring case.
    ///
    /// Ranked exact > prefix > contains > scattered, then by title.
    /// A blank query returns nothing.
    /// The matching and ranking are owned by [`crate::search`].
    pub fn search_pages(&self, query: &str, limit: usize) -> Vec<&PageEntry> {
        match crate::search::SearchQuery::new(query) {
            Some(q) => crate::search::rank_pages(self.pages.values(), &q, limit),
            None => Vec::new(),
        }
    }

    /// Pages whose `type::` property equals `t` (case-insensitive
    /// comparison; `t` is matched against the already lowercased
    /// `page_type` stored on each [`PageEntry`]).
    ///
    /// Powers the `@` mention autocomplete (with `t == "person"`).
    /// The catalog of accepted `type::` values is a UX decision the
    /// caller owns — this method just filters; no other normalization
    /// (no plural aliasing, no synonyms).
    pub fn pages_by_type<'a>(&'a self, t: &'a str) -> impl Iterator<Item = &'a PageEntry> + 'a {
        let needle = t.to_lowercase();
        self.pages
            .values()
            .filter(move |p| p.page_type.as_deref() == Some(needle.as_str()))
    }
}

/// Every page file under `workspace_root`, with whether it is a
/// journal: the `.md` files directly inside `pages/` and `journals/`,
/// dotfiles excluded. The one answer to "which files are pages" that
/// [`WorkspaceIndex::build`] and [`crate::index_cache`] both walk, so a
/// cache can never index a file a fresh build would skip.
pub(crate) fn page_files(workspace_root: &Path) -> Vec<(PathBuf, bool)> {
    let mut out = Vec::new();
    for (dir, is_journal) in [
        (workspace_root.join("pages"), false),
        (workspace_root.join("journals"), true),
    ] {
        if !dir.is_dir() {
            continue;
        }
        for entry in walkdir::WalkDir::new(&dir).max_depth(1) {
            let Ok(entry) = entry else {
                continue;
            };
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            if path.extension().and_then(|x| x.to_str()) != Some("md") {
                continue;
            }
            if path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with('.'))
            {
                continue;
            }
            out.push((path.to_path_buf(), is_journal));
        }
    }
    out
}

/// The page-level metadata a parsed `.md` carries, read the same way
/// by a full build and by a per-page patch.
fn page_entry(
    path: &Path,
    slug: &str,
    is_journal: bool,
    page: &crate::parse::ParsedPage,
) -> PageEntry {
    let prop = |key: &str| {
        page.properties
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.trim())
            .filter(|v| !v.is_empty())
    };
    PageEntry {
        path: path.to_path_buf(),
        slug: slug.to_string(),
        title: prop("title").map_or_else(|| slug.to_string(), str::to_string),
        icon: prop("icon").map(str::to_string),
        is_journal,
        pinned: page
            .properties
            .iter()
            .any(|(k, v)| k == "pinned" && is_truthy(v)),
        page_type: prop("type").map(str::to_lowercase),
        aliases: page
            .properties
            .iter()
            .find(|(k, _)| k == "alias")
            .map(|(_, v)| parse_alias_list(v))
            .unwrap_or_default(),
    }
}

/// Read the sidecar paired with `md_path`, swallowing I/O and parse
/// errors so the index build (a best-effort pass) cannot abort over a
/// single bad file.
fn read_sidecar_best_effort(md_path: &Path) -> Option<Sidecar> {
    let p = sidecar::sidecar_path_for(md_path);
    sidecar::read(&p).ok()
}

/// Loose truthy check for boolean-ish property values (`pinned::`,
/// `archived::`, etc). Accepts `true`, `yes`, `1`, `on` (case
/// insensitive). Empty string is treated as falsy so a stray
/// `pinned:: ` doesn't flip a page into the pinned list.
fn is_truthy(v: &str) -> bool {
    matches!(
        v.trim().to_ascii_lowercase().as_str(),
        "true" | "yes" | "1" | "on"
    )
}

/// Parse a comma-separated `alias::` page-property value into trimmed,
/// non-empty names — the same shape the template `params::` list uses.
///
/// An entry may be wrapped in `[[…]]` (`alias:: [[Fale, escute]], Ave`):
/// a comma inside the brackets belongs to the name, and the brackets are
/// not part of it. That is the only way to alias a title that has a
/// comma, and it is the form Logseq and Roam write their aliases in.
pub fn parse_alias_list(value: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = value;
    loop {
        let trimmed = rest.trim_start();
        let (entry, tail) = match trimmed.strip_prefix("[[").and_then(|inner| {
            let close = inner.find("]]")?;
            let after = inner[close + 2..].trim_start();
            // Bracketed only when the entry ends at the brackets.
            (after.is_empty() || after.starts_with(','))
                .then(|| (inner[..close].to_string(), after.strip_prefix(',')))
        }) {
            Some((name, tail)) => (name, tail),
            None => match trimmed.split_once(',') {
                Some((head, tail)) => (head.to_string(), Some(tail)),
                None => (trimmed.to_string(), None),
            },
        };
        let entry = entry.trim();
        if !entry.is_empty() {
            out.push(entry.to_string());
        }
        match tail {
            Some(t) => rest = t,
            None => return out,
        }
    }
}

// Integration-level tests for WorkspaceIndex live in
// `tests/workspace_index.rs`. They exercise only the public API surface
// so the same suite would catch a regression introduced by a UI client
// (TUI, future Tauri, mobile).

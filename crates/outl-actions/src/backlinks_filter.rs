//! The backlinks filter (#685): narrow a page's **direct** backlinks by the
//! pages they name and by words, for one device.
//!
//! A filter is a list of clauses that AND together. A clause is a facet
//! (`Page` or `Text`) and a polarity (`exclude`).
//!
//! ## What a clause looks at
//!
//! For one citing block ("a hit") the facts are:
//!
//! - **pages**: every page the block or anything in its stored subtree
//!   names with `[[ref]]` or `#tag` (the same page, whichever way it is
//!   spelled), plus the page the block **lives on**, which is how a
//!   journal day becomes a facet;
//! - **text**: the block's text and every subtree node's text, folded.
//!
//! The subtree is what the index stored: [`crate::SUBTREE_MAX_DEPTH`]
//! (4) levels. A mention or a word deeper than that is not seen. The CLI /
//! MCP index (`build_backlink_index`, from the workspace tree) has no
//! subtree at all. The TUI's from-disk index stores the same capped
//! subtrees the GUI's does, but the TUI never calls the filter
//! (`Capability::BacklinkFilter` is `Missing` there).
//!
//! ## One predicate (root invariant 14)
//!
//! `facet_present` is the only matcher. A clause holds iff
//! `facet_present(..) != exclude`, so every facet is negatable the moment
//! it exists and include and exclude can never both match, or both miss,
//! one hit. There is no `NotFoo` variant, and no second reading of the
//! facts: `ref_facts` is also what `backlink_facets` counts, so the
//! popover cannot offer a page the filter would not match.
//!
//! Values that can only match nothing are refused when they are built: a
//! blank text, a slug [`crate::page::is_valid_slug`] rejects. The one page
//! that would match **everything** (the page being viewed: every backlink
//! points at it) is refused at save time ([`BacklinkFilterError::CurrentPage`])
//! and skipped when applying.
//!
//! ## Identity of a page chip
//!
//! `page_id` is the page root's node id, so a chip survives a rename.
//! A merge trashes the source and makes its slug an alias of the target,
//! so a chip that only has the old slug resolves through the name table.
//! [`BacklinkFilter::relabel`] rewrites the slug and label a reply shows.
//!
//! ## Cost (root invariant 15)
//!
//! The page facts come from the keys the index already stored
//! ([`HitMentions`], refcount bumps under the lock); nothing is
//! tokenized here. The `Ref`/`Tag` key -> pages table is built once per
//! [`FilterScope`], and only when a page clause exists. An empty filter
//! returns before touching anything.
//!
//! The filter is view state of one device (see the `store` module), not an `Op`.

use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use outl_md::search::{fold, SearchQuery};
use serde::{Deserialize, Serialize};

use crate::alias_conflicts::PageClaims;
use crate::backlinks::Backlink;
use crate::backlinks_keys::{name_key_table, TargetKey};
use crate::outline::OutlineNode;
use crate::page::{is_valid_slug, PageMeta};

mod facets;
mod store;
#[cfg(test)]
mod tests;

pub use facets::{backlink_facets, BacklinkFacet};
pub use store::{backlink_filters_path, BacklinkFilterBook};

/// What a clause looks for in a citing block. Device-local view state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", try_from = "FacetWire")]
pub enum BacklinkFilterFacet {
    /// A page (or `#tag`, the same page) named in the cited block or its
    /// subtree, or the page the block lives on. `page_id` (the page root
    /// `NodeId`, when the page existed at save time) is the identity and
    /// survives a rename; `slug` is the fallback for a page that does not
    /// exist (yet) and is refreshed from `page_id` on every reply; `label`
    /// is display only, never compared.
    Page {
        /// Slug of the page (or of the name no page answers to yet).
        slug: String,
        /// Display text.
        label: String,
        /// The page root's node id, when the page was live at save time.
        page_id: Option<String>,
    },
    /// Words that must all appear somewhere in the cited block + subtree
    /// ([`SearchQuery::matches_any`]). Stored normalized: the query's
    /// phrase.
    Text {
        /// The normalized phrase.
        query: String,
    },
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum FacetWire {
    Page {
        slug: String,
        #[serde(default)]
        label: String,
        #[serde(default)]
        page_id: Option<String>,
    },
    Text {
        query: String,
    },
}

impl TryFrom<FacetWire> for BacklinkFilterFacet {
    type Error = BacklinkFilterError;

    fn try_from(wire: FacetWire) -> Result<Self, Self::Error> {
        match wire {
            FacetWire::Page {
                slug,
                label,
                page_id,
            } => Self::page(&slug, &label, page_id),
            FacetWire::Text { query } => Self::text(&query),
        }
    }
}

/// One facet and its polarity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BacklinkFilterClause {
    /// What it looks for.
    pub facet: BacklinkFilterFacet,
    /// `true`: keep the hits that do **not** have the facet.
    #[serde(default)]
    pub exclude: bool,
}

/// A page's backlinks filter. Clauses AND.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BacklinkFilter {
    /// The clauses, in the order the user added them.
    #[serde(default)]
    pub clauses: Vec<BacklinkFilterClause>,
}

/// User-facing sentences: they reach the desktop's status line verbatim.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BacklinkFilterError {
    /// A text facet with no words.
    #[error("A text filter needs at least one word.")]
    EmptyText,
    /// A slug no page can carry.
    #[error("That isn't a page name outl can filter by.")]
    InvalidPage,
    /// A clause naming the page being viewed.
    #[error("Every backlink here already points at this page, so it can't narrow them. Pick another page.")]
    CurrentPage,
}

impl BacklinkFilterFacet {
    /// A page facet. Refuses a slug [`is_valid_slug`] rejects (empty,
    /// untrimmed, `/`, `..`, control chars): a key no hit can hold, whose
    /// include matches nothing and whose exclude hides nothing. A blank
    /// `label` becomes the slug; `page_id` is kept as given.
    pub fn page(
        slug: &str,
        label: &str,
        page_id: Option<String>,
    ) -> Result<Self, BacklinkFilterError> {
        if !is_valid_slug(slug) {
            return Err(BacklinkFilterError::InvalidPage);
        }
        let label = if label.trim().is_empty() { slug } else { label };
        Ok(Self::Page {
            slug: slug.to_string(),
            label: label.to_string(),
            page_id,
        })
    }

    /// A text facet; stores the query's normalized phrase. A blank query
    /// is [`BacklinkFilterError::EmptyText`].
    pub fn text(raw: &str) -> Result<Self, BacklinkFilterError> {
        let q = SearchQuery::new(raw).ok_or(BacklinkFilterError::EmptyText)?;
        Ok(Self::Text {
            query: q.phrase().to_string(),
        })
    }

    /// Whether `self` and `other` look for the same thing (labels and
    /// polarity ignored). Pages: the page id when both have one, else the
    /// slug.
    fn same_target(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Self::Page {
                    slug: a,
                    page_id: ia,
                    ..
                },
                Self::Page {
                    slug: b,
                    page_id: ib,
                    ..
                },
            ) => match (ia, ib) {
                (Some(x), Some(y)) => x == y,
                _ => a == b,
            },
            (Self::Text { query: a }, Self::Text { query: b }) => a == b,
            _ => false,
        }
    }
}

/// Whether a page clause names `page`, by id or by slug.
fn names_page(clause: &BacklinkFilterClause, page: &PageMeta) -> bool {
    match &clause.facet {
        BacklinkFilterFacet::Page { slug, page_id, .. } => {
            *slug == page.slug || page_id.as_deref() == Some(page.id.as_str())
        }
        BacklinkFilterFacet::Text { .. } => false,
    }
}

impl BacklinkFilter {
    /// No clause at all.
    pub fn is_empty(&self) -> bool {
        self.clauses.is_empty()
    }

    /// Whether any clause names a page (the only kind that needs the index's
    /// stored keys and the name table).
    pub fn has_page_clause(&self) -> bool {
        self.clauses
            .iter()
            .any(|c| matches!(c.facet, BacklinkFilterFacet::Page { .. }))
    }

    /// One clause per target: a later clause on the same target replaces
    /// the earlier one **in place**. Labels are ignored.
    pub fn normalized(self) -> Self {
        let mut clauses: Vec<BacklinkFilterClause> = Vec::with_capacity(self.clauses.len());
        for clause in self.clauses {
            match clauses
                .iter()
                .position(|c| c.facet.same_target(&clause.facet))
            {
                Some(i) => clauses[i] = clause,
                None => clauses.push(clause),
            }
        }
        Self { clauses }
    }

    /// Save-time only: fill `page_id` for page clauses without one whose
    /// slug is a live page in `metas` (exact slug).
    pub fn resolve_page_ids(&mut self, metas: &[PageMeta]) {
        let wants = |c: &BacklinkFilterClause| {
            matches!(&c.facet, BacklinkFilterFacet::Page { page_id: None, .. })
        };
        if !self.clauses.iter().any(wants) {
            return;
        }
        let by_slug: HashMap<&str, &str> = metas
            .iter()
            .map(|m| (m.slug.as_str(), m.id.as_str()))
            .collect();
        for clause in &mut self.clauses {
            if let BacklinkFilterFacet::Page { slug, page_id, .. } = &mut clause.facet {
                if page_id.is_none() {
                    *page_id = by_slug.get(slug.as_str()).map(|id| (*id).to_string());
                }
            }
        }
    }

    /// `Err(CurrentPage)` when a page clause names `current`, by id or by
    /// slug.
    pub fn refuse_current_page(&self, current: &PageMeta) -> Result<(), BacklinkFilterError> {
        if self.clauses.iter().any(|c| names_page(c, current)) {
            Err(BacklinkFilterError::CurrentPage)
        } else {
            Ok(())
        }
    }

    /// Reply-time, after [`Self::relabel`]: drop the clauses that now resolve
    /// to `current` (a merge or an alias made a stored chip name the page
    /// being viewed). `compile` already ignores them, so the reply stops
    /// showing a chip that does nothing and the client stops echoing one
    /// that [`Self::refuse_current_page`] would refuse on every later save.
    pub fn drop_current_page(&mut self, current: &PageMeta) {
        self.clauses.retain(|c| !names_page(c, current));
    }

    /// Reply-time: each page clause's `slug` / `label` becomes the current
    /// slug / title of the page `page_id` names (a rename), else of the page
    /// the stored slug resolves to through the scope's name table (a merge).
    /// A name nothing answers to keeps both.
    pub fn relabel(&mut self, scope: &FilterScope<'_>) {
        if !self.has_page_clause() {
            return;
        }
        let names = scope.names();
        for clause in &mut self.clauses {
            let BacklinkFilterFacet::Page {
                slug,
                label,
                page_id,
            } = &mut clause.facet
            else {
                continue;
            };
            let meta = page_id
                .as_deref()
                .and_then(|id| names.by_id.get(id))
                .map(|&i| names.pages[i as usize])
                .or_else(|| names.page_for_slug(slug));
            if let Some(meta) = meta {
                slug.clone_from(&meta.slug);
                label.clone_from(&meta.title);
                // The chip's identity follows its page: a stale id would
                // keep `same_target` from matching the live page's clause.
                *page_id = Some(meta.id.clone());
            }
        }
    }
}

/// What the filter needs from the index, taken **under its lock at
/// refcount cost**: per direct hit, the stored keys of the hit and of every
/// node of its stored subtree (each an `Arc<[TargetKey]>` clone), plus the
/// index's claims. Opaque: `TargetKey` stays `pub(crate)`.
/// Built by `BacklinkIndex::hit_mentions`.
pub struct HitMentions {
    pub(crate) claims: Arc<PageClaims>,
    pub(crate) by_hit: HashMap<String, Vec<Arc<[TargetKey]>>>,
}

/// The pages of one reply, as the name table sees them.
struct Names<'m> {
    pages: Vec<&'m PageMeta>,
    table: HashMap<TargetKey, Vec<u32>>,
    by_slug: HashMap<&'m str, u32>,
    by_id: HashMap<&'m str, u32>,
}

impl<'m> Names<'m> {
    fn build(metas: &'m [PageMeta], claims: &PageClaims) -> Self {
        let pages: Vec<&PageMeta> = metas.iter().collect();
        let table = name_key_table(&pages, claims);
        let mut by_slug = HashMap::with_capacity(pages.len());
        let mut by_id = HashMap::with_capacity(pages.len());
        for (meta, i) in pages.iter().zip(0u32..) {
            by_slug.entry(meta.slug.as_str()).or_insert(i);
            by_id.entry(meta.id.as_str()).or_insert(i);
        }
        Self {
            pages,
            table,
            by_slug,
            by_id,
        }
    }

    /// The pages a `Ref` / `Tag` key reaches; empty for any other key.
    fn resolve(&self, key: &TargetKey) -> impl Iterator<Item = &'m PageMeta> + '_ {
        self.table
            .get(key)
            .into_iter()
            .flatten()
            .map(|&i| self.pages[i as usize])
    }

    /// The live page a stored slug points at: the page with that exact
    /// slug, else the first page answering to it as a `#tag` (a merge
    /// source's slug is an alias of its target).
    fn page_for_slug(&self, slug: &str) -> Option<&'m PageMeta> {
        if let Some(&i) = self.by_slug.get(slug) {
            return Some(self.pages[i as usize]);
        }
        self.resolve(&TargetKey::Tag(slug.to_string())).next()
    }
}

/// One reply's view of the names: `metas` plus, built **at most once and only
/// on first need**, the key -> pages table and the slug / id maps. Shared by
/// `relabel`, `apply_backlink_filter` and `backlink_facets`, so one reply
/// builds one table.
pub struct FilterScope<'m> {
    metas: &'m [PageMeta],
    mentions: Option<HitMentions>,
    names: OnceCell<Names<'m>>,
}

impl<'m> FilterScope<'m> {
    /// `mentions` is `None` when the filter has no page clause (nothing
    /// gathered it).
    pub fn new(metas: &'m [PageMeta], mentions: Option<HitMentions>) -> Self {
        Self {
            metas,
            mentions,
            names: OnceCell::new(),
        }
    }

    fn names(&self) -> &Names<'m> {
        self.names.get_or_init(|| match &self.mentions {
            Some(m) => Names::build(self.metas, &m.claims),
            None => Names::build(self.metas, &PageClaims::from_metas(self.metas)),
        })
    }
}

/// What one direct hit offers to a filter. Built by [`ref_facts`], the one
/// owner of "which facets does a ref have", used by [`apply_backlink_filter`]
/// and `backlink_facets`.
pub(crate) struct RefFacts {
    /// slug -> fallback label for every page the hit's stored keys (block +
    /// subtree) name, `Ref` / `Tag` only, resolved through the scope's name
    /// table (unresolved: the slugified spelling), plus the host page.
    pub(crate) pages: HashMap<String, String>,
    /// [`fold`]ed text of the cited block and every subtree node. Empty
    /// unless a text clause exists.
    pub(crate) folded: Vec<String>,
}

pub(crate) fn ref_facts(
    hit: &Backlink,
    subtree: &[OutlineNode],
    scope: &FilterScope<'_>,
    want_pages: bool,
    want_text: bool,
) -> RefFacts {
    let mut pages = HashMap::new();
    if want_pages {
        if let Some(host) = &hit.source_page {
            pages.insert(host.slug.clone(), host.title.clone());
        }
        let names = scope.names();
        let stored = scope
            .mentions
            .as_ref()
            .and_then(|m| m.by_hit.get(&hit.block_id));
        for key in stored.into_iter().flatten().flat_map(|keys| keys.iter()) {
            let spelling = match key {
                TargetKey::Ref(s) | TargetKey::Tag(s) => s,
                _ => continue,
            };
            // `compile` resolves a stored slug through `Tag`, so an
            // unresolved `Ref` spelling is read the same way (`[[AL]]` ->
            // `Tag("al")` -> the alias page), never as a bare slug.
            let slug = match key {
                TargetKey::Ref(s) => outl_md::slug::slugify(s),
                _ => spelling.clone(),
            };
            let mut metas: Vec<&PageMeta> = names.resolve(key).collect();
            if metas.is_empty() {
                metas.extend(names.resolve(&TargetKey::Tag(slug.clone())));
            }
            if metas.is_empty() {
                if is_valid_slug(&slug) {
                    pages.entry(slug).or_insert_with(|| spelling.clone());
                }
                continue;
            }
            for meta in metas {
                pages
                    .entry(meta.slug.clone())
                    .or_insert_with(|| meta.title.clone());
            }
        }
    }
    let mut folded = Vec::new();
    if want_text {
        folded.push(fold(&hit.source_block.text).into_owned());
        push_folded(subtree, &mut folded);
    }
    RefFacts { pages, folded }
}

fn push_folded(nodes: &[OutlineNode], out: &mut Vec<String>) {
    for node in nodes {
        out.push(fold(&node.text).into_owned());
        push_folded(&node.children, out);
    }
}

/// A facet ready to be asked about many hits.
enum CompiledFacet {
    /// Present when any of these slugs is among the hit's pages.
    Page(HashSet<String>),
    Text(SearchQuery),
}

struct CompiledClause {
    facet: CompiledFacet,
    exclude: bool,
}

/// THE predicate (invariant 14): does the hit have the facet?
fn facet_present(facet: &CompiledFacet, facts: &RefFacts) -> bool {
    match facet {
        CompiledFacet::Page(targets) => targets.iter().any(|s| facts.pages.contains_key(s)),
        CompiledFacet::Text(q) => q.matches_any(&facts.folded),
    }
}

/// A clause holds iff the facet's presence differs from `exclude`.
fn clause_holds(clause: &CompiledClause, facts: &RefFacts) -> bool {
    facet_present(&clause.facet, facts) != clause.exclude
}

/// Compile once per apply. A clause naming `current` is dropped: an
/// include would always hold and an exclude would empty the section.
fn compile(
    filter: &BacklinkFilter,
    scope: &FilterScope<'_>,
    current: &PageMeta,
) -> Vec<CompiledClause> {
    let mut out = Vec::with_capacity(filter.clauses.len());
    for clause in &filter.clauses {
        let facet = match &clause.facet {
            BacklinkFilterFacet::Text { query } => {
                let q = SearchQuery::new(query)
                    .expect("BacklinkFilterFacet::text refuses a blank query");
                CompiledFacet::Text(q)
            }
            BacklinkFilterFacet::Page { slug, page_id, .. } => {
                let names = scope.names();
                let by_id = page_id
                    .as_deref()
                    .and_then(|id| names.by_id.get(id))
                    .map(|&i| names.pages[i as usize]);
                let targets: HashSet<String> = match by_id {
                    Some(meta) => HashSet::from([meta.slug.clone()]),
                    None => {
                        let resolved: HashSet<String> = names
                            .resolve(&TargetKey::Tag(slug.clone()))
                            .map(|m| m.slug.clone())
                            .collect();
                        if resolved.is_empty() {
                            HashSet::from([slug.clone()])
                        } else {
                            resolved
                        }
                    }
                };
                if targets.contains(&current.slug) {
                    continue;
                }
                CompiledFacet::Page(targets)
            }
        };
        out.push(CompiledClause {
            facet,
            exclude: clause.exclude,
        });
    }
    out
}

/// Narrow `hits` (the **direct** backlinks of `current`, shallow, before
/// sort and budget) to the ones every clause holds for. An empty filter
/// returns at once and touches nothing; a text-only filter builds no name
/// table.
pub fn apply_backlink_filter<'s>(
    filter: &BacklinkFilter,
    scope: &FilterScope<'_>,
    current: &PageMeta,
    hits: &mut Vec<Backlink>,
    subtree_of: impl Fn(&str) -> Option<&'s [OutlineNode]>,
) {
    if filter.is_empty() {
        return;
    }
    let clauses = compile(filter, scope, current);
    if clauses.is_empty() {
        return;
    }
    let want_pages = clauses
        .iter()
        .any(|c| matches!(c.facet, CompiledFacet::Page(_)));
    let want_text = clauses
        .iter()
        .any(|c| matches!(c.facet, CompiledFacet::Text(_)));
    hits.retain(|hit| {
        let subtree = subtree_of(&hit.block_id).unwrap_or(&[]);
        let facts = ref_facts(hit, subtree, scope, want_pages, want_text);
        clauses.iter().all(|c| clause_holds(c, &facts))
    });
}

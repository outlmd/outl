//! Unlinked references: blocks that name a page in plain text, with no
//! `[[ ]]` and no `#`.
//!
//! A read-only derivation over block text, owned by
//! [`crate::backlinks_index::BacklinkIndex`] and switched on only by the
//! `_with_unlinked` builders, so a client that shows no such list pays
//! nothing. Each block is scanned once and its hits are cached; block
//! texts are kept so a title or alias change re-scans memory instead of
//! re-reading every `.md`.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::PathBuf;

use serde::Serialize;

use crate::alias_conflicts::PageClaims;
use crate::backlinks::Backlink;
use crate::backlinks_crumbs::BacklinkCrumb;
use crate::outline::OutlineNode;
use crate::page::PageMeta;
use crate::todo::TodoState;

mod link;
mod matcher;

pub use link::{link_unlinked_mention, rewrite_unlinked_mention};
use matcher::{Matcher, Owner};

#[cfg(test)]
mod tests;

/// Page property that, set to `false`, hides the page's unlinked
/// references.
pub const UNLINKED_REFERENCES_KEY: &str = "unlinked-references";

/// One block that names a page without linking it.
#[derive(Debug, Clone, Serialize)]
pub struct UnlinkedRef {
    /// The source block, in the same shape a linked reference has.
    #[serde(flatten)]
    pub backlink: Backlink,
    /// The mention as written in the block.
    pub matched: String,
}

/// What the index keeps of one block.
#[derive(Debug, Clone)]
pub(crate) struct BlockRecord {
    pub(crate) id: String,
    /// Body without the task marker.
    pub(crate) body: String,
    pub(crate) todo: Option<TodoState>,
    pub(crate) collapsed: bool,
    pub(crate) properties: Vec<(String, String)>,
    /// DFS path inside the page.
    pub(crate) path: Vec<usize>,
}

#[derive(Debug, Clone)]
struct PageRecord {
    meta: PageMeta,
    source_path: PathBuf,
    /// In DFS order.
    blocks: Vec<BlockRecord>,
}

/// Source slug -> block position in that page -> the matched range.
type Hits = HashMap<String, HashMap<usize, Range<usize>>>;

/// The cached matches of every block against every page name.
#[derive(Debug, Clone, Default)]
pub(crate) struct UnlinkedIndex {
    pages: HashMap<String, PageRecord>,
    matcher: Matcher,
    /// Target slug -> where it is mentioned.
    hits: HashMap<String, Hits>,
    /// Source slug -> targets it has hits under, for cheap removal.
    targets_of: HashMap<String, HashSet<String>>,
    pub(crate) automaton_builds: usize,
    pub(crate) blocks_scanned: usize,
}

impl UnlinkedIndex {
    /// Store a page without scanning it; follow with [`Self::rebuild`].
    pub(crate) fn insert_page(
        &mut self,
        meta: &PageMeta,
        source_path: PathBuf,
        blocks: Vec<BlockRecord>,
    ) {
        let record = PageRecord {
            meta: meta.clone(),
            source_path,
            blocks,
        };
        self.pages.insert(meta.slug.clone(), record);
    }

    /// Replace one page and re-scan only what that change can affect.
    pub(crate) fn replace_page(
        &mut self,
        meta: &PageMeta,
        source_path: PathBuf,
        blocks: Vec<BlockRecord>,
        claims: &PageClaims,
    ) {
        let renamed = self
            .pages
            .get(&meta.slug)
            .is_none_or(|old| old.meta.title != meta.title || old.meta.aliases != meta.aliases);
        self.insert_page(meta, source_path, blocks);
        if renamed {
            self.rebuild(claims);
        } else {
            self.forget_hits_from(&meta.slug);
            self.scan_page(&meta.slug);
        }
    }

    /// Drop a deleted page, or the old slug of a renamed one.
    pub(crate) fn remove_page(&mut self, slug: &str, claims: &PageClaims) {
        if self.pages.remove(slug).is_some() {
            self.rebuild(claims);
        }
    }

    /// Rebuild the automaton and re-scan every retained block. A new name
    /// can shadow another page's alias, so all aliases are re-judged.
    pub(crate) fn rebuild(&mut self, claims: &PageClaims) {
        let mut slugs: Vec<String> = self.pages.keys().cloned().collect();
        slugs.sort_unstable();
        self.matcher = Matcher::new(slugs.iter().flat_map(|slug| {
            let meta = &self.pages[slug].meta;
            let owner = |name: &String, is_alias| Owner {
                slug: slug.clone(),
                name: name.clone(),
                is_alias,
            };
            std::iter::once(owner(&meta.title, false))
                .chain(claims.live_aliases(meta).map(move |a| owner(a, true)))
        }));
        self.automaton_builds += 1;
        self.hits.clear();
        self.targets_of.clear();
        for slug in slugs {
            self.scan_page(&slug);
        }
    }

    fn forget_hits_from(&mut self, source: &str) {
        for target in self.targets_of.remove(source).unwrap_or_default() {
            if let Some(hits) = self.hits.get_mut(&target) {
                hits.remove(source);
            }
        }
    }

    fn scan_page(&mut self, source: &str) {
        let Some(page) = self.pages.get(source) else {
            return;
        };
        for (position, block) in page.blocks.iter().enumerate() {
            self.blocks_scanned += 1;
            for mention in self.matcher.mentions(&block.body) {
                for owner in self.matcher.owners(&mention) {
                    self.hits
                        .entry(owner.slug.clone())
                        .or_default()
                        .entry(source.to_string())
                        .or_default()
                        .entry(position)
                        .or_insert_with(|| mention.range.clone());
                    self.targets_of
                        .entry(source.to_string())
                        .or_default()
                        .insert(owner.slug.clone());
                }
            }
        }
    }

    /// The cached hits for `target`, skipping its own blocks and the ids
    /// in `linked`. Ordered by block path, like the linked list.
    pub(crate) fn lookup(&self, target: &str, linked: &HashSet<String>) -> Vec<UnlinkedRef> {
        let Some(hits) = self.hits.get(target) else {
            return Vec::new();
        };
        let mut found: Vec<(&PageRecord, usize, &Range<usize>)> = hits
            .iter()
            .filter(|(source, _)| source.as_str() != target)
            .filter_map(|(source, blocks)| Some((self.pages.get(source)?, blocks)))
            .flat_map(|(page, blocks)| blocks.iter().map(move |(at, range)| (page, *at, range)))
            .filter(|(page, at, _)| !linked.contains(&page.blocks[*at].id))
            .collect();
        found.sort_by(|a, b| {
            (&a.0.blocks[a.1].path, &a.0.meta.slug).cmp(&(&b.0.blocks[b.1].path, &b.0.meta.slug))
        });
        found
            .into_iter()
            .map(|(page, at, range)| row(page, at, range))
            .collect()
    }
}

fn row(page: &PageRecord, at: usize, range: &Range<usize>) -> UnlinkedRef {
    let block = &page.blocks[at];
    let (tokens, table) = OutlineNode::rendered(&block.body);
    // Blocks are in DFS order, so each ancestor is the closest earlier
    // block on a prefix of this path.
    let mut ancestors: Vec<BacklinkCrumb> = Vec::new();
    let mut depth = block.path.len();
    for above in page.blocks[..at].iter().rev() {
        if above.path.len() < depth {
            depth = above.path.len();
            ancestors.push(BacklinkCrumb {
                id: above.id.clone(),
                text: above.body.clone(),
                tokens: outl_md::tokenize_owned(&above.body),
            });
        }
    }
    ancestors.reverse();
    UnlinkedRef {
        matched: block.body[range.clone()].to_string(),
        backlink: Backlink {
            block_id: block.id.clone(),
            block_text: block.body.clone(),
            todo: block.todo,
            source_page: Some(page.meta.clone()),
            source_block: OutlineNode {
                property_tokens: Default::default(),
                id: block.id.clone(),
                text: block.body.clone(),
                todo: block.todo,
                collapsed: block.collapsed,
                properties: block.properties.clone(),
                tokens,
                table,
                children: Vec::new(),
            },
            source_block_path: block.path.clone(),
            ancestors,
            source_path: Some(page.source_path.clone()),
        },
    }
}

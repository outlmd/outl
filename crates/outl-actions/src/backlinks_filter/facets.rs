//! The popover's candidates: which pages could a filter name, and how many
//! of the (unfiltered) direct hits each one would keep.
//!
//! Counted from [`ref_facts`], the same reading `apply_backlink_filter`
//! evaluates clauses against, so an include clause built from a facet keeps
//! exactly `count` hits (`facets_and_filter_agree`). Only the popover asks
//! (root invariant 15): nothing in the reply path calls this.

use std::collections::HashMap;

use serde::Serialize;

use super::{ref_facts, FilterScope};
use crate::backlinks::Backlink;
use crate::outline::OutlineNode;
use crate::page::{PageKind, PageMeta};

/// One popover candidate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BacklinkFacet {
    /// The page's slug (or the slugified spelling of a name no page has yet).
    pub slug: String,
    /// The live page's id, or `None` for a name no page answers to yet.
    pub page_id: Option<String>,
    /// Page title when the page exists; else the spelling as written (a
    /// tag: its slug).
    pub label: String,
    /// Whether the page is a journal day.
    pub is_journal: bool,
    /// Direct hits (unfiltered) whose facts contain this page. Each hit
    /// counts once.
    pub count: usize,
}

/// Candidates over the **unfiltered** direct `hits`: every page a hit's
/// block or subtree names, plus each hit's host page. `current` is never a
/// candidate. Sorted by `count` desc, then `label` (case-folded) asc, then
/// `slug` asc.
pub fn backlink_facets<'s>(
    scope: &FilterScope<'_>,
    current: &PageMeta,
    hits: &[Backlink],
    subtree_of: impl Fn(&str) -> Option<&'s [OutlineNode]>,
) -> Vec<BacklinkFacet> {
    let mut counts: HashMap<String, (String, usize)> = HashMap::new();
    for hit in hits {
        let subtree = subtree_of(&hit.block_id).unwrap_or(&[]);
        let facts = ref_facts(hit, subtree, scope, true, false);
        for (slug, label) in facts.pages {
            if slug == current.slug {
                continue;
            }
            counts.entry(slug).or_insert((label, 0)).1 += 1;
        }
    }
    let names = scope.names();
    let mut out: Vec<BacklinkFacet> = counts
        .into_iter()
        .map(|(slug, (fallback, count))| {
            let meta = names
                .by_slug
                .get(slug.as_str())
                .map(|&i| names.pages[i as usize]);
            BacklinkFacet {
                page_id: meta.map(|m| m.id.clone()),
                label: meta.map_or(fallback, |m| m.title.clone()),
                is_journal: meta.is_some_and(|m| m.kind == PageKind::Journal),
                slug,
                count,
            }
        })
        .collect();
    out.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then_with(|| a.label.to_lowercase().cmp(&b.label.to_lowercase()))
            .then_with(|| a.slug.cmp(&b.slug))
    });
    out
}

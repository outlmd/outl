//! Which journal days belong in a continuous journal, read from the tree.
//!
//! The single owner of "does this day have anything written on it" for
//! the stream. Everything here takes `&Workspace` and nothing else, so
//! the type itself rules out a disk read, and nothing here applies an
//! op: loading a day into the stream never creates, revives or templates
//! a page.
//!
//! **One pass.** `children_index_unordered` is a single `iter_nodes`
//! scan, and the walk below it is `O(nodes)` rather than the
//! `O(nodes × depth)` of `children_index_of`. Sibling order is not
//! needed to answer "is any block written", so the unordered twin is the
//! honest tool.
//!
//! **Lazy text.** The walk stops at the first non-blank block of each
//! day and only ever reads text under a journal root, so a lazily booted
//! workspace materialises journal text and nothing else.
//!
//! **Template-only days count.** A journal that holds nothing but the
//! journal template has written blocks, so it is "with content" here.
//! That is the v1 limit the stream shares with the mobile week strip;
//! `spine_with_template_only_days` pins it.

use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::NaiveDate;
use outl_core::id::NodeId;
use outl_core::property::PropValue;
use outl_core::workspace::Workspace;

use crate::dates::{date_from_slug, journal_slug};
use crate::page::{canonical_root_for_slug, PageKind, KIND_KEY, SLUG_KEY};
use crate::scan_count::note_node_scan;
use crate::tree::{children_index_unordered, ChildrenIndex};

/// Most days one stream batch may ask for.
pub const STREAM_BATCH_MAX: usize = 31;

/// Most rows a stream preview projects per day.
pub const PREVIEW_MAX_ROWS: usize = 200;

/// Which way to step from a day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    /// Toward the past.
    Older,
    /// Toward `upto`.
    Newer,
}

/// The one definition of "this block has something written": its text
/// is not blank once trimmed. Same predicate as the mobile week strip's
/// `days_with_content`.
fn is_written(workspace: &Workspace, block: NodeId) -> bool {
    workspace
        .block_text(block)
        .is_some_and(|text| !text.trim().is_empty())
}

/// Whether any block below `page` holds written text.
///
/// Depth-first, stops at the first hit. The page root's own text is not
/// a block: an in-app page keeps its typed name there.
pub(crate) fn has_written_block(
    workspace: &Workspace,
    index: &ChildrenIndex,
    page: NodeId,
) -> bool {
    let mut stack: Vec<NodeId> = index.get(&page).cloned().unwrap_or_default();
    let mut seen: HashSet<NodeId> = HashSet::new();
    while let Some(node) = stack.pop() {
        if !seen.insert(node) {
            continue;
        }
        if is_written(workspace, node) {
            return true;
        }
        if let Some(kids) = index.get(&node) {
            stack.extend_from_slice(kids);
        }
    }
    false
}

/// Journal days with written content whose date satisfies `keep`,
/// ascending. One tree pass, regardless of how many days.
fn days_with_content(
    workspace: &Workspace,
    keep: impl Fn(NaiveDate) -> bool,
) -> Vec<(NaiveDate, String)> {
    note_node_scan();
    let index = children_index_unordered(workspace);
    let mut roots: BTreeMap<String, (NaiveDate, Vec<NodeId>)> = BTreeMap::new();
    for &id in index.get(&NodeId::root()).map(Vec::as_slice).unwrap_or(&[]) {
        let tree = workspace.tree();
        let Some(PropValue::Text(slug)) = tree.property(id, SLUG_KEY) else {
            continue;
        };
        if PageKind::parse(tree.property(id, KIND_KEY)) != PageKind::Journal {
            continue;
        }
        // `journal_slug` round-trip rejects `2026-1-5`: ISO order is the
        // only order a string sort agrees with a date sort on.
        let Some(date) = date_from_slug(slug).filter(|d| journal_slug(*d) == *slug) else {
            continue;
        };
        if keep(date) {
            roots
                .entry(slug.clone())
                .or_insert_with(|| (date, Vec::new()))
                .1
                .push(id);
        }
    }
    roots
        .into_iter()
        .filter_map(|(slug, (date, candidates))| {
            let root = canonical_root_for_slug(&slug, candidates)?;
            has_written_block(workspace, &index, root).then_some((date, slug))
        })
        .collect()
}

/// Journals with content strictly before `before`, newest first.
///
/// Read-only: creates nothing, revives nothing, applies no template.
pub fn journal_spine(workspace: &Workspace, before: NaiveDate) -> Vec<String> {
    let mut days = days_with_content(workspace, |d| d < before);
    days.reverse();
    days.into_iter().map(|(_, slug)| slug).collect()
}

/// Journals with content between `from` and `to` inclusive, ascending.
pub fn journal_days_with_content_in(
    workspace: &Workspace,
    from: NaiveDate,
    to: NaiveDate,
) -> Vec<String> {
    days_with_content(workspace, |d| d >= from && d <= to)
        .into_iter()
        .map(|(_, slug)| slug)
        .collect()
}

/// The nearest day with content on either side of `date`, never later
/// than `upto`.
///
/// `upto` (the anchor, today) is always reachable going [`Dir::Newer`],
/// written or not: it is always drawn, and a reader who walked off it
/// must be able to walk back. At or past `upto` there is nothing newer,
/// and that is answered without the scan.
pub fn journal_neighbour(
    workspace: &Workspace,
    date: NaiveDate,
    dir: Dir,
    upto: NaiveDate,
) -> Option<NaiveDate> {
    if dir == Dir::Newer && date >= upto {
        return None;
    }
    let days = days_with_content(workspace, |d| d <= upto);
    match dir {
        Dir::Older => days.iter().rev().map(|(d, _)| *d).find(|d| *d < date),
        Dir::Newer => days
            .iter()
            .map(|(d, _)| *d)
            .find(|d| *d > date)
            .or(Some(upto)),
    }
}

/// Resolve each of `slugs` to its canonical page root in **one** scan of
/// the root's children, with the same tie-break as `find_by_slug`.
/// A slug with no page is absent from the map.
pub fn journal_roots(workspace: &Workspace, slugs: &[String]) -> HashMap<String, NodeId> {
    let wanted: HashSet<&str> = slugs.iter().map(String::as_str).collect();
    let mut candidates: HashMap<&str, Vec<NodeId>> = HashMap::new();
    note_node_scan();
    let tree = workspace.tree();
    for (id, parent, _) in tree.iter_nodes() {
        if parent != NodeId::root() {
            continue;
        }
        if let Some(PropValue::Text(slug)) = tree.property(id, SLUG_KEY) {
            if let Some(&hit) = wanted.get(slug.as_str()) {
                candidates.entry(hit).or_default().push(id);
            }
        }
    }
    candidates
        .into_iter()
        .filter_map(|(slug, ids)| Some((slug.to_string(), canonical_root_for_slug(slug, ids)?)))
        .collect()
}

#[cfg(test)]
mod tests;

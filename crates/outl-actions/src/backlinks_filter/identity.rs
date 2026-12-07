//! Identity of a page chip: the save-time and reply-time rewrites of a
//! [`BacklinkFilter`] that depend on which pages exist, and the three-way
//! merge a client edit goes through before it reaches the op log.
//!
//! Split out of the parent module to keep it under the size ratchet; the
//! behaviour is unchanged.

use super::{
    BacklinkFilter, BacklinkFilterClause, BacklinkFilterError, BacklinkFilterFacet, FilterScope,
    Names, PageMeta,
};
use std::collections::HashMap;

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
            relabel_clause(clause, names);
        }
    }
}

/// One clause of [`BacklinkFilter::relabel`]. Text clauses pass through.
fn relabel_clause(clause: &mut BacklinkFilterClause, names: &Names<'_>) {
    let BacklinkFilterFacet::Page {
        slug,
        label,
        page_id,
    } = &mut clause.facet
    else {
        return;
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

/// Indexes of every stored clause that `target` (a display-space facet)
/// names: the stored facet as written, and the stored facet as `relabel`
/// shows it (a rename or merge moved the slug under the chip).
///
/// More than one when a merge left two stored clauses that the reply shows
/// as one chip; an edit on that chip has to reach all of them, or the one it
/// skipped comes back as the same chip.
fn find_stored(
    stored: &[BacklinkFilterClause],
    target: &BacklinkFilterFacet,
    scope: &FilterScope<'_>,
) -> Vec<usize> {
    let as_written = |c: &BacklinkFilterClause| c.facet.same_target(target);
    // Two page clauses is the least a duplicate chip needs: without that,
    // the raw match is the whole answer and the name table stays unbuilt.
    let pages = stored
        .iter()
        .filter(|c| matches!(c.facet, BacklinkFilterFacet::Page { .. }))
        .count();
    if !matches!(target, BacklinkFilterFacet::Page { .. })
        || pages < 2 && stored.iter().any(as_written)
    {
        return (0..stored.len())
            .filter(|&i| as_written(&stored[i]))
            .collect();
    }
    let names = scope.names();
    (0..stored.len())
        .filter(|&i| {
            let c = &stored[i];
            as_written(c) || {
                let mut shown = c.clone();
                relabel_clause(&mut shown, names);
                shown.facet.same_target(target)
            }
        })
        .collect()
}

/// D4 + crdt-compat F1: three-way merge of a client edit into the stored
/// value. `base` and `incoming` are both in display space (what a reply
/// showed and what the user made of it); `stored` is the workspace value,
/// un-relabelled.
///
/// - `base` and `incoming` are normalized (syntactic only).
/// - Diffed in display space: removed = in `base`, not in `incoming`; added
///   = in `incoming`, not in `base`; flipped = in both, `exclude` differs.
/// - A removed or flipped clause is mapped to its stored clauses (more than
///   one when a merge left two behind a single chip). One with no stored
///   counterpart is already gone: nothing to do. A flipped clause keeps the
///   stored facet and takes the new `exclude`; a clause whose polarity the
///   client did not change keeps the stored one.
/// - An added clause gets a missing `page_id` filled (additive only) and is
///   refused when it names `current`; one that already matches a stored
///   clause updates that clause's `exclude` instead of duplicating it.
/// - Every stored clause not reached stays at its position: a clause a peer
///   wrote after the client's last reply, and one the reply hid with
///   [`BacklinkFilter::drop_current_page`] (it is not in `base`).
///
/// Pure: no `&Workspace`. The name table is built at most once, and only
/// when a side needs a page clause matched through a rename. Call it with
/// no lock held.
pub fn reconcile_for_write(
    stored: &BacklinkFilter,
    base: BacklinkFilter,
    incoming: BacklinkFilter,
    scope: &FilterScope<'_>,
    current: &PageMeta,
) -> Result<BacklinkFilter, BacklinkFilterError> {
    let base = base.normalized();
    let incoming = incoming.normalized();
    let mut result = stored.clauses.clone();
    let mut gone: Vec<usize> = Vec::new();

    for b in &base.clauses {
        let now = incoming
            .clauses
            .iter()
            .find(|c| c.facet.same_target(&b.facet));
        let found = find_stored(&result, &b.facet, scope);
        match now {
            None => gone.extend(found),
            // Only an edit that changed the polarity speaks for the clause;
            // a clause the client left alone keeps what a peer wrote.
            Some(n) if n.exclude != b.exclude => {
                for i in found {
                    result[i].exclude = n.exclude;
                }
            }
            Some(_) => {}
        }
    }

    for a in &incoming.clauses {
        if base.clauses.iter().any(|b| b.facet.same_target(&a.facet)) {
            continue;
        }
        let mut one = BacklinkFilter {
            clauses: vec![a.clone()],
        };
        one.resolve_page_ids(scope.metas);
        one.refuse_current_page(current)?;
        let added = one.clauses.remove(0);
        let found = find_stored(&result, &added.facet, scope);
        for &i in &found {
            result[i].exclude = added.exclude;
        }
        if found.is_empty() {
            result.push(added);
        }
    }

    let mut i = 0;
    result.retain(|_| {
        i += 1;
        !gone.contains(&(i - 1))
    });
    Ok(BacklinkFilter { clauses: result }.normalized())
}

#[cfg(test)]
#[path = "reconcile_tests.rs"]
mod reconcile_tests;

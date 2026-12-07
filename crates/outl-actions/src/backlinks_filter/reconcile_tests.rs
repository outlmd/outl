//! `reconcile_for_write` (RFC 0683 R3): a client edit reaches the stored
//! filter as a difference, never as a whole value.

use outl_core::hlc::HlcGenerator;
use outl_core::id::ActorId;
use outl_core::workspace::Workspace;

use super::super::*;
use crate::page::{list_all, open_or_create, PageKind};

struct Fx {
    metas: Vec<PageMeta>,
}

impl Fx {
    fn new(slugs: &[&str]) -> Self {
        Self::with_alias(slugs, None)
    }

    /// `alias = Some((page, alias))`: `alias` is another name of `page`, the
    /// way a merge leaves the source's slug.
    fn with_alias(slugs: &[&str], alias: Option<(&str, &str)>) -> Self {
        let actor = ActorId::new();
        let mut w = Workspace::open_in_memory(actor).unwrap();
        let hlc = HlcGenerator::new(actor);
        for s in slugs {
            let id = open_or_create(&mut w, &hlc, s, s, PageKind::Page).unwrap();
            if let Some((page, name)) = alias.filter(|(p, _)| p == s) {
                let v = Some(outl_core::property::PropValue::Text(name.into()));
                debug_assert_eq!(*s, page);
                crate::page::set_property(&mut w, &hlc, id, crate::page::ALIAS_KEY, v).unwrap();
            }
        }
        Fx {
            metas: list_all(&w),
        }
    }

    fn meta(&self, slug: &str) -> &PageMeta {
        self.metas.iter().find(|m| m.slug == slug).unwrap()
    }

    fn chip(&self, slug: &str, exclude: bool) -> BacklinkFilterClause {
        clause(slug, Some(self.meta(slug).id.clone()), exclude)
    }
}

fn clause(slug: &str, page_id: Option<String>, exclude: bool) -> BacklinkFilterClause {
    BacklinkFilterClause {
        facet: BacklinkFilterFacet::page(slug, slug, page_id).unwrap(),
        exclude,
    }
}

fn text(q: &str) -> BacklinkFilterClause {
    BacklinkFilterClause {
        facet: BacklinkFilterFacet::text(q).unwrap(),
        exclude: false,
    }
}

fn filter(clauses: Vec<BacklinkFilterClause>) -> BacklinkFilter {
    BacklinkFilter { clauses }
}

fn run(
    fx: &Fx,
    stored: &BacklinkFilter,
    base: &BacklinkFilter,
    incoming: &BacklinkFilter,
) -> Result<BacklinkFilter, BacklinkFilterError> {
    let scope = FilterScope::new(&fx.metas, None);
    reconcile_for_write(
        stored,
        base.clone(),
        incoming.clone(),
        &scope,
        fx.meta("current"),
    )
}

#[test]
fn a_clause_written_after_the_clients_last_reply_survives_an_unrelated_removal() {
    let fx = Fx::new(&["current", "a", "b", "peer"]);
    let base = filter(vec![fx.chip("a", false), fx.chip("b", false)]);
    let incoming = filter(vec![fx.chip("a", false)]);
    let stored = filter(vec![
        fx.chip("a", false),
        fx.chip("b", false),
        fx.chip("peer", true),
    ]);
    let out = run(&fx, &stored, &base, &incoming).unwrap();
    assert_eq!(
        out,
        filter(vec![fx.chip("a", false), fx.chip("peer", true)])
    );
}

#[test]
fn a_stored_clause_for_a_page_this_device_lacks_survives_an_add() {
    let fx = Fx::new(&["current", "a"]);
    let ghost = clause("not-synced-here", Some("01GHOST".into()), false);
    let stored = filter(vec![ghost.clone()]);
    let incoming = filter(vec![fx.chip("a", false)]);
    let out = run(&fx, &stored, &filter(vec![]), &incoming).unwrap();
    assert_eq!(out, filter(vec![ghost, fx.chip("a", false)]));
}

#[test]
fn echoing_the_reply_as_base_and_filter_writes_nothing() {
    let fx = Fx::new(&["current", "a"]);
    let stored = filter(vec![fx.chip("a", true), text("urgent")]);
    let out = run(&fx, &stored, &stored, &stored).unwrap();
    assert_eq!(out, stored);
}

#[test]
fn a_clause_hidden_by_drop_current_page_cannot_be_removed() {
    let fx = Fx::new(&["current", "a"]);
    // The reply hid the clause naming the current page; the client never
    // had it, so it cannot send its removal.
    let hidden = fx.chip("current", false);
    let stored = filter(vec![hidden.clone(), fx.chip("a", false)]);
    let base = filter(vec![fx.chip("a", false)]);
    let out = run(&fx, &stored, &base, &filter(vec![])).unwrap();
    assert_eq!(out, filter(vec![hidden]));
}

#[test]
fn a_removed_clause_is_removed() {
    let fx = Fx::new(&["current", "a", "b"]);
    let stored = filter(vec![fx.chip("a", false), text("x"), fx.chip("b", false)]);
    let base = stored.clone();
    let incoming = filter(vec![fx.chip("a", false), fx.chip("b", false)]);
    let out = run(&fx, &stored, &base, &incoming).unwrap();
    assert_eq!(out, incoming);
}

#[test]
fn a_removal_finds_its_clause_after_a_rename() {
    let fx = Fx::new(&["current", "renamed"]);
    // Stored under the old slug, same page id: the reply showed the new slug.
    let id = Some(fx.meta("renamed").id.clone());
    let stored = filter(vec![clause("old-name", id, false)]);
    let base = filter(vec![fx.chip("renamed", false)]);
    let out = run(&fx, &stored, &base, &filter(vec![])).unwrap();
    assert!(out.is_empty());
}

#[test]
fn a_polarity_flip_keeps_the_stored_identity() {
    let fx = Fx::new(&["current", "a"]);
    let id = Some(fx.meta("a").id.clone());
    let stored = filter(vec![clause("old-a", id, false)]);
    let base = filter(vec![fx.chip("a", false)]);
    let incoming = filter(vec![fx.chip("a", true)]);
    let out = run(&fx, &stored, &base, &incoming).unwrap();
    assert_eq!(out.clauses.len(), 1);
    assert!(out.clauses[0].exclude);
    assert!(matches!(
        &out.clauses[0].facet,
        BacklinkFilterFacet::Page { slug, .. } if slug == "old-a"
    ));
}

#[test]
fn an_added_clause_naming_the_current_page_is_refused() {
    let fx = Fx::new(&["current"]);
    let incoming = filter(vec![clause("current", None, false)]);
    let err = run(&fx, &filter(vec![]), &filter(vec![]), &incoming).unwrap_err();
    assert_eq!(err, BacklinkFilterError::CurrentPage);
}

#[test]
fn an_added_clause_matching_a_stored_one_does_not_duplicate() {
    let fx = Fx::new(&["current", "a"]);
    let stored = filter(vec![fx.chip("a", false)]);
    let incoming = filter(vec![fx.chip("a", true)]);
    let out = run(&fx, &stored, &filter(vec![]), &incoming).unwrap();
    assert_eq!(out.clauses.len(), 1);
    assert!(out.clauses[0].exclude);
}

#[test]
fn an_added_page_clause_gets_its_page_id_filled() {
    let fx = Fx::new(&["current", "a"]);
    let incoming = filter(vec![clause("a", None, false)]);
    let out = run(&fx, &filter(vec![]), &filter(vec![]), &incoming).unwrap();
    assert_eq!(out, filter(vec![fx.chip("a", false)]));
}

#[test]
fn reconcile_builds_at_most_one_name_table() {
    let fx = Fx::new(&["current", "a", "b"]);
    // No page clause on any side: nothing is built.
    let scope = FilterScope::new(&fx.metas, None);
    let t = filter(vec![text("x")]);
    reconcile_for_write(&t, t.clone(), filter(vec![]), &scope, fx.meta("current")).unwrap();
    assert!(scope.names.get().is_none());
    // A page clause the raw match misses goes through the name table: built
    // once (the `OnceCell`), however many clauses ask.
    let scope = FilterScope::new(&fx.metas, None);
    let stored = filter(vec![
        clause("old-a", Some("01STALE".into()), false),
        fx.chip("b", false),
    ]);
    let base = filter(vec![fx.chip("a", false), fx.chip("b", false)]);
    let incoming = filter(vec![fx.chip("b", false), fx.chip("a", true)]);
    reconcile_for_write(&stored, base, incoming, &scope, fx.meta("current")).unwrap();
    assert!(scope.names.get().is_some());
}

/// A merge leaves two stored clauses that the reply shows as one chip. The
/// edit on that chip applies to every clause behind it, or the loser comes
/// back as the same chip on the next reply.
#[test]
fn a_chip_backed_by_two_stored_clauses_is_removed_from_both() {
    let fx = Fx::with_alias(&["current", "a"], Some(("a", "b")));
    let merged_away = clause("b", Some("01TRASHED".into()), false);
    let stored = filter(vec![fx.chip("a", false), merged_away]);
    let shown = filter(vec![fx.chip("a", false)]);
    let out = run(&fx, &stored, &shown, &filter(vec![])).unwrap();
    assert!(out.is_empty(), "{out:?}");
}

#[test]
fn a_chip_backed_by_two_stored_clauses_flips_both() {
    let fx = Fx::with_alias(&["current", "a"], Some(("a", "b")));
    let merged_away = clause("b", Some("01TRASHED".into()), false);
    let stored = filter(vec![fx.chip("a", false), merged_away]);
    let shown = filter(vec![fx.chip("a", false)]);
    let flipped = filter(vec![fx.chip("a", true)]);
    let out = run(&fx, &stored, &shown, &flipped).unwrap();
    assert!(
        out.clauses.iter().all(|c| c.exclude) && !out.is_empty(),
        "{out:?}"
    );
    assert!(out.clauses.len() <= 2);
}

/// Finding: a clause the client did not touch keeps what a peer wrote.
#[test]
fn a_clause_the_edit_left_alone_keeps_a_peers_polarity() {
    let fx = Fx::new(&["current", "x", "y"]);
    let stored = filter(vec![fx.chip("x", true), fx.chip("y", false)]);
    let base = filter(vec![fx.chip("x", false), fx.chip("y", false)]);
    let incoming = filter(vec![fx.chip("x", false)]);
    let out = run(&fx, &stored, &base, &incoming).unwrap();
    assert_eq!(out, filter(vec![fx.chip("x", true)]));
}

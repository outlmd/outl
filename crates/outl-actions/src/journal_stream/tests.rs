//! The journal stream's day selection: what is in, what is out, and what
//! it costs to ask.

use std::collections::BTreeSet;
use std::path::Path;

use outl_core::hlc::HlcGenerator;
use outl_core::id::{ActorId, NodeId};
use outl_core::property::PropValue;
use outl_core::storage::JsonlStorage;
use outl_md::index::WorkspaceIndex;

use super::*;
use crate::block::{append_block, create_with_explicit_id};
use crate::dates::date_from_slug;
use crate::page::{open_journal, open_or_create, set_property};
use crate::scan_count::counted;
use crate::tree::position_for_new_last_child;

fn ws() -> (Workspace, HlcGenerator) {
    let actor = ActorId::new();
    (
        Workspace::open_in_memory(actor).expect("in-memory workspace"),
        HlcGenerator::new(actor),
    )
}

fn day(s: &str) -> NaiveDate {
    date_from_slug(s).expect("a test date")
}

/// A journal for `slug` holding one block per entry of `texts`.
fn journal(w: &mut Workspace, hlc: &HlcGenerator, slug: &str, texts: &[&str]) -> NodeId {
    let id = open_journal(w, hlc, day(slug)).expect("journal opens");
    for text in texts {
        append_block(w, hlc, Some(id), Some(text)).expect("block appends");
    }
    id
}

#[test]
fn spine_is_newest_first_and_stops_before_the_anchor() {
    let (mut w, hlc) = ws();
    for slug in ["2026-12-03", "2026-12-06", "2026-12-01", "2026-12-05"] {
        journal(&mut w, &hlc, slug, &["written"]);
    }
    assert_eq!(
        journal_spine(&w, day("2026-12-05")),
        ["2026-12-03", "2026-12-01"],
        "strictly before the anchor, newest first, nothing newer"
    );
}

#[test]
fn spine_skips_days_whose_blocks_are_all_blank() {
    let (mut w, hlc) = ws();
    journal(&mut w, &hlc, "2026-12-01", &["real"]);
    journal(&mut w, &hlc, "2026-12-02", &["", "   "]);
    journal(&mut w, &hlc, "2026-12-03", &[]);
    let nested = journal(&mut w, &hlc, "2026-12-04", &[""]);
    let first = crate::tree::children_of(&w, nested)[0].0;
    append_block(&mut w, &hlc, Some(first), Some("deep")).expect("nested block");
    assert_eq!(
        journal_spine(&w, day("2026-12-10")),
        ["2026-12-04", "2026-12-01"],
        "blank days drop out; text under a blank block still counts"
    );
}

#[test]
fn spine_ignores_non_date_journals_and_date_slugged_plain_pages() {
    let (mut w, hlc) = ws();
    journal(&mut w, &hlc, "2026-12-01", &["real"]);
    let plain = open_or_create(&mut w, &hlc, "2026-12-02", "2026-12-02", PageKind::Page)
        .expect("plain page");
    append_block(&mut w, &hlc, Some(plain), Some("not a journal")).expect("block");
    let odd = open_or_create(&mut w, &hlc, "notes-journal", "Notes", PageKind::Journal)
        .expect("odd journal");
    append_block(&mut w, &hlc, Some(odd), Some("not a date")).expect("block");
    let unpadded = open_or_create(&mut w, &hlc, "2026-12-3", "x", PageKind::Journal)
        .expect("unpadded journal");
    append_block(&mut w, &hlc, Some(unpadded), Some("not ISO")).expect("block");
    assert_eq!(journal_spine(&w, day("2026-12-10")), ["2026-12-01"]);
}

#[test]
fn spine_picks_one_root_for_a_split_brain_slug() {
    let (mut w, hlc) = ws();
    let slug = "2026-12-01";
    // The canonical root is empty; the stray duplicate has the text.
    // `find_by_slug` resolves to the canonical one, so the day is empty.
    journal(&mut w, &hlc, slug, &[]);
    let dup = NodeId(ulid::Ulid::generate());
    let pos = position_for_new_last_child(&w, NodeId::root());
    create_with_explicit_id(&mut w, &hlc, dup, NodeId::root(), pos, Some(slug)).expect("dup root");
    set_property(
        &mut w,
        &hlc,
        dup,
        SLUG_KEY,
        Some(PropValue::Text(slug.into())),
    )
    .expect("slug");
    set_property(
        &mut w,
        &hlc,
        dup,
        KIND_KEY,
        Some(PropValue::Text("journal".into())),
    )
    .expect("kind");
    append_block(&mut w, &hlc, Some(dup), Some("on the stray")).expect("block");

    let canonical = crate::page::find_by_slug(&w, slug).expect("slug resolves");
    assert_ne!(canonical, dup, "the fixture must pick the empty root");
    assert!(
        journal_spine(&w, day("2026-12-10")).is_empty(),
        "the spine reads the same root find_by_slug does, once"
    );
    assert_eq!(
        journal_roots(&w, &[slug.to_string()]).get(slug),
        Some(&canonical)
    );
}

#[test]
fn spine_excludes_trashed_journals() {
    let (mut w, hlc) = ws();
    journal(&mut w, &hlc, "2026-12-01", &["kept"]);
    journal(&mut w, &hlc, "2026-12-02", &["gone"]);
    crate::page::delete(&mut w, &hlc, "2026-12-02").expect("delete");
    assert_eq!(journal_spine(&w, day("2026-12-10")), ["2026-12-01"]);
}

/// v1 limit, pinned: a day holding only the journal template has written
/// blocks, so it is in the spine. Excluding it needs the resolved
/// template per date (RFC 0362 open question 5, option b).
#[test]
fn spine_with_template_only_days() {
    let (mut w, hlc) = ws();
    let tpl = open_or_create(&mut w, &hlc, "templates-journal", "journal", PageKind::Page)
        .expect("template page");
    set_property(
        &mut w,
        &hlc,
        tpl,
        crate::template::TEMPLATE_KEY,
        Some(PropValue::Text(
            crate::template::JOURNAL_TEMPLATE_NAME.into(),
        )),
    )
    .expect("template key");
    append_block(&mut w, &hlc, Some(tpl), Some("**Standup:**")).expect("template body");
    open_journal(&mut w, &hlc, day("2026-12-01")).expect("visited, never typed in");
    assert_eq!(journal_spine(&w, day("2026-12-10")), ["2026-12-01"]);
}

fn tree_files(root: &Path) -> BTreeSet<(String, u64)> {
    walkdir::WalkDir::new(root)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .map(|e| {
            (
                e.path().display().to_string(),
                e.metadata().map(|m| m.len()).unwrap_or(0),
            )
        })
        .collect()
}

fn on_disk(root: &Path, actor: ActorId) -> Workspace {
    Workspace::open_with_storage(
        actor,
        Box::new(JsonlStorage::open(root.join("ops"), actor).expect("jsonl storage")),
        None,
    )
    .expect("workspace opens")
}

#[test]
fn spine_writes_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let actor = ActorId::new();
    let hlc = HlcGenerator::new(actor);
    let mut w = on_disk(dir.path(), actor);
    journal(&mut w, &hlc, "2026-12-01", &["written"]);
    journal(&mut w, &hlc, "2026-12-02", &[]);
    let (log, files) = (w.log().len(), tree_files(dir.path()));

    let _ = journal_spine(&w, day("2026-12-10"));
    let _ = journal_neighbour(&w, day("2026-12-05"), Dir::Older, day("2026-12-10"));
    let _ = journal_roots(&w, &["2026-12-01".to_string(), "2026-12-09".to_string()]);

    assert_eq!(w.log().len(), log, "no op appended");
    assert_eq!(tree_files(dir.path()), files, "no file created or resized");
}

#[test]
fn spine_materializes_only_journal_text() {
    let dir = tempfile::tempdir().expect("tempdir");
    let actor = ActorId::new();
    let hlc = HlcGenerator::new(actor);
    let mut w = on_disk(dir.path(), actor);
    for slug in ["2026-12-01", "2026-12-02", "2026-12-03"] {
        journal(&mut w, &hlc, slug, &["first", "second"]);
    }
    let other =
        open_or_create(&mut w, &hlc, "elsewhere", "Elsewhere", PageKind::Page).expect("plain page");
    for i in 0..300 {
        append_block(
            &mut w,
            &hlc,
            Some(other),
            Some(&format!("not a journal {i}")),
        )
        .expect("block");
    }
    drop(w);

    let w = on_disk(dir.path(), actor);
    assert_eq!(w.resident_text_count(), 0, "a lazy boot holds no text");
    let spine = journal_spine(&w, day("2026-12-10"));
    assert_eq!(spine.len(), 3);
    assert!(
        w.resident_text_count() <= 3,
        "one block per journal at most, got {}",
        w.resident_text_count()
    );
}

#[test]
fn spine_scans_the_node_set_once() {
    let (mut w, hlc) = ws();
    for d in 1..=20 {
        let slug = format!("2026-11-{d:02}");
        let page = journal(&mut w, &hlc, &slug, &["", "x"]);
        let kid = crate::tree::children_of(&w, page)[0].0;
        append_block(&mut w, &hlc, Some(kid), Some("nested")).expect("nested");
    }
    // The branch that does work, not the early return.
    let (spine, nodes, _) = counted(|| journal_spine(&w, day("2026-12-01")));
    assert_eq!(spine.len(), 20);
    assert_eq!(nodes, 1, "one pass over the node set per call");

    let (_, nodes, _) = counted(|| {
        journal_spine(&w, day("2026-12-01"));
        journal_neighbour(&w, day("2026-11-10"), Dir::Newer, day("2026-12-01"));
    });
    assert_eq!(nodes, 2, "one pass per call, never one per day");
}

#[test]
fn journal_roots_matches_find_by_slug_in_one_scan() {
    let (mut w, hlc) = ws();
    let slugs: Vec<String> = (1..=5).map(|d| format!("2026-12-{d:02}")).collect();
    for slug in &slugs[..4] {
        journal(&mut w, &hlc, slug, &["x"]);
    }
    let (roots, nodes, _) = counted(|| journal_roots(&w, &slugs));
    assert_eq!(nodes, 1, "one scan for the whole batch");
    assert_eq!(roots.len(), 4, "the missing day is absent, not an error");
    for slug in &slugs[..4] {
        assert_eq!(
            roots.get(slug),
            crate::page::find_by_slug(&w, slug).as_ref()
        );
    }
    assert!(!roots.contains_key(&slugs[4]));
}

/// Equivalence against the read the stream's predicate mirrors: the
/// workspace index over the `.md` files, filtered the way the mobile
/// week strip's `days_with_content` does (journal blocks, range, trimmed
/// text non-empty).
#[test]
fn tree_days_with_content_matches_index_days_with_content() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut w, hlc) = ws();
    let fixtures: [(&str, &[&str]); 6] = [
        ("2026-10-05", &["before the range"]),
        ("2026-10-06", &["first day", "same day twice"]),
        ("2026-10-08", &["   "]),
        ("2026-10-09", &[]),
        ("2026-10-12", &["last day"]),
        ("2026-10-13", &["after the range"]),
    ];
    for (slug, texts) in fixtures {
        let id = journal(&mut w, &hlc, slug, texts);
        crate::journal::apply_page_md_with_sidecar(&w, dir.path(), id).expect("project");
    }

    let index = WorkspaceIndex::build(dir.path());
    let journals: BTreeSet<&str> = index
        .pages()
        .filter(|p| p.is_journal)
        .map(|p| p.slug.as_str())
        .collect();
    let (from, to) = ("2026-10-06", "2026-10-12");
    let expected: Vec<String> = index
        .iter_blocks()
        .filter(|b| journals.contains(b.source_slug.as_str()))
        .filter(|b| b.source_slug.as_str() >= from && b.source_slug.as_str() <= to)
        .filter(|b| !b.text.trim().is_empty())
        .map(|b| b.source_slug.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();

    assert_eq!(
        expected,
        ["2026-10-06", "2026-10-12"],
        "the reference moved"
    );
    assert_eq!(
        {
            let mut got: Vec<String> = journal_spine(&w, day(to).succ_opt().expect("next day"))
                .into_iter()
                .filter(|s| s.as_str() >= from)
                .collect();
            got.reverse();
            got
        },
        expected
    );
}

#[test]
fn neighbour_never_goes_past_upto() {
    let (mut w, hlc) = ws();
    for slug in ["2026-12-01", "2026-12-04", "2026-12-08", "2027-01-02"] {
        journal(&mut w, &hlc, slug, &["x"]);
    }
    let upto = day("2026-12-08");
    assert_eq!(
        journal_neighbour(&w, day("2026-12-04"), Dir::Newer, upto),
        Some(day("2026-12-08"))
    );
    assert_eq!(
        journal_neighbour(&w, day("2026-12-08"), Dir::Newer, upto),
        None,
        "2027-01-02 exists but is past `upto`"
    );
    assert_eq!(
        journal_neighbour(&w, day("2026-12-04"), Dir::Older, upto),
        Some(day("2026-12-01"))
    );
    assert_eq!(
        journal_neighbour(&w, day("2026-12-01"), Dir::Older, upto),
        None
    );
    assert_eq!(
        journal_neighbour(&w, day("2026-12-05"), Dir::Older, upto),
        Some(day("2026-12-04")),
        "the origin day need not have content itself"
    );
}

#[test]
fn newer_always_reaches_upto_even_when_it_is_empty() {
    let (mut w, hlc) = ws();
    journal(&mut w, &hlc, "2026-12-01", &["x"]);
    let upto = day("2026-12-08");
    assert_eq!(
        journal_neighbour(&w, day("2026-12-01"), Dir::Newer, upto),
        Some(upto),
        "today holds nothing written and is still the way back"
    );
}

#[test]
fn newer_at_the_anchor_answers_without_scanning() {
    let (mut w, hlc) = ws();
    journal(&mut w, &hlc, "2026-12-01", &["x"]);
    let upto = day("2026-12-08");
    let (out, nodes, props) = counted(|| journal_neighbour(&w, upto, Dir::Newer, upto));
    assert_eq!(out, None);
    assert_eq!(
        (nodes, props),
        (0, 0),
        "k at the top of today costs nothing"
    );
}

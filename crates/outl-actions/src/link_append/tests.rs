use chrono::NaiveDate;
use outl_core::hlc::HlcGenerator;
use outl_core::id::{ActorId, NodeId};
use outl_core::property::PropValue;
use outl_core::workspace::Workspace;

use super::*;
use crate::block::delete;
use crate::dates::journal_slug;
use crate::deeplink::DailyAppend;
use crate::journal::render_page_md;
use crate::page::find_by_slug;
use crate::tree::children_of;

const MEETING: &str = "- Weekly sync\n  - [[@Ana]]\n  - [[@Bruno]]";

fn ws() -> (Workspace, HlcGenerator) {
    let actor = ActorId::new();
    (
        Workspace::open_in_memory(actor).unwrap(),
        HlcGenerator::new(actor),
    )
}

fn day() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, 10).unwrap()
}

fn text(w: &Workspace, id: NodeId) -> String {
    w.block_text(id).unwrap_or_default()
}

fn outline(w: &Workspace) -> Vec<(String, Vec<String>)> {
    let page = find_by_slug(w, &journal_slug(day())).expect("journal exists");
    children_of(w, page)
        .into_iter()
        .map(|(id, _)| {
            let kids = children_of(w, id)
                .into_iter()
                .map(|(c, _)| text(w, c))
                .collect();
            (text(w, id), kids)
        })
        .collect()
}

fn append(w: &mut Workspace, hlc: &HlcGenerator, key: &str, md: &str) -> LinkAppendOutcome {
    append_to_daily(w, hlc, day(), Some("calblend"), key, md).unwrap()
}

#[test]
fn a_meeting_lands_as_a_title_with_participant_children_on_the_day() {
    let (mut w, hlc) = ws();
    let out = append(&mut w, &hlc, "uid|1", MEETING);
    let LinkAppendOutcome::Created { page, block } = out else {
        panic!("expected Created, got {out:?}");
    };
    assert_eq!(Some(page), find_by_slug(&w, &journal_slug(day())));
    assert_eq!(text(&w, block), "Weekly sync");
    assert_eq!(
        outline(&w),
        vec![(
            "Weekly sync".to_string(),
            vec!["[[@Ana]]".to_string(), "[[@Bruno]]".to_string()]
        )]
    );
}

#[test]
fn the_rendered_md_carries_neither_the_key_nor_an_id() {
    let (mut w, hlc) = ws();
    let LinkAppendOutcome::Created { page, block } = append(&mut w, &hlc, "uid|1", MEETING) else {
        panic!("expected Created");
    };
    let md = render_page_md(&w, page);
    assert!(
        md.contains("Weekly sync") && md.contains("[[@Ana]]"),
        "{md}"
    );
    for forbidden in ["uid|1", "calblend", "id::", &block.to_string()] {
        assert!(!md.contains(forbidden), "`{forbidden}` leaked into:\n{md}");
    }
}

#[test]
fn the_same_key_writes_nothing_and_names_the_existing_block() {
    let (mut w, hlc) = ws();
    let LinkAppendOutcome::Created { page, block } = append(&mut w, &hlc, "uid|1", MEETING) else {
        panic!("expected Created");
    };
    let ops = w.log().len();

    let again = append(&mut w, &hlc, "uid|1", "Something else entirely");
    assert_eq!(again, LinkAppendOutcome::Existing { page, block });
    assert_eq!(w.log().len(), ops, "a repeated key must not add an op");
    assert_eq!(outline(&w).len(), 1);
}

#[test]
fn the_same_key_on_another_day_still_finds_the_first_block() {
    let (mut w, hlc) = ws();
    let LinkAppendOutcome::Created { page, block } = append(&mut w, &hlc, "uid|1", MEETING) else {
        panic!("expected Created");
    };
    let other = NaiveDate::from_ymd_opt(2026, 12, 11).unwrap();
    let out = append_to_daily(&mut w, &hlc, other, Some("calblend"), "uid|1", MEETING).unwrap();
    assert_eq!(out, LinkAppendOutcome::Existing { page, block });
    assert!(find_by_slug(&w, &journal_slug(other)).is_none());
}

#[test]
fn a_different_key_or_source_writes_a_new_block() {
    let (mut w, hlc) = ws();
    append(&mut w, &hlc, "uid|1", MEETING);
    let second = append(&mut w, &hlc, "uid|2", "Retro");
    assert!(matches!(second, LinkAppendOutcome::Created { .. }));
    let third =
        append_to_daily(&mut w, &hlc, day(), Some("other-app"), "uid|1", "Planning").unwrap();
    assert!(matches!(third, LinkAppendOutcome::Created { .. }));
    let titles: Vec<String> = outline(&w).into_iter().map(|(t, _)| t).collect();
    assert_eq!(titles, ["Weekly sync", "Retro", "Planning"]);
}

#[test]
fn a_block_deleted_after_landing_is_not_written_again() {
    let (mut w, hlc) = ws();
    let LinkAppendOutcome::Created { block, .. } = append(&mut w, &hlc, "uid|1", MEETING) else {
        panic!("expected Created");
    };
    delete(&mut w, &hlc, block).unwrap();
    assert_eq!(
        lookup(&w, Some("calblend"), "uid|1"),
        LinkAppendState::Trashed
    );

    let ops = w.log().len();
    assert_eq!(
        append(&mut w, &hlc, "uid|1", MEETING),
        LinkAppendOutcome::Trashed
    );
    assert_eq!(w.log().len(), ops);
    assert!(outline(&w).is_empty());
}

#[test]
fn a_block_the_user_moved_is_found_on_its_new_page() {
    let (mut w, hlc) = ws();
    let LinkAppendOutcome::Created { block, .. } = append(&mut w, &hlc, "uid|1", MEETING) else {
        panic!("expected Created");
    };
    let notes =
        crate::page::open_or_create(&mut w, &hlc, "notes", "Notes", crate::page::PageKind::Page)
            .unwrap();
    crate::block::move_under(&mut w, &hlc, block, notes).unwrap();
    assert_eq!(
        lookup(&w, Some("calblend"), "uid|1"),
        LinkAppendState::Live { page: notes, block }
    );
}

#[test]
fn nothing_is_created_for_an_unknown_key() {
    let (w, _) = ws();
    assert_eq!(lookup(&w, None, "never"), LinkAppendState::Absent);
}

#[test]
fn ids_are_stable_and_scoped_by_source() {
    assert_eq!(append_id(Some("a"), "k"), append_id(Some("a"), "k"));
    assert_ne!(append_id(Some("a"), "k"), append_id(Some("b"), "k"));
    assert_ne!(append_id(None, "k"), append_id(Some("a"), "k"));
}

#[test]
fn two_devices_that_land_the_same_link_converge_on_one_structure() {
    let (mut a, hlc_a) = ws();
    let (mut b, hlc_b) = ws();
    let LinkAppendOutcome::Created { block: ba, .. } = append(&mut a, &hlc_a, "uid|1", MEETING)
    else {
        panic!("expected Created");
    };
    let LinkAppendOutcome::Created { block: bb, .. } = append(&mut b, &hlc_b, "uid|1", MEETING)
    else {
        panic!("expected Created");
    };
    assert_eq!(ba, bb);
    let kids = |w: &Workspace, id| -> Vec<NodeId> {
        children_of(w, id).into_iter().map(|(c, _)| c).collect()
    };
    assert_eq!(kids(&a, ba), kids(&b, bb));
}

#[test]
fn properties_and_several_roots_behave_like_a_paste() {
    let (mut w, hlc) = ws();
    let md = "- Standup\n  when:: 10:00\n- Retro\n  - notes";
    let LinkAppendOutcome::Created { block, .. } = append(&mut w, &hlc, "uid|1", md) else {
        panic!("expected Created");
    };
    assert_eq!(
        outline(&w),
        vec![
            ("Standup".to_string(), vec![]),
            ("Retro".to_string(), vec!["notes".to_string()]),
        ]
    );
    let has_when = w
        .tree()
        .properties_of(block)
        .any(|(k, v)| k == "when" && matches!(v, PropValue::Text(t) if t == "10:00"));
    assert!(has_when, "property did not survive");
    // Roots after the first derive from it, so a repeat of the same link
    // is recognised by the first one alone.
    let ops = w.log().len();
    assert!(matches!(
        append(&mut w, &hlc, "uid|1", md),
        LinkAppendOutcome::Existing { .. }
    ));
    assert_eq!(w.log().len(), ops);
}

#[test]
fn text_with_no_structure_becomes_one_block() {
    let (mut w, hlc) = ws();
    append(&mut w, &hlc, "k", "Just a line\n\n");
    assert_eq!(outline(&w), vec![("Just a line".to_string(), vec![])]);
}

#[test]
fn blank_markdown_is_refused() {
    let (mut w, hlc) = ws();
    let err = append_to_daily(&mut w, &hlc, day(), None, "k", " \n ").unwrap_err();
    assert!(matches!(err, ActionError::EmptyLinkAppend));
}

fn stash(p: &PendingLinkAppend, key: &str) -> String {
    p.stash(DailyAppend {
        date: Some(day()),
        markdown: MEETING.into(),
        key: key.into(),
        source: Some("calblend".into()),
    })
}

#[test]
fn a_fresh_key_is_reviewed_as_pending_and_keeps_its_slot() {
    let (w, _) = ws();
    let p = PendingLinkAppend::default();
    let nonce = stash(&p, "uid|1");
    let r = review(&w, &p, &nonce, day()).unwrap();
    assert!(matches!(r, LinkAppendReview::Pending { date, .. } if date == day()));
    assert!(p.peek(&nonce).is_some(), "the question is still open");
}

#[test]
fn a_today_link_is_pinned_to_the_day_it_was_reviewed_on() {
    let (w, _) = ws();
    let p = PendingLinkAppend::default();
    let nonce = p.stash(DailyAppend {
        date: None,
        markdown: "x".into(),
        key: "k".into(),
        source: None,
    });
    let reviewed = review(&w, &p, &nonce, day()).unwrap();
    assert!(matches!(reviewed, LinkAppendReview::Pending { date, .. } if date == day()));
    assert_eq!(p.peek(&nonce).unwrap().date, Some(day()));
}

#[test]
fn an_existing_key_is_reviewed_as_existing_and_clears_the_slot() {
    let (mut w, hlc) = ws();
    let LinkAppendOutcome::Created { page, block } = append(&mut w, &hlc, "uid|1", MEETING) else {
        panic!("expected Created");
    };
    let p = PendingLinkAppend::default();
    let nonce = stash(&p, "uid|1");
    assert_eq!(
        review(&w, &p, &nonce, day()),
        Ok(LinkAppendReview::Existing { page, block })
    );
    assert!(p.take(&nonce).is_none());
}

#[test]
fn a_trashed_key_is_reviewed_as_trashed_and_clears_the_slot() {
    let (mut w, hlc) = ws();
    let LinkAppendOutcome::Created { block, .. } = append(&mut w, &hlc, "uid|1", MEETING) else {
        panic!("expected Created");
    };
    delete(&mut w, &hlc, block).unwrap();
    let p = PendingLinkAppend::default();
    let nonce = stash(&p, "uid|1");
    assert_eq!(
        review(&w, &p, &nonce, day()),
        Ok(LinkAppendReview::Trashed { date: day() })
    );
    assert!(p.peek(&nonce).is_none());
}

#[test]
fn a_nonce_works_once_and_a_newer_link_replaces_the_older() {
    let (w, _) = ws();
    let p = PendingLinkAppend::default();
    let first = stash(&p, "a");
    let second = stash(&p, "b");
    assert_eq!(review(&w, &p, &first, day()), Err(Expired));
    assert!(p.take("not-a-nonce").is_none());
    assert_eq!(p.take(&second).map(|a| a.key), Some("b".to_string()));
    assert!(
        p.take(&second).is_none(),
        "a double tap must not write twice"
    );
    assert_eq!(review(&w, &p, &second, day()), Err(Expired));
}

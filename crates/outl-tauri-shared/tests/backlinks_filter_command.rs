//! The backlinks filter (#685, RFC 0683) through the real commands.
//!
//! `outl_actions::backlinks_filter` owns the predicate and
//! `outl_actions::view_prefs` the storage; both have their own tests. What
//! is asserted here is what only the wiring can break: that the filter
//! lives in the workspace (not a file) and a second replica sees it, that a
//! set is a three-way merge, that the reply says what it was narrowed by,
//! that a filtered-out row never spends the subtree budget, and that a
//! write announces before the index rebuilds.
//!
//! The *cheap once* half is a source census in the style of
//! `backlinks_reply_children.rs`: a type cannot bound how many times a
//! caller asks, so the call sites are counted.

mod view_host;

use outl_actions::{append_block, merge_pages, rename_page, BacklinkFilter};
use outl_core::workspace::Workspace;
use outl_tauri_shared::commands::backlink_filter::backlink_facets;
use outl_tauri_shared::commands::page::SUBTREE_NODE_BUDGET;
use tauri::async_runtime::block_on;
use view_host::*;

// ---------------------------------------------------------------------
// Still right.
// ---------------------------------------------------------------------

#[test]
fn an_empty_filter_is_the_unfiltered_reply() {
    let (_tmp, host) = host();
    let plain = get(&host, "target");
    let empty = set(&host, "target", BacklinkFilter::default());

    assert_eq!(plain.backlinks.len(), 3);
    assert_eq!(plain.backlinks_total, plain.backlinks.len());
    assert!(plain.backlinks_filter.is_empty());
    assert_eq!(
        serde_json::to_value(&plain.backlinks).unwrap(),
        serde_json::to_value(&empty.backlinks).unwrap(),
        "ids, order and children, node for node"
    );
    assert_eq!(empty.backlinks_total, 3);
}

#[test]
fn set_then_page_backlinks_applies_the_stored_filter() {
    let (_tmp, host) = host();
    let reply = set(&host, "target", page_clause("ops", false));
    assert_eq!(reply.backlinks.len(), 2);

    let again = get(&host, "target");
    assert_eq!(ids(&again), ids(&reply), "the next fetch is filtered too");
    assert_eq!(again.backlinks_total, 3);
}

#[test]
fn include_and_exclude_of_one_page_partition_the_rows() {
    let (_tmp, host) = host();
    let all = ids(&get(&host, "target"));
    let with = ids(&set(&host, "target", page_clause("ops", false)));
    let without = ids(&set(&host, "target", page_clause("ops", true)));

    assert!(with.iter().all(|id| !without.contains(id)), "never both");
    let mut union: Vec<_> = with.iter().chain(&without).cloned().collect();
    union.sort();
    assert_eq!(union, all, "never neither");
}

#[test]
fn the_reply_carries_the_unfiltered_total_and_the_relabelled_filter() {
    let (_tmp, host) = host();
    let reply = set(&host, "target", page_clause("ops", false));

    assert_eq!(reply.backlinks_total, 3);
    assert_eq!(reply.backlinks.len(), 2);
    let json = serde_json::to_value(&reply.backlinks_filter).unwrap();
    let facet = &json["clauses"][0]["facet"];
    assert_eq!(
        facet["label"], "Ops",
        "the saved spelling is replaced by the title"
    );
    assert_eq!(facet["slug"], "ops");
    assert!(facet["page_id"].is_string(), "resolved at save time");
}

#[test]
fn a_text_clause_needs_no_page_facts() {
    let (_tmp, host) = host();
    let reply = set(&host, "target", text_clause("gamma", false));
    assert_eq!(reply.backlinks.len(), 1);
    assert_eq!(reply.backlinks_total, 3);
}

#[test]
fn filtered_out_rows_do_not_spend_the_subtree_budget() {
    // Four bulk rows of 450 children (1,804 nodes) plus six keep rows of
    // 100 (606), keep rows on both sides of the bulk in time. Whichever
    // way the order is read, an unfiltered reply cannot ship every keep
    // row's children; the filtered one must, because the bulk rows left
    // before the budget was spent.
    let (_tmp, host) = host_with(|ws, hlc, notes| {
        let cite = |ws: &mut Workspace, text: &str, kids: usize| {
            let b = append_block(ws, hlc, Some(notes), Some(text)).expect("cite");
            for k in 0..kids {
                append_block(ws, hlc, Some(b), Some(&format!("kid {k}"))).expect("kid");
            }
        };
        for i in 0..3 {
            cite(ws, &format!("keep early {i} [[target]]"), 100);
        }
        for i in 0..4 {
            cite(ws, &format!("bulk {i} [[target]]"), 450);
        }
        for i in 0..3 {
            cite(ws, &format!("keep late {i} [[target]]"), 100);
        }
    });

    let unfiltered = get(&host, "target");
    assert!(
        kids_shipped(&unfiltered, "keep") < 600,
        "the fixture has to overflow the budget or this proves nothing"
    );

    let filtered = set(&host, "target", text_clause("keep", false));
    assert_eq!(filtered.backlinks.len(), 6);
    assert_eq!(kids_shipped(&filtered, "keep"), 600);
    assert!(kids_shipped(&filtered, "keep") <= SUBTREE_NODE_BUDGET);
    assert_eq!(filtered.backlinks_total, unfiltered.backlinks.len());
}

// ---------------------------------------------------------------------
// Names change, filters follow.
// ---------------------------------------------------------------------

#[test]
fn the_filter_follows_the_page_through_a_rename() {
    let (_tmp, host) = host();
    set(&host, "target", page_clause("ops", false));
    {
        let mut guard = host.workspace.lock();
        let ws = guard.as_mut().expect("workspace");
        rename_page(ws, &host.hlc, "target", "goal", Some("goal")).expect("rename");
    }
    reproject(&host);

    let reply = get(&host, "goal");
    assert_eq!(reply.backlinks.len(), 2, "keyed by page id, not by slug");
    assert_eq!(reply.backlinks_total, 3);
}

#[test]
fn a_page_chip_follows_its_page_through_a_rename() {
    let (_tmp, host) = host();
    set(&host, "target", page_clause("ops", false));
    {
        let mut guard = host.workspace.lock();
        let ws = guard.as_mut().expect("workspace");
        rename_page(ws, &host.hlc, "ops", "operations", Some("Operations")).expect("rename");
    }
    reproject(&host);

    let reply = get(&host, "target");
    let json = serde_json::to_value(&reply.backlinks_filter).unwrap();
    let facet = &json["clauses"][0]["facet"];
    assert_eq!(facet["slug"], "operations");
    assert_eq!(facet["label"], "Operations");
    assert_eq!(reply.backlinks.len(), 2, "and it still matches");
}

#[test]
fn a_page_chip_follows_its_page_through_a_merge() {
    let (_tmp, host) = host();
    set(&host, "target", page_clause("ops", false));
    {
        let mut guard = host.workspace.lock();
        let ws = guard.as_mut().expect("workspace");
        merge_pages(ws, &host.hlc, "ops", "infra").expect("merge");
    }
    reproject(&host);

    let reply = get(&host, "target");
    assert_eq!(
        reply.backlinks.len(),
        2,
        "the clause named the merge source and now matches what names the target"
    );
    let json = serde_json::to_value(&reply.backlinks_filter).unwrap();
    assert_eq!(json["clauses"][0]["facet"]["slug"], "infra");
}

#[test]
fn two_chips_merged_into_one_page_show_once_and_clear_together() {
    let (_tmp, host) = host();
    let mut both = page_clause("infra", false);
    both.clauses.extend(page_clause("ops", false).clauses);
    set(&host, "target", both);
    {
        let mut guard = host.workspace.lock();
        let ws = guard.as_mut().expect("workspace");
        merge_pages(ws, &host.hlc, "ops", "infra").expect("merge");
    }
    reproject(&host);

    let reply = get(&host, "target");
    let json = serde_json::to_value(&reply.backlinks_filter).unwrap();
    assert_eq!(
        json["clauses"].as_array().map(Vec::len),
        Some(1),
        "one chip per target: {json}"
    );
    set_from(
        &host,
        "target",
        reply.backlinks_filter.clone(),
        BacklinkFilter::default(),
    )
    .expect("clearing is accepted");
    let after = serde_json::to_value(&get(&host, "target").backlinks_filter).unwrap();
    assert_eq!(
        after["clauses"].as_array().map(Vec::len),
        Some(0),
        "the clause behind the shown chip is gone too: {after}"
    );
}

#[test]
fn a_chip_merged_into_this_page_disappears_and_later_saves_go_through() {
    let (_tmp, host) = host();
    set(&host, "infra", page_clause("ops", true));
    set(&host, "infra", {
        let mut f = page_clause("ops", true);
        f.clauses.extend(text_clause("deploy", false).clauses);
        f
    });
    {
        let mut guard = host.workspace.lock();
        let ws = guard.as_mut().expect("workspace");
        merge_pages(ws, &host.hlc, "ops", "infra").expect("merge");
    }
    reproject(&host);

    let reply = get(&host, "infra");
    let json = serde_json::to_value(&reply.backlinks_filter).unwrap();
    assert_eq!(
        json["clauses"].as_array().map(Vec::len),
        Some(1),
        "the inert chip is gone: {json}"
    );
    // The client echoes what it was shown, plus one more clause.
    let mut next = reply.backlinks_filter.clone();
    next.clauses.extend(text_clause("prod", true).clauses);
    set_from(&host, "infra", reply.backlinks_filter.clone(), next).expect("save is not refused");
}

#[test]
fn a_clause_naming_this_page_is_refused_with_a_sentence() {
    let (_tmp, host) = host();
    let before = host
        .workspace
        .lock()
        .as_ref()
        .expect("workspace")
        .log()
        .len();
    let err = set_from(
        &host,
        "target",
        BacklinkFilter::default(),
        page_clause("target", false),
    )
    .expect_err("refused");
    assert!(err.contains("already points at this page"), "{err}");
    assert!(
        get(&host, "target").backlinks_filter.is_empty(),
        "nothing saved"
    );
    let after = host
        .workspace
        .lock()
        .as_ref()
        .expect("workspace")
        .log()
        .len();
    assert_eq!(before, after, "and no op was appended");
    assert!(announces(&host).is_empty(), "nor announced");
}

// ---------------------------------------------------------------------
// Facets, and what is not filtered.
// ---------------------------------------------------------------------

#[test]
fn facets_count_unfiltered_hits_and_skip_the_current_page() {
    let (_tmp, host) = host();
    set(&host, "target", text_clause("zzz-matches-nothing", false));

    let facets = block_on(backlink_facets(&host, "target".into())).expect("facets");
    let count = |slug: &str| facets.iter().find(|f| f.slug == slug).map(|f| f.count);
    assert_eq!(count("ops"), Some(2), "counted over the unfiltered hits");
    assert_eq!(count("infra"), Some(1));
    assert_eq!(count("notes"), Some(3), "the host page is a facet too");
    assert_eq!(
        count("target"),
        None,
        "the current page is never a candidate"
    );
}

#[test]
fn namespace_mentions_are_never_filtered() {
    let (_tmp, host) = host_with(|ws, hlc, notes| {
        append_block(ws, hlc, Some(notes), Some("deep [[target/child]]")).expect("a block");
    });
    let before = get(&host, "target");
    assert!(
        !before.namespace_backlinks.is_empty(),
        "the fixture reaches the namespace set"
    );

    let after = set(&host, "target", text_clause("zzz-matches-nothing", false));
    assert!(after.backlinks.is_empty());
    assert_eq!(
        after.namespace_backlinks.len(),
        before.namespace_backlinks.len()
    );
    assert_eq!(
        after.namespace_backlinks_total,
        before.namespace_backlinks_total
    );
}

// ---------------------------------------------------------------------
// Cheap once (source census).
// ---------------------------------------------------------------------

/// Facets cost an `O(hits)` pass nobody looks at until the popover opens.
#[test]
fn facets_are_only_computed_by_the_facets_command() {
    let src = production("commands/page_backlinks.rs");
    assert_eq!(
        count(&src, "backlink_facets("),
        1,
        "one call, in the facets offload, never in `shape_reply`"
    );
    let facets_at = src
        .find("compute_backlink_facets_offloaded")
        .expect("the facets entry");
    let call_at = src.find("backlink_facets(").expect("the call");
    let shape_at = src.find("fn shape_reply").expect("shape_reply");
    assert!(call_at > facets_at, "the call lives in the facets offload");
    assert!(
        !src[shape_at..call_at.max(shape_at)].contains("backlink_facets("),
        "unreachable from the reply path"
    );
}

/// Page facts are gathered under the index lock, and only for a filter
/// that has a page clause.
#[test]
fn no_mentions_are_gathered_without_a_page_clause() {
    let src = production("commands/page_backlinks.rs");
    assert_eq!(
        count(&src, ".hit_mentions("),
        1,
        "one gather, in `look_up_hits`"
    );
    assert!(
        src.contains("want_mentions.then("),
        "the gather is gated on the caller's flag"
    );
    assert!(
        count(&src, "look_up(") >= 2 && src.contains("has_page_clause()"),
        "the reply path derives the flag from the filter"
    );
}

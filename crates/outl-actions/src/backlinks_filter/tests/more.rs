//! Equivalence, cost and facet tests; the fixtures live in the parent.

use super::*;

#[test]
fn hit_mentions_equal_tokenizing_the_subtree() {
    let w = world();
    let cur = meta(&w.metas, "cur");
    let (hits, subs) = direct_hits(&w.idx, &w.fx, cur);
    let mentions = w.idx.hit_mentions(&hits);
    let refs_tags = |keys: Vec<TargetKey>| -> HashSet<TargetKey> {
        keys.into_iter()
            .filter(|k| matches!(k, TargetKey::Ref(_) | TargetKey::Tag(_)))
            .collect()
    };
    fn texts(nodes: &[OutlineNode], out: &mut Vec<String>) {
        for n in nodes {
            out.push(n.text.clone());
            texts(&n.children, out);
        }
    }
    for hit in &hits {
        let mut all = vec![hit.source_block.text.clone()];
        if let Some((_, sub)) = subs.iter().find(|(k, _)| *k == hit.block_id) {
            texts(sub, &mut all);
        }
        let expected = refs_tags(all.iter().flat_map(|t| mentions_of(t, None)).collect());
        let got = refs_tags(
            mentions.by_hit[&hit.block_id]
                .iter()
                .flat_map(|k| k.iter().cloned())
                .collect(),
        );
        assert_eq!(
            got, expected,
            "keys drifted for {:?}",
            hit.source_block.text
        );
    }
}

#[test]
fn name_tables_are_built_once_and_only_when_needed() {
    let mut fx = Fx::new();
    fx.page("cur", "Cur");
    fx.page("ops", "Ops");
    let day = fx.page("day", "Day");
    for i in 0..60 {
        fx.block(day, &format!("[[cur]] n{i} [[ops]]"));
    }
    let (idx, metas) = fx.index();
    let cur = meta(&metas, "cur");
    let run = |filter: BacklinkFilter, mentions: bool| {
        let (mut hits, subs) = direct_hits(&idx, &fx, cur);
        let m = mentions.then(|| idx.hit_mentions(&hits));
        let scope = FilterScope::new(&metas, m);
        let mut f = filter.clone();
        apply_backlink_filter(&filter, &scope, cur, &mut hits, lookup(&subs));
        f.relabel(&scope);
        hits.len()
    };
    let (_, empty) = counted_name_tables(|| run(BacklinkFilter::default(), false));
    assert_eq!(empty, 0);
    let (_, text) = counted_name_tables(|| run(filter_of(text_clause("n1", false)), false));
    assert_eq!(text, 0);
    let (n, page) = counted_name_tables(|| run(filter_of(page_clause("ops", false)), true));
    assert_eq!((n, page), (60, 1));
}

#[test]
fn the_filter_never_tokenizes() {
    for src in [
        include_str!("../../backlinks_filter.rs"),
        include_str!("../facets.rs"),
    ] {
        for line in src.lines().filter(|l| !l.trim_start().starts_with("//")) {
            assert!(
                !line.contains("mentions_of(") && !line.contains("extract_refs_and_tags("),
                "{line}"
            );
        }
    }
}

#[test]
fn facets_count_each_hit_once_and_never_list_the_current_page() {
    let w = world();
    let cur = meta(&w.metas, "cur");
    let (hits, subs) = direct_hits(&w.idx, &w.fx, cur);
    let scope = FilterScope::new(&w.metas, Some(w.idx.hit_mentions(&hits)));
    let facets = backlink_facets(&scope, cur, &hits, lookup(&subs));
    assert!(facets.iter().all(|f| f.slug != "cur"));
    let get = |s: &str| facets.iter().find(|f| f.slug == s).unwrap();
    assert_eq!(get("log").count, 2);
    assert_eq!(get("other").count, 4);
    assert_eq!(get("ops").count, 1);
    assert_eq!(
        get("ops").page_id.as_deref(),
        Some(meta(&w.metas, "ops").id.as_str())
    );
    assert_eq!(get("ops").label, "Ops");
    assert!(facets.iter().all(|f| f.slug != "hidden"));
    // sorted by count desc, then label
    let keys: Vec<(usize, String)> = facets
        .iter()
        .map(|f| (f.count, f.label.to_lowercase()))
        .collect();
    let mut sorted = keys.clone();
    sorted.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    assert_eq!(keys, sorted);
}

#[test]
fn facets_include_journals_and_flag_them() {
    let mut fx = Fx::new();
    fx.page("cur", "Cur");
    let day = crate::page::open_journal(
        &mut fx.w,
        &fx.hlc,
        chrono::NaiveDate::from_ymd_opt(2026, 11, 20).unwrap(),
    )
    .unwrap();
    fx.block(day, "[[cur]] today");
    let (idx, metas) = fx.index();
    let cur = meta(&metas, "cur");
    let (hits, subs) = direct_hits(&idx, &fx, cur);
    let scope = FilterScope::new(&metas, Some(idx.hit_mentions(&hits)));
    let facets = backlink_facets(&scope, cur, &hits, lookup(&subs));
    assert_eq!(facets.len(), 1);
    assert!(facets[0].is_journal);
    assert_eq!(facets[0].slug, "2026-11-20");
}

#[test]
fn an_unresolved_mention_is_a_facet_labelled_as_written_and_an_unsluggable_one_is_not() {
    let mut fx = Fx::new();
    fx.page("cur", "Cur");
    let day = fx.page("day", "Day");
    fx.block(day, "[[cur]] [[Brand New Page]] #ghost");
    let (idx, metas) = fx.index();
    let cur = meta(&metas, "cur");
    let (hits, subs) = direct_hits(&idx, &fx, cur);
    let scope = FilterScope::new(&metas, Some(idx.hit_mentions(&hits)));
    let facets = backlink_facets(&scope, cur, &hits, lookup(&subs));
    let new = facets.iter().find(|f| f.slug == "brand-new-page").unwrap();
    assert_eq!(
        (new.label.as_str(), new.page_id.clone()),
        ("Brand New Page", None)
    );
    assert!(facets
        .iter()
        .any(|f| f.slug == "ghost" && f.label == "ghost"));
    // a spelling no slug can carry is dropped
    let slashy = Backlink {
        block_id: "x".into(),
        ..hits[0].clone()
    };
    let m = HitMentions {
        claims: Arc::new(PageClaims::from_metas(&metas)),
        by_hit: [(
            "x".to_string(),
            vec![Arc::from(vec![TargetKey::Tag("a/b".into())])],
        )]
        .into(),
    };
    let scope = FilterScope::new(&metas, Some(m));
    let facets = backlink_facets(&scope, cur, &[slashy], |_| None);
    assert!(facets.iter().all(|f| f.slug != "a/b"));
}

#[test]
fn facets_and_filter_agree() {
    let w = world();
    let cur = meta(&w.metas, "cur");
    let (hits, subs) = direct_hits(&w.idx, &w.fx, cur);
    let scope = FilterScope::new(&w.metas, Some(w.idx.hit_mentions(&hits)));
    let facets = backlink_facets(&scope, cur, &hits, lookup(&subs));
    assert!(!facets.is_empty());
    for f in facets {
        let clause = BacklinkFilterClause {
            facet: BacklinkFilterFacet::page(&f.slug, &f.label, f.page_id.clone()).unwrap(),
            exclude: false,
        };
        assert_eq!(w.kept(&filter_of(clause)).len(), f.count, "{}", f.slug);
    }
}

#[test]
fn page_meta_is_reachable_for_fixtures() {
    // Guards the fixture helper: `page_meta` and `list_all` agree on ids.
    let w = world();
    let id = crate::page::find_by_slug(&w.fx.w, "ops").unwrap();
    assert_eq!(page_meta(&w.fx.w, id).unwrap().id, meta(&w.metas, "ops").id);
}

/// A ref spelled `[[AL]]` is not the stored `Ref("al")`, so it reaches the
/// alias page only as a `#tag`; the popover and the clause must read it
/// the same way.
#[test]
fn an_unresolved_ref_is_read_through_the_tag_table_by_facets_and_clauses() {
    let mut fx = Fx::new();
    fx.page("cur", "Cur");
    let target = fx.page("alias-target", "Alias Target");
    fx.alias(target, "al");
    let log = fx.page("log", "Log");
    fx.block(log, "[[cur]] [[AL]]");
    fx.block(log, "[[cur]] plain");
    let (idx, metas) = fx.index();
    let cur = meta(&metas, "cur");
    let (hits, subs) = direct_hits(&idx, &fx, cur);
    let scope = FilterScope::new(&metas, Some(idx.hit_mentions(&hits)));
    let facets = backlink_facets(&scope, cur, &hits, lookup(&subs));
    let alias = facets
        .iter()
        .find(|f| f.slug == "alias-target")
        .expect("the alias page is offered under its own slug");
    assert_eq!(alias.count, 1);
    assert!(alias.page_id.is_some());
    assert!(
        facets.iter().all(|f| f.slug != "al"),
        "no phantom facet for the spelling: {facets:?}"
    );
    for f in facets {
        let clause = BacklinkFilterClause {
            facet: BacklinkFilterFacet::page(&f.slug, &f.label, f.page_id.clone()).unwrap(),
            exclude: false,
        };
        let kept = kept(&idx, &fx, &metas, "cur", &filter_of(clause));
        assert_eq!(kept.len(), f.count, "{}", f.slug);
    }
}

fn dead_clause(slug: &str, exclude: bool) -> BacklinkFilterClause {
    BacklinkFilterClause {
        facet: BacklinkFilterFacet::page(slug, "", Some("dead-id".into())).unwrap(),
        exclude,
    }
}

fn page_ids(f: &BacklinkFilter) -> Vec<Option<String>> {
    f.clauses
        .iter()
        .map(|c| match &c.facet {
            BacklinkFilterFacet::Page { page_id, .. } => page_id.clone(),
            BacklinkFilterFacet::Text { .. } => None,
        })
        .collect()
}

#[test]
fn relabel_adopts_the_live_page_id_so_a_merged_chip_dedupes() {
    let mut fx = Fx::new();
    fx.page("cur", "Cur");
    let target = fx.page("target", "Target");
    fx.alias(target, "gone");
    let (_idx, metas) = fx.index();
    let tid = meta(&metas, "target").id.clone();
    let mut f = filter_of(dead_clause("gone", false));
    f.relabel(&FilterScope::new(&metas, None));
    assert_eq!(page_ids(&f), vec![Some(tid.clone())]);
    // The client now echoes the live id: excluding `target` replaces the chip.
    let live = BacklinkFilterClause {
        facet: BacklinkFilterFacet::page("target", "Target", Some(tid)).unwrap(),
        exclude: true,
    };
    f.clauses.push(live);
    assert_eq!(f.normalized().clauses.len(), 1);
}

#[test]
fn a_chip_that_resolves_to_the_current_page_is_dropped_from_the_reply() {
    let mut fx = Fx::new();
    let cur_id = fx.page("cur", "Cur");
    fx.alias(cur_id, "gone");
    fx.page("ops", "Ops");
    let (_idx, metas) = fx.index();
    let cur = meta(&metas, "cur");
    let mut f = BacklinkFilter {
        clauses: vec![
            dead_clause("gone", true),
            page_clause("ops", false),
            page_clause("cur", false),
        ],
    };
    f.relabel(&FilterScope::new(&metas, None));
    f.drop_current_page(cur);
    assert_eq!(f.clauses.len(), 1);
    assert!(
        f.refuse_current_page(cur).is_ok(),
        "the next save goes through"
    );
    // A NEW clause that names the current page is still refused at save time.
    assert!(filter_of(page_clause("cur", false))
        .refuse_current_page(cur)
        .is_err());
}

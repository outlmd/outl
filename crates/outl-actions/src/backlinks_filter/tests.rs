use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;

use outl_core::hlc::HlcGenerator;
use outl_core::id::{ActorId, NodeId};
use outl_core::property::PropValue;
use outl_core::storage::JsonlStorage;
use outl_core::workspace::Workspace;
use tempfile::TempDir;

use super::*;
use crate::backlinks_index::{build_backlink_index_from_disk, BacklinkIndex};
use crate::backlinks_keys::mentions_of;
use crate::block::append_block;
use crate::journal::apply_page_md_with_sidecar;
use crate::page::{list_all, open_or_create, page_meta, set_property, PageKind, ALIAS_KEY};
use crate::scan_count::counted_name_tables;

struct Fx {
    _dir: TempDir,
    root: PathBuf,
    w: Workspace,
    hlc: HlcGenerator,
}

impl Fx {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let actor = ActorId::new();
        let storage = JsonlStorage::open(root.join("ops"), actor).unwrap();
        let w = Workspace::open_with_storage(actor, Box::new(storage), Some(root.clone())).unwrap();
        Fx {
            _dir: dir,
            root,
            w,
            hlc: HlcGenerator::new(actor),
        }
    }

    fn page(&mut self, slug: &str, title: &str) -> NodeId {
        open_or_create(&mut self.w, &self.hlc, slug, title, PageKind::Page).unwrap()
    }

    fn block(&mut self, parent: NodeId, text: &str) -> NodeId {
        append_block(&mut self.w, &self.hlc, Some(parent), Some(text)).unwrap()
    }

    fn alias(&mut self, page: NodeId, alias: &str) {
        let v = Some(PropValue::Text(alias.into()));
        set_property(&mut self.w, &self.hlc, page, ALIAS_KEY, v).unwrap();
    }

    /// Project every page, then build the from-disk index (what the GUI runs).
    fn index(&self) -> (BacklinkIndex, Vec<PageMeta>) {
        let metas = list_all(&self.w);
        for m in &metas {
            let id = crate::page::find_by_slug(&self.w, &m.slug).unwrap();
            apply_page_md_with_sidecar(&self.w, &self.root, id).unwrap();
        }
        (build_backlink_index_from_disk(&metas, &self.root), metas)
    }
}

fn meta<'a>(metas: &'a [PageMeta], slug: &str) -> &'a PageMeta {
    metas.iter().find(|m| m.slug == slug).unwrap()
}

type Subtrees = Vec<(String, Arc<[OutlineNode]>)>;

fn direct_hits(idx: &BacklinkIndex, fx: &Fx, current: &PageMeta) -> (Vec<Backlink>, Subtrees) {
    let hits = idx.for_page_split(&fx.w, current).direct;
    let subs = hits
        .iter()
        .filter_map(|h| Some((h.block_id.clone(), idx.subtree(&h.block_id)?)))
        .collect();
    (hits, subs)
}

fn lookup<'a>(subs: &'a Subtrees) -> impl Fn(&str) -> Option<&'a [OutlineNode]> {
    move |id| subs.iter().find(|(k, _)| k == id).map(|(_, v)| &**v)
}

/// `(hits before, hits after)` from one lookup, so order is comparable.
fn before_after(
    idx: &BacklinkIndex,
    fx: &Fx,
    metas: &[PageMeta],
    current: &str,
    filter: &BacklinkFilter,
) -> (Vec<String>, Vec<String>) {
    let cur = meta(metas, current);
    let (mut hits, subs) = direct_hits(idx, fx, cur);
    let before = hits.iter().map(|h| h.block_id.clone()).collect();
    let mentions = filter.has_page_clause().then(|| idx.hit_mentions(&hits));
    let scope = FilterScope::new(metas, mentions);
    apply_backlink_filter(filter, &scope, cur, &mut hits, lookup(&subs));
    (before, hits.into_iter().map(|h| h.block_id).collect())
}

fn kept(
    idx: &BacklinkIndex,
    fx: &Fx,
    metas: &[PageMeta],
    current: &str,
    filter: &BacklinkFilter,
) -> Vec<String> {
    before_after(idx, fx, metas, current, filter).1
}

fn page_clause(slug: &str, exclude: bool) -> BacklinkFilterClause {
    BacklinkFilterClause {
        facet: BacklinkFilterFacet::page(slug, "", None).unwrap(),
        exclude,
    }
}

fn text_clause(q: &str, exclude: bool) -> BacklinkFilterClause {
    BacklinkFilterClause {
        facet: BacklinkFilterFacet::text(q).unwrap(),
        exclude,
    }
}

fn filter_of(c: BacklinkFilterClause) -> BacklinkFilter {
    BacklinkFilter { clauses: vec![c] }
}

/// A page `cur` cited five ways, with the pages and words the filters look for.
struct World {
    fx: Fx,
    idx: BacklinkIndex,
    metas: Vec<PageMeta>,
    all: Vec<String>,
    by_text: Vec<(String, String)>,
}

fn world() -> World {
    let mut fx = Fx::new();
    fx.page("cur", "Cur");
    fx.page("ops", "Ops");
    fx.page("deeper", "Deeper");
    fx.page("hidden", "Hidden");
    fx.page("tagged", "Tagged");
    let target = fx.page("alias-target", "Alias Target");
    fx.alias(target, "al, oldname");
    let log = fx.page("log", "Log");
    let other = fx.page("other", "Other");
    fx.block(log, "[[cur]] and [[ops]]");
    let b2 = fx.block(log, "[[cur]] parent");
    let c1 = fx.block(b2, "child one");
    let c2 = fx.block(c1, "child two");
    fx.block(c2, "grandchild [[deeper]]");
    fx.block(other, "[[cur]] [[al]]");
    fx.block(other, "[[cur]] #Tagged");
    let d = fx.block(other, "[[cur]] deploy");
    fx.block(d, "prod");
    let mut p = fx.block(other, "[[cur]] chain");
    for n in 1..=5 {
        let text = if n == 5 {
            "lvl5 [[hidden]]".to_string()
        } else {
            format!("lvl{n}")
        };
        p = fx.block(p, &text);
    }
    let (idx, metas) = fx.index();
    let (hits, subs) = direct_hits(&idx, &fx, meta(&metas, "cur"));
    let all = hits.iter().map(|h| h.block_id.clone()).collect();
    let by_text = hits
        .iter()
        .map(|h| (h.block_id.clone(), h.source_block.text.clone()))
        .collect();
    drop(subs);
    World {
        fx,
        idx,
        metas,
        all,
        by_text,
    }
}

impl World {
    fn kept(&self, f: &BacklinkFilter) -> Vec<String> {
        kept(&self.idx, &self.fx, &self.metas, "cur", f)
    }

    fn id_of(&self, starts: &str) -> String {
        self.by_text
            .iter()
            .find(|(_, t)| t.starts_with(starts))
            .unwrap()
            .0
            .clone()
    }
}

fn set(v: Vec<String>) -> HashSet<String> {
    v.into_iter().collect()
}

fn renamed_clause(w: &World) -> BacklinkFilterClause {
    let id = meta(&w.metas, "ops").id.clone();
    BacklinkFilterClause {
        facet: BacklinkFilterFacet::page("ops-old-name", "Ops", Some(id)).unwrap(),
        exclude: false,
    }
}

#[test]
fn no_clause_and_its_negation_can_both_match() {
    let w = world();
    let facets = [
        page_clause("ops", false).facet,
        page_clause("deeper", false).facet,
        page_clause("log", false).facet,
        page_clause("nowhere", false).facet,
        page_clause("al", false).facet,
        page_clause("tagged", false).facet,
        page_clause("oldname", false).facet,
        renamed_clause(&w).facet,
        BacklinkFilterFacet::text("deploy prod").unwrap(),
        BacklinkFilterFacet::text("zzz").unwrap(),
    ];
    let all = set(w.all.clone());
    for facet in facets {
        let inc = set(w.kept(&filter_of(BacklinkFilterClause {
            facet: facet.clone(),
            exclude: false,
        })));
        let exc = set(w.kept(&filter_of(BacklinkFilterClause {
            facet: facet.clone(),
            exclude: true,
        })));
        assert!(inc.is_disjoint(&exc), "both matched for {facet:?}");
        assert_eq!(
            inc.union(&exc).cloned().collect::<HashSet<_>>(),
            all,
            "neither matched for {facet:?}"
        );
    }
}

#[test]
fn page_facets_see_block_subtree_host_alias_tag_and_ids() {
    let w = world();
    assert_eq!(
        set(w.kept(&filter_of(page_clause("ops", false)))),
        set(vec![w.id_of("[[cur]] and")])
    );
    // named only in a depth-3 child
    assert_eq!(
        set(w.kept(&filter_of(page_clause("deeper", false)))),
        set(vec![w.id_of("[[cur]] parent")])
    );
    // the host page is a facet
    assert_eq!(w.kept(&filter_of(page_clause("log", false))).len(), 2);
    assert!(w.kept(&filter_of(page_clause("nowhere", false))).is_empty());
    // a [[ref]] spelled as an alias, and a #tag, name their page
    let alias_hit = w.id_of("[[cur]] [[al]]");
    assert_eq!(
        w.kept(&filter_of(page_clause("alias-target", false))),
        vec![alias_hit.clone()]
    );
    assert_eq!(
        w.kept(&filter_of(page_clause("tagged", false))),
        vec![w.id_of("[[cur]] #Tagged")]
    );
    // renamed: id wins over the stale slug; merge source slug resolves via alias
    assert_eq!(
        w.kept(&filter_of(renamed_clause(&w))),
        vec![w.id_of("[[cur]] and")]
    );
    assert_eq!(
        w.kept(&filter_of(page_clause("oldname", false))),
        vec![alias_hit]
    );
}

#[test]
fn a_tag_and_a_ref_name_the_same_page() {
    let mut fx = Fx::new();
    fx.page("cur", "Cur");
    fx.page("foo", "Foo");
    let day = fx.page("day", "Day");
    let a = fx.block(day, "[[cur]] [[foo]]");
    let b = fx.block(day, "[[cur]] #foo");
    let (idx, metas) = fx.index();
    let got = set(kept(
        &idx,
        &fx,
        &metas,
        "cur",
        &filter_of(page_clause("foo", false)),
    ));
    assert_eq!(got, set(vec![a.to_string(), b.to_string()]));
}

#[test]
fn text_words_may_be_spread_across_the_subtree_and_ignore_case() {
    let w = world();
    let hit = w.id_of("[[cur]] deploy");
    assert_eq!(
        w.kept(&filter_of(text_clause("DEPLOY prod", false))),
        vec![hit.clone()]
    );
    assert_eq!(
        w.kept(&filter_of(text_clause("prod deploy", false))),
        vec![hit]
    );
}

#[test]
fn a_mention_below_the_stored_depth_is_not_seen() {
    let w = world();
    assert!(w.kept(&filter_of(page_clause("hidden", false))).is_empty());
    assert!(w.kept(&filter_of(text_clause("lvl5", false))).is_empty());
    assert_eq!(w.kept(&filter_of(text_clause("lvl4", false))).len(), 1);
}

#[test]
fn clauses_and_together() {
    let w = world();
    let f = BacklinkFilter {
        clauses: vec![page_clause("log", false), page_clause("ops", true)],
    };
    assert_eq!(w.kept(&f), vec![w.id_of("[[cur]] parent")]);
}

#[test]
fn a_clause_naming_the_current_page_is_skipped_not_evaluated() {
    let w = world();
    for exclude in [false, true] {
        let f = filter_of(page_clause("cur", exclude));
        let (before, after) = before_after(&w.idx, &w.fx, &w.metas, "cur", &f);
        assert_eq!(before, after);
    }
}

#[test]
fn refuse_current_page_refuses_by_id_and_by_slug() {
    let w = world();
    let cur = meta(&w.metas, "cur");
    assert_eq!(
        filter_of(page_clause("cur", false)).refuse_current_page(cur),
        Err(BacklinkFilterError::CurrentPage)
    );
    let by_id = BacklinkFilterFacet::page("renamed", "", Some(cur.id.clone())).unwrap();
    let f = filter_of(BacklinkFilterClause {
        facet: by_id,
        exclude: true,
    });
    assert_eq!(
        f.refuse_current_page(cur),
        Err(BacklinkFilterError::CurrentPage)
    );
    assert!(filter_of(page_clause("ops", false))
        .refuse_current_page(cur)
        .is_ok());
}

#[test]
fn blank_text_and_invalid_slugs_are_refused_everywhere() {
    assert_eq!(
        BacklinkFilterFacet::text("  \t"),
        Err(BacklinkFilterError::EmptyText)
    );
    for bad in ["", " ops", "a/b", "..", "ops "] {
        assert_eq!(
            BacklinkFilterFacet::page(bad, "", None),
            Err(BacklinkFilterError::InvalidPage),
            "{bad:?}"
        );
        let json = serde_json::json!({"facet": {"kind": "page", "slug": bad}, "exclude": false});
        assert!(
            serde_json::from_value::<BacklinkFilterClause>(json).is_err(),
            "{bad:?}"
        );
    }
    let json = serde_json::json!({"facet": {"kind": "text", "query": " "}});
    assert!(serde_json::from_value::<BacklinkFilterClause>(json).is_err());
}

#[test]
fn the_wire_shape_round_trips_with_optional_fields() {
    let json = serde_json::json!({"clauses": [
        {"facet": {"kind": "page", "slug": "ops", "label": "Ops", "page_id": "01J"}, "exclude": false},
        {"facet": {"kind": "text", "query": "Deploy  Prod"}, "exclude": true}]});
    let f: BacklinkFilter = serde_json::from_value(json).unwrap();
    let back = serde_json::to_value(&f).unwrap();
    assert_eq!(back["clauses"][1]["facet"]["query"], "deploy prod");
    assert_eq!(back["clauses"][0]["facet"]["page_id"], "01J");
    let min: BacklinkFilterClause =
        serde_json::from_value(serde_json::json!({"facet": {"kind": "page", "slug": "x"}}))
            .unwrap();
    assert!(!min.exclude);
    assert_eq!(
        min.facet,
        BacklinkFilterFacet::page("x", "x", None).unwrap()
    );
}

#[test]
fn normalized_keeps_one_clause_per_target_last_wins_in_place() {
    let f = BacklinkFilter {
        clauses: vec![
            page_clause("ops", false),
            text_clause("a b", false),
            page_clause("ops", true),
            text_clause("A  B", true),
            page_clause("x", false),
        ],
    }
    .normalized();
    assert_eq!(f.clauses.len(), 3);
    assert!(f.clauses[0].exclude && f.clauses[1].exclude);
    assert_eq!(f.clauses[2], page_clause("x", false));
    // a page id is the identity when both have one
    let with_id = |slug: &str, id: &str| BacklinkFilterClause {
        facet: BacklinkFilterFacet::page(slug, "", Some(id.into())).unwrap(),
        exclude: false,
    };
    let g = BacklinkFilter {
        clauses: vec![with_id("old", "1"), with_id("new", "1")],
    }
    .normalized();
    assert_eq!(g.clauses.len(), 1);
}

#[test]
fn resolve_page_ids_fills_live_slugs_only() {
    let w = world();
    let mut f = BacklinkFilter {
        clauses: vec![page_clause("ops", false), page_clause("nowhere", false)],
    };
    f.resolve_page_ids(&w.metas);
    let id = |c: &BacklinkFilterClause| match &c.facet {
        BacklinkFilterFacet::Page { page_id, .. } => page_id.clone(),
        _ => None,
    };
    assert_eq!(id(&f.clauses[0]), Some(meta(&w.metas, "ops").id.clone()));
    assert_eq!(id(&f.clauses[1]), None);
}

#[test]
fn relabel_follows_a_rename_a_merge_and_keeps_the_unknown() {
    let w = world();
    let mut f = BacklinkFilter {
        clauses: vec![
            renamed_clause(&w),
            page_clause("oldname", false),
            page_clause("nowhere", false),
        ],
    };
    f.clauses[2].facet = BacklinkFilterFacet::page("nowhere", "As Written", None).unwrap();
    let scope = FilterScope::new(&w.metas, None);
    f.relabel(&scope);
    let pairs: Vec<(String, String)> = f
        .clauses
        .iter()
        .map(|c| match &c.facet {
            BacklinkFilterFacet::Page { slug, label, .. } => (slug.clone(), label.clone()),
            _ => unreachable!(),
        })
        .collect();
    assert_eq!(pairs[0], ("ops".into(), "Ops".into()));
    assert_eq!(pairs[1], ("alias-target".into(), "Alias Target".into()));
    assert_eq!(pairs[2], ("nowhere".into(), "As Written".into()));
}

#[test]
fn an_empty_filter_leaves_the_hits_untouched() {
    let w = world();
    let (before, after) = before_after(&w.idx, &w.fx, &w.metas, "cur", &BacklinkFilter::default());
    assert_eq!(before, after);
    assert_eq!(set(before), set(w.all.clone()));
}

mod more;

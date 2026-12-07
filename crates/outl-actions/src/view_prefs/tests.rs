use std::path::Path;

use outl_config::BacklinksOrder;
use outl_core::hlc::HlcGenerator;
use outl_core::id::{ActorId, NodeId};
use outl_core::op::LogOp;
use outl_core::property::PropValue;
use outl_core::storage::{JsonlStorage, PageScope};
use outl_core::workspace::Workspace;

use super::*;
use crate::backlinks_filter::{BacklinkFilterClause, BacklinkFilterFacet};
use crate::page::{open_or_create, set_property, PageKind};
use crate::scan_count::counted;

fn mem() -> (Workspace, HlcGenerator) {
    let actor = ActorId::new();
    (
        Workspace::open_in_memory(actor).unwrap(),
        HlcGenerator::new(actor),
    )
}

fn page(ws: &mut Workspace, hlc: &HlcGenerator, slug: &str) -> NodeId {
    open_or_create(ws, hlc, slug, slug, PageKind::Page).unwrap()
}

fn text_filter(q: &str) -> BacklinkFilter {
    BacklinkFilter {
        clauses: vec![BacklinkFilterClause {
            facet: BacklinkFilterFacet::text(q).unwrap(),
            exclude: false,
        }],
    }
}

fn set_all(ws: &mut Workspace, hlc: &HlcGenerator, page: NodeId) {
    set_backlinks_filter(
        ws,
        hlc,
        page,
        &BacklinkFilter::default(),
        &text_filter("zebra"),
    )
    .unwrap();
    set_backlinks_order(ws, hlc, BacklinksOrder::Oldest).unwrap();
    for s in FoldSection::ALL {
        set_section_folded(ws, hlc, s, !s.default_folded()).unwrap();
    }
}

#[test]
fn unset_or_malformed_view_state_reads_as_default() {
    let (mut ws, hlc) = mem();
    let p = page(&mut ws, &hlc, "p");
    assert!(backlinks_filter(&ws, p).is_empty());
    assert_eq!(backlinks_order(&ws), None);
    assert_eq!(section_folds(&ws), SectionFolds::default());

    let bad = [
        PropValue::Text("{}".into()),
        PropValue::List(vec![PropValue::Text("not json".into())]),
        PropValue::List(vec![PropValue::Text(
            r#"{"clauses":[{"facet":{"kind":"mystery"}}]}"#.into(),
        )]),
        PropValue::List(vec![
            PropValue::Text("a".into()),
            PropValue::Text("b".into()),
        ]),
    ];
    for v in bad {
        set_property(&mut ws, &hlc, p, BACKLINKS_FILTER_KEY, Some(v.clone())).unwrap();
        assert!(backlinks_filter(&ws, p).is_empty());
        for key in &VIEW_STATE_KEYS[1..] {
            set_property(&mut ws, &hlc, NodeId::root(), key, Some(v.clone())).unwrap();
        }
        assert_eq!(backlinks_order(&ws), None);
        assert_eq!(section_folds(&ws), SectionFolds::default());
    }
    let nonsense = PropValue::List(vec![PropValue::Text("maybe".into())]);
    set_property(
        &mut ws,
        &hlc,
        NodeId::root(),
        SECTION_FOLD_BACKLINKS_KEY,
        Some(nonsense),
    )
    .unwrap();
    assert_eq!(section_folds(&ws), SectionFolds::default());
}

#[test]
fn an_unchanged_value_appends_no_op() {
    let (mut ws, hlc) = mem();
    let p = page(&mut ws, &hlc, "p");
    let f = text_filter("zebra");
    let empty = BacklinkFilter::default();

    let n = ws.log().len();
    assert_eq!(
        set_backlinks_filter(&mut ws, &hlc, p, &empty, &f).unwrap(),
        FilterWrite::Written
    );
    assert_eq!(ws.log().len(), n + 1);
    assert_eq!(
        set_backlinks_filter(&mut ws, &hlc, p, &f, &f).unwrap(),
        FilterWrite::Unchanged
    );
    assert!(set_backlinks_order(&mut ws, &hlc, BacklinksOrder::Oldest).unwrap());
    assert!(!set_backlinks_order(&mut ws, &hlc, BacklinksOrder::Oldest).unwrap());
    // Folding to the default is a no-op on an unset key.
    assert!(!set_section_folded(&mut ws, &hlc, FoldSection::Backlinks, false).unwrap());
    assert!(set_section_folded(&mut ws, &hlc, FoldSection::Backlinks, true).unwrap());
    assert!(!set_section_folded(&mut ws, &hlc, FoldSection::Backlinks, true).unwrap());
    assert_eq!(ws.log().len(), n + 3);
}

#[test]
fn an_unset_order_is_written_even_when_it_equals_the_config_default() {
    let (mut ws, hlc) = mem();
    assert!(set_backlinks_order(&mut ws, &hlc, BacklinksOrder::Newest).unwrap());
    assert_eq!(backlinks_order(&ws), Some(BacklinksOrder::Newest));
}

#[test]
fn an_empty_filter_removes_the_key() {
    let (mut ws, hlc) = mem();
    let p = page(&mut ws, &hlc, "p");
    let empty = BacklinkFilter::default();
    // None over an unset key writes nothing.
    let n = ws.log().len();
    assert_eq!(
        set_backlinks_filter(&mut ws, &hlc, p, &empty, &empty).unwrap(),
        FilterWrite::Unchanged
    );
    assert_eq!(ws.log().len(), n);

    let f = text_filter("zebra");
    set_backlinks_filter(&mut ws, &hlc, p, &empty, &f).unwrap();
    assert!(ws.tree().property(p, BACKLINKS_FILTER_KEY).is_some());
    assert_eq!(
        set_backlinks_filter(&mut ws, &hlc, p, &f, &empty).unwrap(),
        FilterWrite::Written
    );
    assert!(ws.tree().property(p, BACKLINKS_FILTER_KEY).is_none());
}

#[test]
fn filter_cas_reports_stale_and_writes_nothing() {
    let (mut ws, hlc) = mem();
    let p = page(&mut ws, &hlc, "p");
    let empty = BacklinkFilter::default();
    let a = text_filter("alpha");
    set_backlinks_filter(&mut ws, &hlc, p, &empty, &a).unwrap();
    let n = ws.log().len();
    // The caller still believes it is empty.
    let out = set_backlinks_filter(&mut ws, &hlc, p, &empty, &text_filter("beta")).unwrap();
    assert_eq!(out, FilterWrite::Stale(a.clone()));
    assert_eq!(ws.log().len(), n);
    assert_eq!(backlinks_filter(&ws, p), a);
}

fn log_ops(ws: &Workspace) -> Vec<LogOp> {
    ws.log().iter().cloned().collect()
}

/// The ops `ws` holds that `base` did not. The log is ordered by HLC, so a
/// new op may sort among the old ones: compare by timestamp, never by position.
fn new_ops(ws: &Workspace, base: &[LogOp]) -> Vec<LogOp> {
    log_ops(ws)
        .into_iter()
        .filter(|op| base.iter().all(|b| b.ts != op.ts))
        .collect()
}

/// Two replicas of the same page tree, each starting from `base`'s log.
fn replica(base: &[LogOp]) -> Workspace {
    let mut ws = Workspace::open_in_memory(ActorId::new()).unwrap();
    for op in base {
        ws.apply(op.clone()).unwrap();
    }
    ws
}

#[test]
fn order_and_folds_converge_independently() {
    let (mut seed, hlc0) = mem();
    page(&mut seed, &hlc0, "p");
    let base = log_ops(&seed);

    let (mut desktop, mut phone) = (replica(&base), replica(&base));
    let (hd, hp) = (
        HlcGenerator::new(ActorId::new()),
        HlcGenerator::new(ActorId::new()),
    );
    set_backlinks_order(&mut desktop, &hd, BacklinksOrder::Oldest).unwrap();
    set_section_folded(&mut phone, &hp, FoldSection::NestedPages, true).unwrap();
    let from_d: Vec<LogOp> = new_ops(&desktop, &base);
    let from_p: Vec<LogOp> = new_ops(&phone, &base);
    for op in from_p {
        desktop.apply(op).unwrap();
    }
    for op in from_d {
        phone.apply(op).unwrap();
    }
    for ws in [&desktop, &phone] {
        assert_eq!(backlinks_order(ws), Some(BacklinksOrder::Oldest));
        assert!(section_folds(ws).nested_pages);
    }
}

#[test]
fn concurrent_filter_writes_converge_to_the_larger_hlc() {
    let (mut seed, hlc0) = mem();
    let p = page(&mut seed, &hlc0, "p");
    let base = log_ops(&seed);
    let empty = BacklinkFilter::default();

    let (mut a, mut b) = (replica(&base), replica(&base));
    let (ha, hb) = (
        HlcGenerator::new(ActorId::new()),
        HlcGenerator::new(ActorId::new()),
    );
    let (fa, fb) = (text_filter("alpha"), text_filter("beta"));
    set_backlinks_filter(&mut a, &ha, p, &empty, &fa).unwrap();
    set_backlinks_filter(&mut b, &hb, p, &empty, &fb).unwrap();
    let (op_a, op_b) = (new_ops(&a, &base).remove(0), new_ops(&b, &base).remove(0));
    a.apply(op_b.clone()).unwrap();
    b.apply(op_a.clone()).unwrap();
    assert_eq!(backlinks_filter(&a, p), backlinks_filter(&b, p));
    let winner = if (op_a.ts, op_a.actor) > (op_b.ts, op_b.actor) {
        fa
    } else {
        fb
    };
    assert_eq!(backlinks_filter(&a, p), winner);
}

#[test]
fn root_view_state_routes_global_in_a_per_page_workspace() {
    let dir = tempfile::tempdir().unwrap();
    let ops = dir.path().join("ops");
    let actor = ActorId::new();
    let hlc = HlcGenerator::new(actor);
    let global = JsonlStorage::open(ops.clone(), actor).unwrap();
    let mut ws =
        Workspace::open_with_storage(actor, Box::new(global), Some(dir.path().to_path_buf()))
            .unwrap();
    let p = page(&mut ws, &hlc, "shard-page");
    let shard = JsonlStorage::open_with_scope_cap(
        ops.clone(),
        actor,
        PageScope::PerPage("shard-page".into()),
        0,
    )
    .unwrap();
    ws.register_page_storage("shard-page", Box::new(shard));

    set_backlinks_order(&mut ws, &hlc, BacklinksOrder::Oldest).unwrap();
    set_backlinks_filter(
        &mut ws,
        &hlc,
        p,
        &BacklinkFilter::default(),
        &text_filter("zebra"),
    )
    .unwrap();

    let read_all = |dir: &Path| -> String {
        walkdir::WalkDir::new(dir)
            .into_iter()
            .filter_map(Result::ok)
            .filter(|e| e.path().extension().is_some_and(|x| x == "jsonl"))
            .map(|e| {
                let name = e.path().to_string_lossy().into_owned();
                format!("{name}\n{}", std::fs::read_to_string(e.path()).unwrap())
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    let all = read_all(&ops);
    let in_shard: String = all
        .split("\n/")
        .filter(|chunk| chunk.contains("shard-page.jsonl"))
        .collect();
    let in_global: String = all
        .split("\n/")
        .filter(|chunk| !chunk.contains("shard-page.jsonl"))
        .collect();
    assert!(in_global.contains(BACKLINKS_ORDER_KEY), "{all}");
    assert!(!in_shard.contains(BACKLINKS_ORDER_KEY), "{all}");
}

#[test]
fn view_prefs_reads_scan_nothing() {
    let (mut ws, hlc) = mem();
    let p = page(&mut ws, &hlc, "p");
    set_all(&mut ws, &hlc, p);
    let (_, nodes, props) = counted(|| {
        backlinks_filter(&ws, p);
        backlinks_order(&ws);
        section_folds(&ws);
    });
    assert_eq!((nodes, props), (0, 0));
}

#[test]
fn root_view_state_never_renders_or_suggests() {
    let (mut ws, hlc) = mem();
    let p = page(&mut ws, &hlc, "p");
    crate::block::append_block(&mut ws, &hlc, Some(p), Some("hello")).unwrap();
    set_all(&mut ws, &hlc, p);

    let md = crate::journal::render_page_md(&ws, p);
    assert!(
        !md.contains("backlinks-") && !md.contains("section-fold"),
        "{md}"
    );
    for (key, _) in crate::property::known_keys(&ws) {
        assert!(!is_view_state_key(&key), "{key} suggested");
    }
    for (key, _) in crate::property::page_properties(&ws, p) {
        assert!(!is_view_state_key(&key), "{key} listed");
    }
    let timeline = crate::timeline::page_timeline(&ws, p, "p", 100).unwrap();
    let dump = format!("{timeline:?}");
    assert!(
        !dump.contains("backlinks-") && !dump.contains("section-fold"),
        "{dump}"
    );
}

#[test]
fn view_state_keys_are_hidden_refused_and_never_copied() {
    let (mut ws, hlc) = mem();
    let src = page(&mut ws, &hlc, "src");
    let dst = page(&mut ws, &hlc, "dst");
    crate::block::append_block(&mut ws, &hlc, Some(src), Some("body")).unwrap();
    set_all(&mut ws, &hlc, src);

    let mut sentences = std::collections::HashSet::new();
    for key in VIEW_STATE_KEYS {
        let why = crate::property::key_rejection(key).expect("refused");
        assert!(why.contains(key), "{why}");
        assert!(!why.contains("rename the page"), "{why}");
        assert!(sentences.insert(why), "one sentence per key");
        assert!(crate::tree::is_page_model_key(key));
    }

    // The page's own property list (what the header panel shows).
    for (key, _) in crate::property::page_properties(&ws, src) {
        assert!(!is_view_state_key(&key), "{key} listed");
    }

    crate::merge_pages::merge_pages(&mut ws, &hlc, "src", "dst").unwrap();
    assert!(ws.tree().property(dst, BACKLINKS_FILTER_KEY).is_none());
}

#[test]
fn desync_recovery_skips_view_state_keys() {
    use outl_core::storage::JsonlStorage;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let actor = ActorId::new();
    let hlc = HlcGenerator::new(actor);
    for d in ["ops", "journals", "pages"] {
        std::fs::create_dir_all(root.join(d)).unwrap();
    }
    let storage = JsonlStorage::open(root.join("ops"), actor).unwrap();
    let mut ws =
        Workspace::open_with_storage(actor, Box::new(storage), Some(root.to_path_buf())).unwrap();
    let date = chrono::NaiveDate::from_ymd_opt(2026, 7, 3).unwrap();
    let page_id = crate::page::open_journal(&mut ws, &hlc, date).unwrap();

    let md = format!(
        "outl-backlinks-filter:: x\noutl-backlinks-order:: oldest\nbacklinks-order:: mine\nicon:: star\n\n{}",
        include_str!("../../tests/fixtures/2026-07-03.md")
    );
    let md_path = root.join("journals/2026-07-03.md");
    std::fs::write(&md_path, &md).unwrap();
    let sidecar = include_str!("../../tests/fixtures/2026-07-03.outl").replace(
        "sha256:2ec574606541a69e5e3d622056339c3d086908456384ee7bb60598ec74260f26",
        &outl_md::file_hash(&md),
    );
    std::fs::write(root.join("journals/2026-07-03.outl"), sidecar).unwrap();

    let applied =
        crate::desync::recover_desynced_projection(&mut ws, &hlc, root, &md_path).unwrap();
    assert!(applied > 0, "recovery ran");
    assert!(ws.tree().property(page_id, BACKLINKS_FILTER_KEY).is_none());
    assert!(ws.tree().property(page_id, BACKLINKS_ORDER_KEY).is_none());
    assert!(ws
        .tree()
        .property(NodeId::root(), BACKLINKS_ORDER_KEY)
        .is_none());
    assert!(
        ws.tree().property(page_id, "icon").is_some(),
        "other props still lift"
    );
    // A person's own `backlinks-order` is not the reserved key: it lifts and
    // survives the next projection instead of vanishing from the file.
    assert!(ws.tree().property(page_id, "backlinks-order").is_some());
    let projected = crate::journal::render_page_md(&ws, page_id);
    assert!(projected.contains("backlinks-order:: mine"), "{projected}");
    assert!(!projected.contains("outl-backlinks-order"), "{projected}");
}

#[test]
fn view_state_keys_are_refused_only_on_a_page_root_or_the_workspace_root() {
    use crate::page::{open_or_create, PageKind};
    let actor = outl_core::id::ActorId::new();
    let mut ws = Workspace::open_in_memory(actor).unwrap();
    let hlc = outl_core::hlc::HlcGenerator::new(actor);
    let page = open_or_create(&mut ws, &hlc, "p", "p", PageKind::Page).unwrap();
    let block = crate::block::append_block(&mut ws, &hlc, Some(page), Some("x")).unwrap();
    for key in outl_md::view_state::VIEW_STATE_KEYS {
        assert!(key_rejection_on(&ws, page, key).is_some(), "{key} on page");
        assert!(
            key_rejection_on(&ws, outl_core::id::NodeId::root(), key).is_some(),
            "{key} on root"
        );
        assert!(
            key_rejection_on(&ws, block, key).is_none(),
            "{key} on an ordinary block is an ordinary property"
        );
    }
    // Structural keys stay refused everywhere.
    assert!(key_rejection_on(&ws, block, "page-slug").is_some());
}

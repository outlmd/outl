//! What the backlinks filter (#685) costs on a real graph.
//!
//! Not a correctness test. Root `CLAUDE.md` invariant 15 asks for the
//! number at the size a graph really reaches: the busiest page, with a
//! page clause (the branch that builds the name table), a text clause,
//! and the facets the popover asks for. It reads a **copy** of a
//! workspace's `.md` and `.outl` files, like `bench_backlinks_subtree.rs`.
//!
//! ```sh
//! OUTL_BENCH_GRAPH=~/outl-p2p OUTL_BENCH_PAGE=buser \
//!   cargo test -p outl-actions --release --test bench_backlinks_filter -- --ignored --nocapture
//! ```

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use outl_actions::{
    apply_backlink_filter, backlink_facets, build_backlink_index_from_disk,
    page::page_id_from_slug, Backlink, BacklinkFilter, BacklinkFilterClause, BacklinkFilterFacet,
    FilterScope, OutlineNode, PageKind, PageMeta,
};
use outl_core::id::ActorId;
use outl_core::workspace::Workspace;

fn copy_markdown(from: &Path, to: &Path, sub: &str) -> Vec<PathBuf> {
    let dst = to.join(sub);
    std::fs::create_dir_all(&dst).expect("create the copy's folder");
    let mut mds = Vec::new();
    for e in std::fs::read_dir(from.join(sub))
        .expect("read the graph")
        .flatten()
    {
        let p = e.path();
        let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("");
        if ext == "md" || ext == "outl" {
            std::fs::copy(&p, dst.join(e.file_name())).expect("copy a page");
            if ext == "md" {
                mds.push(p);
            }
        }
    }
    mds
}

fn meta(slug: &str, kind: PageKind) -> PageMeta {
    PageMeta {
        id: page_id_from_slug(slug).to_string(),
        slug: slug.to_string(),
        title: slug.to_string(),
        kind,
        icon: None,
        pinned: false,
        page_type: None,
        aliases: Vec::new(),
    }
}

fn median(mut runs: Vec<Duration>) -> Duration {
    runs.sort();
    runs[runs.len() / 2]
}

#[test]
#[ignore = "needs OUTL_BENCH_GRAPH; run with --release --ignored --nocapture"]
fn filter_cost_on_a_real_graph() {
    let graph = PathBuf::from(std::env::var("OUTL_BENCH_GRAPH").expect("OUTL_BENCH_GRAPH"));
    let page = std::env::var("OUTL_BENCH_PAGE").unwrap_or_else(|_| "buser".into());
    let tmp = tempfile::TempDir::new().expect("tempdir");
    let mut metas = Vec::new();
    for p in copy_markdown(&graph, tmp.path(), "pages") {
        metas.push(meta(
            p.file_stem().and_then(|s| s.to_str()).expect("stem"),
            PageKind::Page,
        ));
    }
    for p in copy_markdown(&graph, tmp.path(), "journals") {
        metas.push(meta(
            p.file_stem().and_then(|s| s.to_str()).expect("stem"),
            PageKind::Journal,
        ));
    }
    let index = build_backlink_index_from_disk(&metas, tmp.path());
    let ws = Workspace::open_in_memory(ActorId::new()).expect("in-memory workspace");
    let current = metas
        .iter()
        .find(|m| m.slug == page)
        .expect("OUTL_BENCH_PAGE not found")
        .clone();
    let hits: Vec<Backlink> = index.for_page_split(&ws, &current).direct;
    let subs: std::collections::HashMap<String, Arc<[OutlineNode]>> = hits
        .iter()
        .filter_map(|b| index.subtree(&b.block_id).map(|s| (b.block_id.clone(), s)))
        .collect();
    let subtree_of = |id: &str| subs.get(id).map(|s| &s[..]);
    println!(
        "pages {}  direct hits {}  hits with a subtree {}",
        metas.len(),
        hits.len(),
        subs.len()
    );

    const RUNS: usize = 7;
    let mut facets_t = Vec::new();
    let mut facets = Vec::new();
    for _ in 0..RUNS {
        let t = Instant::now();
        let scope = FilterScope::new(&metas, Some(index.hit_mentions(&hits)));
        facets = backlink_facets(&scope, &current, &hits, subtree_of);
        facets_t.push(t.elapsed());
    }
    println!(
        "facets: {} candidates, median {:?}",
        facets.len(),
        median(facets_t)
    );
    let top = facets.first().expect("the page has at least one facet");
    println!("top facet: {} ({} hits)", top.slug, top.count);

    let page_filter = BacklinkFilter {
        clauses: vec![BacklinkFilterClause {
            facet: BacklinkFilterFacet::page(&top.slug, &top.label, top.page_id.clone())
                .expect("valid slug"),
            exclude: false,
        }],
    };
    let text_filter = BacklinkFilter {
        clauses: vec![BacklinkFilterClause {
            facet: BacklinkFilterFacet::text("reuniao time").expect("non-blank"),
            exclude: false,
        }],
    };
    for (name, filter) in [
        ("empty", BacklinkFilter::default()),
        ("page include", page_filter),
        ("text include", text_filter),
    ] {
        let mut runs = Vec::new();
        let mut kept = 0;
        for _ in 0..RUNS {
            let mut h = hits.clone();
            let t = Instant::now();
            let mentions = filter.has_page_clause().then(|| index.hit_mentions(&h));
            let scope = FilterScope::new(&metas, mentions);
            let mut f = filter.clone();
            f.relabel(&scope);
            apply_backlink_filter(&f, &scope, &current, &mut h, subtree_of);
            runs.push(t.elapsed());
            kept = h.len();
        }
        println!(
            "filter {name}: kept {kept}/{}, median {:?}",
            hits.len(),
            median(runs)
        );
    }
}

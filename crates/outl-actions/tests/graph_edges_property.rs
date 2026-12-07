//! The page graph agrees with the backlinks panel, on generated workspaces.
//!
//! `BacklinkIndex::page_graph` is a fold over the same index the panel
//! reads, and it matches pages by `name_keys_for_page` where the panel uses
//! `keys_for_page`. A fold is exactly the kind of rewrite that agrees on the
//! cases its author thought of, so this checks it against the panel's own
//! answer instead: for every pair of pages, edge Q→P exists if and only if
//! `for_page_split(P).direct` holds a block living on Q (Q ≠ P).
//!
//! Same approach as `tests/backlinks_index_property.rs`: a fixed-seed LCG, no
//! `proptest` (this crate is linked into the mobile app), and the index built
//! **from disk**, which is the builder every client runs.
//!
//! The second test is a token ratchet on the fold's source, so it cannot
//! quietly start asking the workspace per page (root `CLAUDE.md` invariant 15).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use chrono::NaiveDate;
use outl_actions::{
    append_block, apply_page_md_with_sidecar, build_backlink_index_from_disk, extract_refs,
    find_by_slug, list_pages, open_journal, open_or_create_page, PageGraph, PageKind, PageMeta,
};
use outl_core::hlc::HlcGenerator;
use outl_core::id::ActorId;
use outl_core::storage::JsonlStorage;
use outl_core::workspace::Workspace;
use tempfile::TempDir;

/// Deterministic PRNG, as in `backlinks_index_property.rs`.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() >> 33) as usize % n.max(1)
    }
}

const JOURNAL_DAYS: [u32; 2] = [3, 4];

fn journal_slug(day: u32) -> String {
    format!("2026-07-{day:02}")
}

/// A mention of `slug` (title `title`) in one of the spellings a page answers
/// to, or a near-miss that must not count.
fn mention(rng: &mut Lcg, slug: &str, title: &str) -> String {
    match rng.below(6) {
        0 => format!("[[{slug}]]"),
        1 => format!("[[{title}]]"),
        2 => format!("#{slug}"),
        3 => format!("![[{slug}]]"),
        // Namespace only: credits `slug` through its child, which the graph
        // leaves out and `for_page_split` files under `namespaced`.
        4 => format!("[[{slug}/sub-{}]]", rng.below(3)),
        _ => format!("[[ghost-{}]]", rng.below(50)),
    }
}

fn generate(root: &Path, rng: &mut Lcg) -> (Workspace, Vec<PageMeta>) {
    let ops_dir = root.join("ops");
    let actor = ActorId::new();
    let hlc = HlcGenerator::new(actor);

    let page_count = 3 + rng.below(6);
    // Titles differ from slugs, so `[[Title]]` and `[[slug]]` are two keys.
    let mut targets: Vec<(String, String)> = (0..page_count)
        .map(|i| (format!("page-{i}"), format!("Page {i}")))
        .collect();

    {
        let storage = JsonlStorage::open(ops_dir.clone(), actor).unwrap();
        let mut w =
            Workspace::open_with_storage(actor, Box::new(storage), Some(root.to_path_buf()))
                .unwrap();
        for (slug, title) in &targets {
            open_or_create_page(&mut w, &hlc, slug, title, PageKind::Page).unwrap();
        }
        for day in JOURNAL_DAYS {
            open_journal(&mut w, &hlc, NaiveDate::from_ymd_opt(2026, 7, day).unwrap()).unwrap();
            targets.push((journal_slug(day), journal_slug(day)));
        }

        for (slug, _) in &targets {
            let page = find_by_slug(&w, slug).unwrap();
            for b in 0..1 + rng.below(6) {
                let mut text = format!("{slug}-b{b}");
                for _ in 0..rng.below(3) {
                    let (s, t) = &targets[rng.below(targets.len())];
                    text.push(' ');
                    text.push_str(&mention(rng, s, t));
                }
                append_block(&mut w, &hlc, Some(page), Some(&text)).unwrap();
            }
        }

        for meta in list_pages(&w) {
            let id = find_by_slug(&w, &meta.slug).unwrap();
            apply_page_md_with_sidecar(&w, root, id).unwrap();
        }
    }

    let storage = JsonlStorage::open(ops_dir, actor).unwrap();
    let w =
        Workspace::open_with_storage(actor, Box::new(storage), Some(root.to_path_buf())).unwrap();
    let metas = list_pages(&w);
    (w, metas)
}

/// `(source, target) -> (weight, tag_only)` keyed by slug.
type Edges = BTreeMap<(String, String), (u32, bool)>;

fn graph_edges(g: &PageGraph) -> Edges {
    g.edges
        .iter()
        .map(|e| {
            let s = g.nodes[e.source as usize].slug.clone();
            let t = g.nodes[e.target as usize].slug.clone();
            ((s, t), (e.weight, e.tag_only))
        })
        .collect()
}

/// The panel's answer, re-shaped as edges. `tag_only` is read off the block
/// text: a block names P by `[[ref]]` when one of its refs *is* P's slug or
/// title (a namespaced ref like `[[page-1/sub]]` is not).
fn panel_edges(index: &outl_actions::BacklinkIndex, w: &Workspace, metas: &[PageMeta]) -> Edges {
    let mut out = Edges::new();
    for target in metas {
        for b in index.for_page_split(w, target).direct {
            let Some(source) = b.source_page.as_ref().map(|p| p.slug.clone()) else {
                continue;
            };
            if source == target.slug {
                continue;
            }
            let by_ref = extract_refs(&b.block_text)
                .iter()
                .any(|r| *r == target.slug || *r == target.title);
            let slot = out
                .entry((source, target.slug.clone()))
                .or_insert((0, true));
            slot.0 += 1;
            slot.1 &= !by_ref;
        }
    }
    out
}

#[test]
fn the_graph_agrees_with_the_backlinks_panel_on_generated_workspaces() {
    let mut total_edges = 0usize;
    let mut saw_tag_only = false;
    let mut saw_tag_node = false;
    for seed in 0..12u64 {
        let dir = TempDir::new().unwrap();
        let mut rng = Lcg(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add(3));
        let (w, metas) = generate(dir.path(), &mut rng);
        let index = build_backlink_index_from_disk(&metas, dir.path());
        let graph = index.page_graph(&metas);

        let slugs: BTreeSet<&str> = metas.iter().map(|m| m.slug.as_str()).collect();
        let nodes: Vec<&str> = graph.nodes.iter().map(|n| n.slug.as_str()).collect();
        assert_eq!(
            nodes,
            slugs.iter().copied().collect::<Vec<_>>(),
            "seed {seed}: one node per page, sorted by slug",
        );

        let got = graph_edges(&graph);
        let want = panel_edges(&index, &w, &metas);
        assert_eq!(
            got, want,
            "seed {seed}: the graph and the backlinks panel disagree",
        );

        // Node fields follow from the edges, by their documented rule.
        for (i, n) in graph.nodes.iter().enumerate() {
            let mut neighbours = BTreeSet::new();
            let mut inbound = Vec::new();
            for e in &graph.edges {
                if e.source as usize == i {
                    neighbours.insert(e.target);
                }
                if e.target as usize == i {
                    neighbours.insert(e.source);
                    inbound.push(e.tag_only);
                }
            }
            assert_eq!(n.degree as usize, neighbours.len(), "seed {seed}: {n:?}");
            let tag = !inbound.is_empty() && inbound.iter().all(|t| *t);
            assert_eq!(n.tag, tag, "seed {seed}: {n:?}");
            saw_tag_node |= n.tag;
        }
        saw_tag_only |= got.values().any(|(_, t)| *t);
        total_edges += got.len();
    }
    // Not vacuous: two empty maps are equal.
    assert!(total_edges > 40, "only {total_edges} edges generated");
    assert!(saw_tag_only, "no tag-only edge was ever generated");
    assert!(saw_tag_node, "no tag page was ever generated");
}

fn source_of(relative: &str) -> (PathBuf, String) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(relative);
    let src = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    (path, src)
}

/// Every identifier in `src`. Idents, not text: a doc comment arrives as a
/// string literal and a `//` comment not at all, so prose naming a symbol
/// cannot trip this and a reformat cannot hide a call
/// (`tests/outline_property_pass.rs` has the longer argument).
fn idents(src: &str) -> BTreeSet<String> {
    fn walk(stream: proc_macro2::TokenStream, out: &mut BTreeSet<String>) {
        for tree in stream {
            match tree {
                proc_macro2::TokenTree::Ident(i) => {
                    out.insert(i.to_string());
                }
                proc_macro2::TokenTree::Group(g) => walk(g.stream(), out),
                _ => {}
            }
        }
    }
    let stream: proc_macro2::TokenStream = src.parse().expect("graph.rs lexes as Rust");
    let mut out = BTreeSet::new();
    walk(stream, &mut out);
    out
}

/// The fold is a set of hash operations over what the index already holds.
/// Each of these names a per-page read of the workspace or the disk: the
/// template arm's `find_by_slug`, a projection, a tree scan. One of them in
/// the fold turns a warm open of the graph into `O(pages × nodes)`, the
/// shape invariant 15 was bought with.
#[test]
fn the_fold_asks_the_workspace_nothing() {
    const FORBIDDEN: [&str; 5] = [
        "find_by_slug",
        "keys_for_page",
        "read_page_outline",
        "children_of",
        "Workspace",
    ];
    let (path, src) = source_of("src/backlinks_index/graph.rs");
    // The unit tests build a workspace on purpose; only the fold is pinned.
    let fold = src
        .split("#[cfg(test)]")
        .next()
        .expect("split yields at least one piece");
    let found = idents(fold);
    for name in FORBIDDEN {
        assert!(
            !found.contains(name),
            "{} names `{name}` outside its tests: the graph fold must stay a \
             walk over the index, with no per-page workspace or disk read",
            path.display(),
        );
    }
    // Guards the guard: the scan sees the fold's real calls.
    // The fold reaches `name_keys_for_page` through `name_key_table`, the one
    // owner of "which pages answer to a mention key" (shared with the filter).
    assert!(found.contains("name_key_table"), "the scan saw nothing");
}

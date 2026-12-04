//! The page graph as a fold over the index.
//!
//! A child of `backlinks_index.rs` (like `disk.rs`) so it reads the
//! index's private maps without widening them. It decides nothing about
//! what counts as a link: the citing side is the keys each entry was
//! indexed under (`mentions_of`), the cited side is
//! `name_keys_for_page`, the same names the backlinks panel looks a
//! page up by. Templates and namespaces are left out on purpose (a
//! template's callers are not links to read, and a namespace parent is
//! reached through its child, not named).
//!
//! It takes no workspace, so it cannot force a lazy vault to load
//! (#179), and asks nothing per page that the index does not already
//! hold: one map built from the page list, one walk over `by_page`.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::BacklinkIndex;
use crate::backlinks_keys::{name_keys_for_page, TargetKey};
use crate::graph::{GraphEdge, GraphNode, PageGraph};
use crate::page::PageMeta;

/// Per `(source, target)`: distinct citing blocks, and whether any of
/// them named the target by `[[ref]]` rather than `#tag`.
#[derive(Default)]
struct Link {
    weight: u32,
    by_ref: bool,
}

impl BacklinkIndex {
    /// Every page in `metas` as a node, and every page-to-page mention
    /// the index holds as an edge.
    ///
    /// Edge Q→P exists exactly when [`Self::for_page_split`]'s `direct`
    /// set for P holds a block living on Q (Q ≠ P), less the template
    /// channel. A mention of a page not in `metas` is dropped, as is a
    /// page mentioning itself. A slug listed twice is one node.
    pub fn page_graph(&self, metas: &[PageMeta]) -> PageGraph {
        let mut pages: Vec<&PageMeta> = metas.iter().collect();
        pages.sort_by(|a, b| a.slug.cmp(&b.slug));
        pages.dedup_by(|a, b| a.slug == b.slug);
        let index_of: HashMap<&str, u32> = pages
            .iter()
            .zip(0u32..)
            .map(|(m, i)| (m.slug.as_str(), i))
            .collect();

        let targets = self.targets_by_key(&pages);
        let links = self.links(&index_of, &targets);

        let mut neighbours: Vec<BTreeSet<u32>> = vec![BTreeSet::new(); pages.len()];
        let mut inbound_by_ref = vec![false; pages.len()];
        let mut inbound = vec![false; pages.len()];
        let edges: Vec<GraphEdge> = links
            .into_iter()
            .map(|((source, target), link)| {
                neighbours[source as usize].insert(target);
                neighbours[target as usize].insert(source);
                inbound[target as usize] = true;
                inbound_by_ref[target as usize] |= link.by_ref;
                GraphEdge {
                    source,
                    target,
                    weight: link.weight,
                    tag_only: !link.by_ref,
                }
            })
            .collect();

        let nodes = pages
            .iter()
            .enumerate()
            .map(|(i, m)| GraphNode {
                slug: m.slug.clone(),
                title: m.title.clone(),
                kind: m.kind,
                tag: inbound[i] && !inbound_by_ref[i],
                degree: u32::try_from(neighbours[i].len()).unwrap_or(u32::MAX),
            })
            .collect();
        PageGraph { nodes, edges }
    }

    /// `Ref` / `Tag` key → the pages answering to it, built once.
    /// Several pages can answer to one key (`#foo` reaches both the
    /// page titled "Foo" and the page slugged `foo`), the same way the
    /// backlinks panel shows that block on both.
    fn targets_by_key(&self, pages: &[&PageMeta]) -> HashMap<TargetKey, Vec<u32>> {
        let mut targets: HashMap<TargetKey, Vec<u32>> = HashMap::new();
        for (meta, i) in pages.iter().zip(0u32..) {
            for key in name_keys_for_page(meta, &self.claims) {
                if !matches!(key, TargetKey::Ref(_) | TargetKey::Tag(_)) {
                    continue;
                }
                let slot = targets.entry(key).or_default();
                if !slot.contains(&i) {
                    slot.push(i);
                }
            }
        }
        targets
    }

    /// Walk each citing page's indexed blocks and aggregate per pair.
    fn links(
        &self,
        index_of: &HashMap<&str, u32>,
        targets: &HashMap<TargetKey, Vec<u32>>,
    ) -> BTreeMap<(u32, u32), Link> {
        let mut links: BTreeMap<(u32, u32), Link> = BTreeMap::new();
        // Per block: which targets it hits, and whether by `[[ref]]`.
        let mut hit: BTreeMap<u32, bool> = BTreeMap::new();
        for (page_slug, block_ids) in &self.by_page {
            let Some(&source) = index_of.get(page_slug.as_str()) else {
                continue;
            };
            for block_id in block_ids {
                let Some(entry) = self.by_block.get(block_id) else {
                    continue;
                };
                hit.clear();
                for key in &entry.keys {
                    let by_ref = matches!(key, TargetKey::Ref(_));
                    for &target in targets.get(key).into_iter().flatten() {
                        if target != source {
                            *hit.entry(target).or_default() |= by_ref;
                        }
                    }
                }
                for (&target, &by_ref) in &hit {
                    let link = links.entry((source, target)).or_default();
                    link.weight += 1;
                    link.by_ref |= by_ref;
                }
            }
        }
        links
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use chrono::NaiveDate;
    use outl_core::hlc::HlcGenerator;
    use outl_core::id::ActorId;
    use outl_core::property::PropValue;
    use outl_core::workspace::Workspace;

    use crate::backlinks_index::build_backlink_index;
    use crate::block::append_block;
    use crate::graph::{GraphEdge, PageGraph};
    use crate::page::{list_all, open_journal, open_or_create, set_property, PageKind, ALIAS_KEY};

    struct Fixture {
        w: Workspace,
        hlc: HlcGenerator,
    }

    impl Fixture {
        fn new() -> Self {
            let actor = ActorId::new();
            Fixture {
                w: Workspace::open_in_memory(actor).unwrap(),
                hlc: HlcGenerator::new(actor),
            }
        }

        fn page(&mut self, slug: &str, title: &str) -> outl_core::id::NodeId {
            open_or_create(&mut self.w, &self.hlc, slug, title, PageKind::Page).unwrap()
        }

        fn block(&mut self, page: outl_core::id::NodeId, text: &str) {
            append_block(&mut self.w, &self.hlc, Some(page), Some(text)).unwrap();
        }

        fn graph(&self) -> PageGraph {
            build_backlink_index(&self.w, Path::new("/tmp/outl-graph-test"))
                .page_graph(&list_all(&self.w))
        }
    }

    fn idx(g: &PageGraph, slug: &str) -> u32 {
        g.nodes
            .iter()
            .position(|n| n.slug == slug)
            .unwrap_or_else(|| panic!("no node {slug}")) as u32
    }

    fn edge_between(g: &PageGraph, from: &str, to: &str) -> Option<GraphEdge> {
        let (s, t) = (idx(g, from), idx(g, to));
        g.edges
            .iter()
            .copied()
            .find(|e| e.source == s && e.target == t)
    }

    #[test]
    fn every_mention_spelling_is_one_edge() {
        let spellings = [
            "[[Target Page]]",
            "[[target]]",
            "[[tp-alias]]",
            "#target",
            "![[target]]",
        ];
        for spelling in spellings {
            let mut f = Fixture::new();
            let target = f.page("target", "Target Page");
            set_property(
                &mut f.w,
                &f.hlc,
                target,
                ALIAS_KEY,
                Some(PropValue::Text("tp-alias".into())),
            )
            .unwrap();
            let src = f.page("src", "src");
            f.block(src, &format!("see {spelling}"));
            let g = f.graph();
            assert_eq!(g.edges.len(), 1, "{spelling}: {:?}", g.edges);
            let e = edge_between(&g, "src", "target").expect(spelling);
            assert_eq!(e.weight, 1);
            assert_eq!(e.tag_only, spelling.starts_with('#'), "{spelling}");
        }
    }

    #[test]
    fn a_journal_date_ref_links_to_the_journal() {
        let mut f = Fixture::new();
        open_journal(
            &mut f.w,
            &f.hlc,
            NaiveDate::from_ymd_opt(2026, 7, 20).unwrap(),
        )
        .unwrap();
        let src = f.page("src", "src");
        f.block(src, "met on [[2026-07-20]]");
        let g = f.graph();
        let e = edge_between(&g, "src", "2026-07-20").expect("journal edge");
        assert_eq!(e.weight, 1);
        assert_eq!(
            g.nodes[idx(&g, "2026-07-20") as usize].kind,
            PageKind::Journal
        );
    }

    #[test]
    fn a_shadowed_alias_goes_to_the_page_that_owns_the_name() {
        let mut f = Fixture::new();
        let a = f.page("a", "a");
        set_property(
            &mut f.w,
            &f.hlc,
            a,
            ALIAS_KEY,
            Some(PropValue::Text("Bee".into())),
        )
        .unwrap();
        f.page("bee", "Bee");
        let src = f.page("src", "src");
        f.block(src, "[[Bee]]");
        let g = f.graph();
        assert!(edge_between(&g, "src", "bee").is_some());
        assert!(edge_between(&g, "src", "a").is_none(), "{:?}", g.edges);
    }

    #[test]
    fn self_dangling_and_namespace_only_mentions_make_no_edge() {
        let mut f = Fixture::new();
        let os = f.page("os", "os");
        f.block(os, "I am [[os]]");
        let src = f.page("src", "src");
        f.block(src, "[[ghost-page]] and [[os/linux]] and #nope");
        let g = f.graph();
        assert!(g.edges.is_empty(), "{:?}", g.edges);
        assert_eq!(g.nodes.len(), 2, "a dangling ref gets no node");
        assert!(g.nodes.iter().all(|n| n.degree == 0 && !n.tag));
    }

    #[test]
    fn weight_counts_blocks_and_tag_only_needs_every_block_to_be_a_tag() {
        let mut f = Fixture::new();
        f.page("t", "t");
        f.page("r", "r");
        let src = f.page("src", "src");
        f.block(src, "#t once");
        f.block(src, "#t twice [[r]]");
        f.block(src, "#r and [[r]] in one block");
        let g = f.graph();
        let t = edge_between(&g, "src", "t").unwrap();
        assert_eq!((t.weight, t.tag_only), (2, true));
        let r = edge_between(&g, "src", "r").unwrap();
        assert_eq!((r.weight, r.tag_only), (2, false));
        assert!(g.nodes[idx(&g, "t") as usize].tag);
        assert!(!g.nodes[idx(&g, "r") as usize].tag);
        assert!(!g.nodes[idx(&g, "src") as usize].tag, "no inbound edge");
    }

    #[test]
    fn a_tag_page_with_one_ref_inbound_is_not_a_tag_page() {
        let mut f = Fixture::new();
        f.page("t", "t");
        let a = f.page("a", "a");
        let b = f.page("b", "b");
        f.block(a, "#t");
        f.block(b, "[[t]]");
        let g = f.graph();
        assert!(!g.nodes[idx(&g, "t") as usize].tag);
    }

    #[test]
    fn degree_counts_distinct_neighbours_in_and_out() {
        let mut f = Fixture::new();
        let a = f.page("a", "a");
        let b = f.page("b", "b");
        let c = f.page("c", "c");
        f.block(a, "[[b]] [[c]]");
        f.block(b, "[[a]]");
        f.block(c, "nothing");
        let g = f.graph();
        let degree = |s: &str| g.nodes[idx(&g, s) as usize].degree;
        assert_eq!((degree("a"), degree("b"), degree("c")), (2, 1, 1));
    }

    #[test]
    fn the_output_is_sorted_and_repeatable() {
        let mut f = Fixture::new();
        let z = f.page("zeta", "zeta");
        let a = f.page("alpha", "alpha");
        let m = f.page("mid", "mid");
        f.block(z, "[[alpha]] [[mid]]");
        f.block(a, "[[zeta]]");
        f.block(m, "#alpha");
        let g = f.graph();
        let slugs: Vec<&str> = g.nodes.iter().map(|n| n.slug.as_str()).collect();
        assert_eq!(slugs, ["alpha", "mid", "zeta"]);
        let pairs: Vec<(u32, u32)> = g.edges.iter().map(|e| (e.source, e.target)).collect();
        let mut sorted = pairs.clone();
        sorted.sort_unstable();
        assert_eq!(pairs, sorted);
        // Reversed input, same graph.
        let mut metas = list_all(&f.w);
        metas.reverse();
        let again =
            build_backlink_index(&f.w, Path::new("/tmp/outl-graph-test")).page_graph(&metas);
        assert_eq!(again, g);
    }

    #[test]
    fn an_empty_workspace_is_an_empty_graph() {
        assert_eq!(Fixture::new().graph(), PageGraph::default());
    }
}

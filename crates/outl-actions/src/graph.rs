//! The page graph: every page is a node, every page that mentions
//! another is an edge.
//!
//! This module owns the **shape** (the DTOs the GUI draws) and the one
//! derived view clients ask for, the local graph around a page
//! ([`PageGraph::neighborhood`]). The edges themselves are a fold over
//! the cached backlinks index, [`crate::BacklinkIndex::page_graph`], so
//! "what links to what" is decided by the same key rule the backlinks
//! panel uses (`crate::backlinks_keys`) and by nothing else.
//!
//! Read-only by construction: nothing here writes to a workspace, and
//! the graph is a projection, never an `Op`.

use std::collections::VecDeque;

use serde::Serialize;

use crate::page::PageKind;

/// One page in the graph.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GraphNode {
    /// The page's slug, the id a client opens it by.
    pub slug: String,
    /// The page's display title.
    pub title: String,
    /// Page or journal.
    pub kind: PageKind,
    /// A "tag page": at least one page links here and **every** page
    /// that does links only by `#tag`.
    ///
    /// Decided here rather than in a client so the colour a node gets
    /// cannot depend on which client draws it.
    pub tag: bool,
    /// Distinct neighbours, in and out together, over the **whole**
    /// graph. [`PageGraph::neighborhood`] keeps this value, so a node is
    /// the same size in the local view as in the global one.
    pub degree: u32,
}

/// One link between two pages, by index into [`PageGraph::nodes`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct GraphEdge {
    /// The citing page.
    pub source: u32,
    /// The cited page.
    pub target: u32,
    /// Distinct blocks on `source` that mention `target`.
    pub weight: u32,
    /// Every one of those blocks mentions `target` only as a `#tag`.
    pub tag_only: bool,
}

/// The page graph, ready for the wire: nodes sorted by slug, edges
/// sorted by `(source, target)`, so two calls over the same workspace
/// return the same bytes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct PageGraph {
    /// Every page.
    pub nodes: Vec<GraphNode>,
    /// Every page-to-page link, self-mentions excluded.
    pub edges: Vec<GraphEdge>,
}

/// The deepest local graph a client can ask for. Three hops already
/// reaches most of a real workspace through its journals, so a deeper
/// "local" view would just be the global one, slower.
const MAX_NEIGHBORHOOD_DEPTH: u8 = 3;

impl PageGraph {
    /// The local graph around `slug`: every page within `depth` hops,
    /// links followed in either direction, and every edge between two
    /// pages that made it in.
    ///
    /// `depth` is clamped to `1..=MAX_NEIGHBORHOOD_DEPTH`. An unknown
    /// `slug` gives an empty graph, never an error: the page may have
    /// been deleted between the click and the fetch. Nodes keep their
    /// global order and fields; indices are remapped into the result.
    pub fn neighborhood(&self, slug: &str, depth: u8) -> PageGraph {
        let Some(focus) = self.nodes.iter().position(|n| n.slug == slug) else {
            return PageGraph::default();
        };
        let depth = depth.clamp(1, MAX_NEIGHBORHOOD_DEPTH);
        let mut adjacent: Vec<Vec<usize>> = vec![Vec::new(); self.nodes.len()];
        for e in &self.edges {
            let (s, t) = (e.source as usize, e.target as usize);
            adjacent[s].push(t);
            adjacent[t].push(s);
        }
        let mut hops: Vec<Option<u8>> = vec![None; self.nodes.len()];
        hops[focus] = Some(0);
        let mut queue = VecDeque::from([focus]);
        while let Some(at) = queue.pop_front() {
            let here = hops[at].unwrap_or(0);
            if here == depth {
                continue;
            }
            for &next in &adjacent[at] {
                if hops[next].is_none() {
                    hops[next] = Some(here + 1);
                    queue.push_back(next);
                }
            }
        }
        self.induced(|i| hops[i].is_some())
    }

    /// The graph without its journal pages and every edge touching one,
    /// for a client that hides journals.
    ///
    /// `keep` survives even when it is a journal, so a local graph around
    /// a day keeps its own centre. Run it **before**
    /// [`PageGraph::neighborhood`], never after: walking first counts hops
    /// through a journal the user asked not to see, and hiding it then
    /// leaves every page reached only through it as a dot linked to
    /// nothing.
    pub fn without_journals(&self, keep: Option<&str>) -> PageGraph {
        self.induced(|i| {
            let n = &self.nodes[i];
            n.kind != PageKind::Journal || keep == Some(n.slug.as_str())
        })
    }

    /// The nodes `keep` says yes to, in their order, and every edge
    /// between two of them, indices remapped.
    fn induced(&self, keep: impl Fn(usize) -> bool) -> PageGraph {
        let mut remap: Vec<Option<u32>> = vec![None; self.nodes.len()];
        let mut nodes = Vec::new();
        for (old, node) in self.nodes.iter().enumerate() {
            if keep(old) {
                remap[old] = Some(nodes.len() as u32);
                nodes.push(node.clone());
            }
        }
        let edges = self
            .edges
            .iter()
            .filter_map(|e| {
                let source = remap.get(e.source as usize).copied().flatten()?;
                let target = remap.get(e.target as usize).copied().flatten()?;
                Some(GraphEdge {
                    source,
                    target,
                    ..*e
                })
            })
            .collect();
        PageGraph { nodes, edges }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(slug: &str) -> GraphNode {
        GraphNode {
            slug: slug.into(),
            title: slug.into(),
            kind: PageKind::Page,
            tag: false,
            degree: 0,
        }
    }

    fn edge(source: u32, target: u32) -> GraphEdge {
        GraphEdge {
            source,
            target,
            weight: 1,
            tag_only: false,
        }
    }

    /// a -> b -> c -> d -> e, plus x isolated and y -> a.
    fn chain() -> PageGraph {
        let slugs = ["a", "b", "c", "d", "e", "x", "y"];
        PageGraph {
            nodes: slugs.iter().map(|s| node(s)).collect(),
            edges: vec![edge(0, 1), edge(1, 2), edge(2, 3), edge(3, 4), edge(6, 0)],
        }
    }

    fn slugs(g: &PageGraph) -> Vec<&str> {
        g.nodes.iter().map(|n| n.slug.as_str()).collect()
    }

    fn assert_indices_valid(g: &PageGraph) {
        for e in &g.edges {
            assert!((e.source as usize) < g.nodes.len(), "{e:?}");
            assert!((e.target as usize) < g.nodes.len(), "{e:?}");
        }
    }

    #[test]
    fn depth_one_is_direct_neighbours_both_directions() {
        let local = chain().neighborhood("a", 1);
        assert_eq!(slugs(&local), ["a", "b", "y"]);
        assert_indices_valid(&local);
        assert_eq!(local.edges, vec![edge(0, 1), edge(2, 0)]);
    }

    #[test]
    fn depth_two_and_three_walk_further() {
        assert_eq!(slugs(&chain().neighborhood("a", 2)), ["a", "b", "c", "y"]);
        let three = chain().neighborhood("a", 3);
        assert_eq!(slugs(&three), ["a", "b", "c", "d", "y"]);
        assert_indices_valid(&three);
        assert_eq!(three.edges.len(), 4);
    }

    #[test]
    fn depth_is_clamped() {
        let g = chain();
        assert_eq!(g.neighborhood("a", 0), g.neighborhood("a", 1));
        assert_eq!(g.neighborhood("a", 200), g.neighborhood("a", 3));
    }

    #[test]
    fn an_unknown_focus_is_an_empty_graph() {
        assert_eq!(chain().neighborhood("ghost", 2), PageGraph::default());
    }

    #[test]
    fn an_isolated_focus_is_just_itself() {
        let local = chain().neighborhood("x", 3);
        assert_eq!(slugs(&local), ["x"]);
        assert!(local.edges.is_empty());
    }

    /// a -> j (journal) -> b, a -> c, j -> d (journal).
    fn through_a_journal() -> PageGraph {
        let mut g = PageGraph {
            nodes: ["a", "b", "c", "d", "j"].iter().map(|s| node(s)).collect(),
            edges: vec![edge(0, 4), edge(4, 1), edge(0, 2), edge(4, 3)],
        };
        g.nodes[3].kind = PageKind::Journal;
        g.nodes[4].kind = PageKind::Journal;
        g
    }

    #[test]
    fn without_journals_drops_them_and_their_edges() {
        let g = through_a_journal().without_journals(None);
        assert_eq!(slugs(&g), ["a", "b", "c"]);
        assert_indices_valid(&g);
        assert_eq!(g.edges, vec![edge(0, 2)]);
    }

    #[test]
    fn without_journals_keeps_the_focus_even_when_it_is_one() {
        let g = through_a_journal().without_journals(Some("j"));
        assert_eq!(slugs(&g), ["a", "b", "c", "j"]);
        assert_eq!(g.edges.len(), 3);
    }

    #[test]
    fn without_journals_is_unchanged_when_there_are_none() {
        assert_eq!(chain().without_journals(None), chain());
    }

    /// The order is the point: hiding journals after the walk kept `b`,
    /// reached only through the journal, as a dot linked to nothing.
    #[test]
    fn a_local_graph_without_journals_never_walks_through_one() {
        let local = through_a_journal()
            .without_journals(Some("a"))
            .neighborhood("a", 3);
        assert_eq!(slugs(&local), ["a", "c"]);
        assert_eq!(local.edges, vec![edge(0, 1)]);
    }

    #[test]
    fn the_wire_shape() {
        let mut g = chain();
        g.nodes[1].kind = PageKind::Journal;
        g.nodes[2].tag = true;
        let json = serde_json::to_value(&g).unwrap();
        assert_eq!(json["nodes"][1]["kind"], "journal");
        assert_eq!(json["edges"][0]["tag_only"], false);
    }
}

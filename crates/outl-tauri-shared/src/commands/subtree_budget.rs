//! The per-reply subtree node budget `page_backlinks` spends, split out of
//! `page_backlinks.rs` to keep it under the size ratchet.

use outl_actions::OutlineNode;

/// Spends [`super::page_backlinks::SUBTREE_NODE_BUDGET`] in display order, **as a prefix**: the
/// first hit whose subtree does not fit closes the budget for it and
/// every hit after, so what a reader sees is "rows from the top have
/// their children, rows below do not" and never a gap in the middle.
pub(super) struct SubtreeBudget {
    left: usize,
    open: bool,
}

impl SubtreeBudget {
    pub(super) fn new(nodes: usize) -> Self {
        Self {
            left: nodes,
            open: true,
        }
    }

    /// Take `nodes` out of the budget, or close it. Counting is a read
    /// of an `Arc` the index already holds: nothing is allocated for a
    /// hit that is turned away.
    pub(super) fn admit(&mut self, nodes: usize) -> bool {
        if self.open && nodes <= self.left {
            self.left -= nodes;
            true
        } else {
            self.open = false;
            false
        }
    }
}

/// Nodes in a forest, the node itself included.
pub(super) fn node_count(nodes: &[OutlineNode]) -> usize {
    nodes.iter().map(|n| 1 + node_count(&n.children)).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_budget_is_a_prefix_not_a_best_fit() {
        let mut b = SubtreeBudget::new(10);
        assert!(b.admit(4));
        assert!(b.admit(6), "exactly the remainder fits");
        assert!(!b.admit(1), "spent");
        let mut b = SubtreeBudget::new(10);
        assert!(b.admit(4));
        assert!(!b.admit(7), "does not fit");
        assert!(!b.admit(1), "and a smaller one behind it is not let past");
    }
}

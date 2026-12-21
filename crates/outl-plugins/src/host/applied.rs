//! What an applied turn left behind: the pages it changed and the ops it wrote.

use std::collections::HashSet;

use outl_core::hlc::Hlc;
use outl_core::id::NodeId;
use outl_core::op::op_node;
use outl_core::workspace::Workspace;

use crate::model::HostIntent;

use super::project::is_page_node;

/// Pages a turn changed, in first-seen order, without repeats.
#[derive(Default)]
pub(super) struct Touched {
    order: Vec<NodeId>,
    seen: HashSet<NodeId>,
}

impl Touched {
    pub(super) fn add(&mut self, page: Option<NodeId>) {
        if let Some(page) = page {
            if self.seen.insert(page) {
                self.order.push(page);
            }
        }
    }

    /// Only pages still in the tree: a deleted page has no content to write.
    pub(super) fn live(self, workspace: &Workspace) -> Vec<NodeId> {
        self.order
            .into_iter()
            .filter(|&p| workspace.tree().parent(p) == Some(NodeId::root()))
            .collect()
    }
}

/// The page root at or above `node`, `None` for a node outside every page.
pub(super) fn enclosing_page(workspace: &Workspace, node: NodeId) -> Option<NodeId> {
    let mut cur = node;
    loop {
        if is_page_node(workspace, cur) {
            return Some(cur);
        }
        cur = workspace.tree().parent(cur)?;
    }
}

/// The ops this turn appended: the trailing ops of the log past `marker` that
/// the marker's actor wrote. The workspace was held for the whole apply, so
/// nothing of the user's sits among them; a peer op that arrived later has
/// another actor.
pub(super) struct OwnOps {
    pub ts: Vec<Hlc>,
    pub nodes: HashSet<NodeId>,
}

pub(super) fn own_ops_since(workspace: &Workspace, marker: Hlc) -> OwnOps {
    let log = workspace.log();
    let mut own = OwnOps {
        ts: Vec::new(),
        nodes: HashSet::new(),
    };
    for i in (0..log.len()).rev() {
        let Some(lo) = log.get(i) else { continue };
        if lo.ts <= marker {
            break;
        }
        if lo.actor == marker.actor {
            own.ts.push(lo.ts);
            own.nodes.extend(op_node(&lo.op));
        }
    }
    own
}

pub(super) fn parse_node(s: &str) -> Option<NodeId> {
    s.parse::<ulid::Ulid>().ok().map(NodeId)
}

/// The intent's wire name, for the skipped-intent line.
pub(super) fn kind(intent: &HostIntent) -> &'static str {
    match intent {
        HostIntent::EditText { .. } => "edit-text",
        HostIntent::CreateUnder { .. } => "create-under",
        HostIntent::CreateAfter { .. } => "create-after",
        HostIntent::Move { .. } => "move",
        HostIntent::ToggleTodo { .. } => "toggle-todo",
        HostIntent::Delete { .. } => "delete",
        HostIntent::EnsurePage { .. } => "ensure-page",
        HostIntent::InstantiateTemplate { .. } => "instantiate-template",
        HostIntent::AppendTree { .. } => "append-tree",
        HostIntent::SetProp { .. } => "set-prop",
    }
}

//! Which intents of a turn are still about the thing the plugin saw.
//!
//! The JS side runs with no workspace lock, so the user can edit while a
//! command waits on the network. An intent is a *write against a value the
//! plugin read earlier*: applying it blindly overwrites what the user typed in
//! between. This module compares each intent's target, as the turn's snapshot
//! saw it, with the live workspace, and says which intents to drop.
//!
//! Every verdict of a turn is computed **before** any intent of the turn is
//! applied, in one pass over the live workspace. Judging each intent right
//! before it runs would let the plugin's own earlier intents look like user
//! edits (a toggle followed by an edit of the same block would skip the edit).

use std::collections::{HashMap, HashSet};
use std::str::FromStr;

use outl_actions::page;
use outl_actions::todo::split_todo;
use outl_core::id::NodeId;
use outl_core::workspace::Workspace;

use crate::manifest::PluginManifest;
use crate::model::{BlockView, HostIntent, MoveTarget, PropTarget, TurnOutput};
use crate::permission::PermissionSet;

use super::ledger::StepWrites;
use super::project::{is_page_node, page_slug_of};
use super::turn::TurnSnapshot;

/// What happens to one intent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Verdict {
    /// Apply it.
    Apply,
    /// The approved permissions do not cover it. Carries the permission name.
    Denied(String),
    /// The target changed (or went away) since the snapshot. Carries why.
    Stale(String),
    /// The step's turn reached a hard limit: nothing it asked for is applied.
    Abandoned,
}

/// One plugin turn's intents, with the permissions they run under.
pub(super) struct Step {
    pub plugin_id: String,
    pub perms: PermissionSet,
    pub intents: Vec<HostIntent>,
    /// What the step did with `ctx.writes`, for the rejected-write ledger.
    pub writes: StepWrites,
    /// Set when the turn reached a hard limit: the line the user reads. Every
    /// intent of the step is then recorded as abandoned and none is applied.
    pub abandoned: Option<String>,
}

impl Step {
    /// The line for a turn that reached a hard limit, taken off its output.
    pub(super) fn take_limit(turn: &mut TurnOutput, m: &PluginManifest) -> Option<String> {
        turn.limit_hit.take().map(|hit| hit.message(&m.id, &m.name))
    }
}

/// A block as it is right now, shaped like the snapshot's [`BlockView`].
struct Live {
    raw: String,
    todo: Option<String>,
    body: String,
    parent: Option<String>,
    page: String,
}

/// One verdict per intent of every step, in order.
pub(super) fn judge(
    workspace: &Workspace,
    snapshot: &TurnSnapshot,
    steps: &[Step],
) -> Vec<Vec<Verdict>> {
    let mut wanted: HashSet<&str> = HashSet::new();
    let mut parents_of_deleted: HashSet<NodeId> = HashSet::new();
    for step in steps.iter().filter(|s| s.abandoned.is_none()) {
        for intent in &step.intents {
            for id in addressed_blocks(intent) {
                wanted.insert(id);
            }
            if let HostIntent::Delete { node } = intent {
                parents_of_deleted.extend(parse(node));
            }
        }
    }
    let seen: HashMap<&str, &BlockView> = snapshot
        .read_model()
        .blocks
        .iter()
        .filter(|b| wanted.contains(b.id.as_str()))
        .map(|b| (b.id.as_str(), b))
        .collect();
    let seen_children = children_in_snapshot(snapshot, &parents_of_deleted);
    let live_children = children_in_workspace(workspace, &parents_of_deleted);

    let mut pages_now: HashMap<&str, Option<NodeId>> = HashMap::new();
    let mut ctx = Ctx {
        workspace,
        snapshot,
        seen,
        seen_children,
        live_children,
        pages_now: &mut pages_now,
    };
    steps
        .iter()
        .map(|step| {
            step.intents
                .iter()
                .map(|intent| {
                    if step.abandoned.is_some() {
                        return Verdict::Abandoned;
                    }
                    let needed = intent.required_permission();
                    if !step.perms.check(&needed) {
                        return Verdict::Denied(needed.to_string());
                    }
                    match ctx.stale(intent) {
                        Some(why) => Verdict::Stale(why),
                        None => Verdict::Apply,
                    }
                })
                .collect()
        })
        .collect()
}

/// Block ids an intent rewrites or lands on. Every id [`Ctx::block`] is asked
/// about has to be here: one that is missing reads as "not in the snapshot" and
/// is never stale.
fn addressed_blocks(intent: &HostIntent) -> Vec<&str> {
    match intent {
        HostIntent::EditText { node, .. }
        | HostIntent::ToggleTodo { node }
        | HostIntent::Delete { node } => vec![node.as_str()],
        HostIntent::Move { node, target } => {
            let mut ids = vec![node.as_str()];
            ids.extend(target_block(target));
            ids
        }
        HostIntent::AppendTree { target, .. } => target_block(target).into_iter().collect(),
        HostIntent::CreateUnder { parent, .. } => vec![parent.as_str()],
        HostIntent::CreateAfter { after, .. } => vec![after.as_str()],
        HostIntent::InstantiateTemplate { under, .. } => vec![under.as_str()],
        HostIntent::SetProp {
            target: PropTarget::Block { block },
            ..
        } => vec![block.as_str()],
        HostIntent::EnsurePage { .. }
        | HostIntent::SetProp {
            target: PropTarget::Page { .. },
            ..
        } => Vec::new(),
    }
}

/// The block a target names, if it names one rather than a page.
fn target_block(target: &MoveTarget) -> Option<&str> {
    match target {
        MoveTarget::ToParent { to_parent } => Some(to_parent),
        MoveTarget::ToPage { .. } => None,
    }
}

/// Children of each wanted parent, as the snapshot's read model lists them.
fn children_in_snapshot<'a>(
    snapshot: &'a TurnSnapshot,
    parents: &HashSet<NodeId>,
) -> HashMap<NodeId, HashSet<&'a str>> {
    let mut out: HashMap<NodeId, HashSet<&str>> = HashMap::new();
    if parents.is_empty() {
        return out;
    }
    for b in &snapshot.read_model().blocks {
        if let Some(p) = b.parent.as_deref().and_then(parse) {
            if parents.contains(&p) {
                out.entry(p).or_default().insert(b.id.as_str());
            }
        }
    }
    out
}

/// Children of each wanted parent right now, filtered the way the read model
/// filters (no page roots, no node without text) so the two sets compare.
fn children_in_workspace(
    workspace: &Workspace,
    parents: &HashSet<NodeId>,
) -> HashMap<NodeId, HashSet<String>> {
    let mut out: HashMap<NodeId, HashSet<String>> = HashMap::new();
    if parents.is_empty() {
        return out;
    }
    for (node, parent, _) in workspace.tree().iter_nodes() {
        if parents.contains(&parent)
            && !is_page_node(workspace, node)
            && workspace.block_text(node).is_some()
        {
            out.entry(parent).or_default().insert(node.to_string());
        }
    }
    out
}

struct Ctx<'a, 'b> {
    workspace: &'a Workspace,
    snapshot: &'a TurnSnapshot,
    seen: HashMap<&'a str, &'a BlockView>,
    seen_children: HashMap<NodeId, HashSet<&'a str>>,
    live_children: HashMap<NodeId, HashSet<String>>,
    /// What each slug resolves to now, asked once per slug per turn:
    /// `find_by_slug` scans the root's children.
    pages_now: &'b mut HashMap<&'a str, Option<NodeId>>,
}

impl<'a> Ctx<'a, '_> {
    /// Why `intent` must not run, or `None` when it may.
    fn stale(&mut self, intent: &'a HostIntent) -> Option<String> {
        match intent {
            HostIntent::EditText { node, text } => self.block(node, |seen, live| {
                let unchanged = seen.todo == live.todo && seen.text == live.body;
                (!unchanged && live.raw != *text).then(|| "its text".to_string())
            }),
            HostIntent::ToggleTodo { node } => self.block(node, |seen, live| {
                (seen.todo != live.todo).then(|| "its todo state".to_string())
            }),
            HostIntent::Delete { node } => {
                let id = parse(node);
                let seen_kids = id.and_then(|id| self.seen_children.get(&id));
                let live_kids = id.and_then(|id| self.live_children.get(&id));
                self.block(node, |seen, live| {
                    if seen.todo != live.todo || seen.text != live.body {
                        Some("its text".to_string())
                    } else if seen.parent != live.parent || seen.page != live.page {
                        Some("its parent".to_string())
                    } else if !same_ids(seen_kids, live_kids) {
                        Some("its children".to_string())
                    } else {
                        None
                    }
                })
            }
            HostIntent::Move { node, target } => self
                .block(node, |seen, live| {
                    (seen.parent != live.parent || seen.page != live.page)
                        .then(|| "its parent".to_string())
                })
                .or_else(|| self.target_page(target)),
            HostIntent::SetProp { target, key, .. } => match target {
                PropTarget::Block { block } => {
                    let key = key.trim();
                    let now = parse(block).and_then(|id| {
                        self.workspace
                            .tree()
                            .property(id, key)
                            .and_then(|v| super::props::snapshot_value(key, v))
                    });
                    self.block(block, |seen, _| {
                        (seen.props.get(key).cloned() != now)
                            .then(|| format!("its `{key}` property"))
                    })
                }
                PropTarget::Page { page } => self.page(page),
            },
            HostIntent::EnsurePage { slug } => self.page(slug),
            HostIntent::AppendTree { target, .. } => self.target_page(target),
            // Only liveness: `create_under` writes its `Create` op before
            // `edit_text` notices a trashed parent, which would leave junk.
            HostIntent::CreateUnder { parent, .. } => self.alive(parent),
            HostIntent::CreateAfter { after, .. } => self.alive(after),
            HostIntent::InstantiateTemplate { under, .. } => self.alive(under),
        }
    }

    /// Run `check` against the block's snapshot and live shapes. A block the
    /// snapshot saw alive that is missing or trashed now is stale; one the
    /// snapshot did not see (or saw trashed) is left to the action's own
    /// liveness check.
    fn block(
        &self,
        id: &str,
        check: impl FnOnce(&BlockView, &Live) -> Option<String>,
    ) -> Option<String> {
        let seen = *self.seen.get(id)?;
        if seen.page.is_empty() {
            return None;
        }
        let Some(live) = parse(id).and_then(|n| self.live(n)) else {
            return Some(format!("block {id} is gone"));
        };
        check(seen, &live).map(|what| format!("block {id} changed ({what})"))
    }

    fn live(&self, node: NodeId) -> Option<Live> {
        let ws = self.workspace;
        let raw = ws.block_text(node)?;
        let page = page_slug_of(ws, node)?;
        let parent = ws.tree().parent(node)?;
        let (todo, body) = split_todo(&raw);
        let parent =
            (parent != NodeId::root() && parent != NodeId::trash() && !is_page_node(ws, parent))
                .then(|| parent.to_string());
        Some(Live {
            todo: todo.map(|t| t.as_str().to_string()),
            body: body.to_string(),
            raw,
            parent,
            page,
        })
    }

    fn target_page(&mut self, target: &'a MoveTarget) -> Option<String> {
        match target {
            MoveTarget::ToPage { to_page } => self.page(to_page),
            MoveTarget::ToParent { to_parent } => self.alive(to_parent),
        }
    }

    /// A block the snapshot saw alive must still be.
    fn alive(&self, id: &str) -> Option<String> {
        self.block(id, |_, _| None)
    }

    /// A slug the snapshot resolved to a page must resolve to that page now.
    fn page(&mut self, slug: &'a str) -> Option<String> {
        let seen = *self.snapshot.page_ids().get(slug)?;
        let workspace = self.workspace;
        let now = *self
            .pages_now
            .entry(slug)
            .or_insert_with(|| page::find_by_slug(workspace, slug));
        (now != Some(seen)).then(|| format!("page `{slug}` changed or is gone"))
    }
}

fn same_ids(seen: Option<&HashSet<&str>>, live: Option<&HashSet<String>>) -> bool {
    let (seen_len, live_len) = (seen.map_or(0, HashSet::len), live.map_or(0, HashSet::len));
    seen_len == live_len
        && live.is_none_or(|live| {
            let seen = seen.expect("equal non-zero lengths");
            live.iter().all(|id| seen.contains(id.as_str()))
        })
}

fn parse(s: &str) -> Option<NodeId> {
    ulid::Ulid::from_str(s).ok().map(NodeId)
}

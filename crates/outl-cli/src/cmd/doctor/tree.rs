//! Checks that need the **materialized tree**, i.e. a booted
//! [`Workspace`].
//!
//! Everything here answers a question the on-disk bytes cannot:
//! "what did the op log actually build?".
//!
//! - [`check_trash`] — how much of the graph is deleted. Today the user
//!   has no way at all to see this: `Delete` is `Move(node, TRASH_ROOT)`
//!   (root `CLAUDE.md` invariant 6), so a deleted block is still in the
//!   tree, just parked under a sentinel that nothing renders.
//! - [`check_unmaterialized_ops`] — node ids the op log mentions that
//!   never landed in the tree.
//! - [`check_projections`] — every page in the tree vs its `.md` on
//!   disk, which is also where the `--repair` plan comes from.

use std::collections::{HashMap, HashSet};

use outl_actions::journal::{survey_page_projections, PageProjectionState};
use outl_core::id::{ActorId, NodeId};
use outl_core::workspace::Workspace;

use super::repair::PageWrite;
use super::{Builder, Plan};

/// Cap on how many individual items each listing names.
const MAX_LISTED: usize = 20;

/// Report what sits in the trash, with a preview.
///
/// The walk, the subtree count and the preview all belong to
/// `outl_actions::trash::list` — the same listing `outl trash list` and
/// the `outl_trash_*` MCP tools render. This used to be its own
/// traversal, which is how the doctor could count 683 blocks that no
/// other surface could name (issue #287).
pub(super) fn check_trash(b: &mut Builder, ws: &Workspace) {
    // `Surface::Cli` because the doctor is a terminal report; a row's
    // refusal therefore carries the `outl` command that resolves it.
    let entries = outl_actions::trash::list(ws, outl_actions::refusal::Surface::Cli);
    if entries.is_empty() {
        b.ok("trash is empty — nothing has been deleted in this workspace");
        return;
    }

    let total: usize = entries.iter().map(|entry| entry.subtree_len).sum();
    b.info(format!(
        "trash holds {total} block(s) across {} top-level deletion(s) — \
         deletes are `Move(node, TRASH_ROOT)`, so nothing was physically removed",
        entries.len()
    ));

    for entry in entries.iter().take(MAX_LISTED) {
        b.info(format!("  trashed {}: {}", entry.node, entry.preview));
    }
    if entries.len() > MAX_LISTED {
        b.info(format!(
            "  … and {} more top-level deletion(s)",
            entries.len() - MAX_LISTED
        ));
    }

    let restorable = entries.iter().filter(|e| e.refusal.is_none()).count();
    b.info(format!(
        "  {restorable} of {} can be put back with `outl trash restore <id>`",
        entries.len()
    ));
}

/// Report names more than one page answers to through `alias::`.
///
/// `by_title` and the resolver ladder pick a deterministic winner for
/// a shared name, but the choice is arbitrary from the user's side —
/// the doctor is where that ambiguity becomes visible. Only names an
/// alias contributed are considered: title-vs-title overlap predates
/// aliases and resolves deterministically without a warning. Silent
/// when no page declares aliases at all.
pub(super) fn check_alias_collisions(b: &mut Builder, ws: &Workspace) {
    use std::collections::BTreeMap;
    let metas = outl_actions::page::list_all(ws);
    if metas.iter().all(|m| m.aliases.is_empty()) {
        return;
    }
    // Lowercased name → distinct owner slugs answering to it. Every
    // name a page answers to counts as a claim (slug, title, alias);
    // a collision is reported only when at least one claim came from
    // an alias.
    let mut claims: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut alias_backed: BTreeMap<String, bool> = BTreeMap::new();
    for meta in &metas {
        for (name, is_alias) in std::iter::once((meta.slug.as_str(), false))
            .chain(std::iter::once((meta.title.as_str(), false)))
            .chain(meta.aliases.iter().map(|a| (a.as_str(), true)))
        {
            let key = name.trim().to_lowercase();
            if key.is_empty() {
                continue;
            }
            let owners = claims.entry(key.clone()).or_default();
            if !owners.iter().any(|o| o == &meta.slug) {
                owners.push(meta.slug.clone());
            }
            let flag = alias_backed.entry(key).or_insert(false);
            *flag |= is_alias;
        }
    }
    let collisions: Vec<(&String, &Vec<String>)> = claims
        .iter()
        .filter(|(name, owners)| owners.len() > 1 && *alias_backed.get(*name).unwrap_or(&false))
        .collect();
    if collisions.is_empty() {
        let with_aliases = metas.iter().filter(|m| !m.aliases.is_empty()).count();
        b.ok(format!(
            "{with_aliases} page(s) declare aliases; every alias name is unique"
        ));
        return;
    }
    for (name, owners) in collisions.iter().take(MAX_LISTED) {
        b.warn(format!(
            "alias \"{name}\" is claimed by {} pages ({}) — refs resolve to the first match",
            owners.len(),
            owners.join(", ")
        ));
    }
    if collisions.len() > MAX_LISTED {
        b.warn(format!(
            "  … and {} more ambiguous alias name(s)",
            collisions.len() - MAX_LISTED
        ));
    }
}

/// Node ids the op log touches that are absent from the materialized
/// tree.
///
/// A node reaches the tree through `Create` or `Move`; an `Edit` /
/// `SetProp` / `SetCollapsed` on a node that never got either is an op
/// whose effect the user will never see. On a healthy workspace this is
/// zero.
/// Who wrote an op for a node the log never placed, and which op it was.
///
/// Both halves are what make the finding actionable. The actor names the
/// device whose log carries the op, which is the device to ask for the
/// `Create` that is missing; the op kind is what the user sees described
/// as having had no effect.
pub(super) struct OpWitness {
    pub actor: ActorId,
    pub kind: &'static str,
}

/// Which node an op names.
///
/// Every variant carries exactly one, so this is total — and it is a
/// function rather than two copies of the `match` because the doctor
/// asks it per op over a 234k-op log, in a pass that also decides
/// which nodes were ever placed.
pub(super) fn node_of(op: &outl_core::op::Op) -> NodeId {
    match op {
        outl_core::op::Op::Move { node, .. }
        | outl_core::op::Op::Edit { node, .. }
        | outl_core::op::Op::SetProp { node, .. }
        | outl_core::op::Op::Create { node, .. }
        | outl_core::op::Op::SetCollapsed { node, .. }
        | outl_core::op::Op::SnoozeRemind { node, .. } => *node,
    }
}

/// The variant name, for a report a human reads.
///
/// Spelled out rather than derived from `Debug`, because `Debug` on
/// `Op::Edit` prints the whole Yrs delta.
pub(super) fn op_kind(op: &outl_core::op::Op) -> &'static str {
    match op {
        outl_core::op::Op::Create { .. } => "Create",
        outl_core::op::Op::Move { .. } => "Move",
        outl_core::op::Op::Edit { .. } => "Edit",
        outl_core::op::Op::SetProp { .. } => "SetProp",
        outl_core::op::Op::SetCollapsed { .. } => "SetCollapsed",
        outl_core::op::Op::SnoozeRemind { .. } => "SnoozeRemind",
    }
}

pub(super) fn check_unmaterialized_ops(
    b: &mut Builder,
    ws: &Workspace,
    op_nodes: &HashSet<NodeId>,
    unplaced: &HashMap<NodeId, OpWitness>,
) {
    if op_nodes.is_empty() {
        return;
    }
    let mut missing: Vec<NodeId> = op_nodes
        .iter()
        .copied()
        // The root and the trash are never in `Tree::nodes`, and the root is a
        // legal `SetProp` target: the synced backlinks view lives there (RFC 0683).
        .filter(|id| *id != NodeId::root() && *id != NodeId::trash() && !ws.tree().contains(*id))
        .collect();
    if missing.is_empty() {
        b.ok(format!(
            "every node the op log touches is in the materialized tree ({} node(s))",
            op_nodes.len()
        ));
        return;
    }
    missing.sort();

    // Two different defects, and the old single line could not be acted
    // on because it described both at once.
    //
    // A node with no `Create` anywhere in the merged log was never
    // built here: the op that would have placed it did not arrive. The
    // peer that wrote the op we *do* hold is the one to ask, so naming
    // that actor is the whole remediation.
    //
    // `Move` is deliberately not evidence of placement — on a node the
    // replica has never seen it is a no-op on the tree, so a node whose
    // only positional op is a `Move` belongs here, not below.
    //
    // A node the log did place and the tree still lacks is a different,
    // worse thing — the replay rejected it — and it is not something a
    // sync pass fixes.
    let (unarrived, rejected): (Vec<NodeId>, Vec<NodeId>) =
        missing.iter().partition(|id| unplaced.contains_key(id));

    if !unarrived.is_empty() {
        b.warn(format!(
            "{} node id(s) carry ops but were never created here — the `Create` that \
             would have placed them never arrived, so those ops had no effect. Run \
             `outl sync` against the device named below; it may still hold them",
            unarrived.len()
        ));
        for id in unarrived.iter().take(MAX_LISTED) {
            match unplaced.get(id) {
                Some(w) => b.warn(format!(
                    "  node {id}: {} written by actor {}",
                    w.kind, w.actor
                )),
                None => b.warn(format!("  node {id}")),
            }
        }
        if unarrived.len() > MAX_LISTED {
            b.warn(format!("  … and {} more", unarrived.len() - MAX_LISTED));
        }
    }

    if !rejected.is_empty() {
        b.warn(format!(
            "{} node id(s) were placed by a `Create` in the op log and are still \
             absent from the materialized tree — the replay rejected them, so a sync \
             pass does not fix this; please report it with the ids below",
            rejected.len()
        ));
        for id in rejected.iter().take(MAX_LISTED) {
            b.warn(format!("  unmaterialized node {id}"));
        }
        if rejected.len() > MAX_LISTED {
            b.warn(format!("  … and {} more", rejected.len() - MAX_LISTED));
        }
    }
}

/// How many paths a grouped finding names before it falls back to a
/// count.
///
/// Five is enough to recognise a pattern ("oh, those are all journals")
/// and few enough that the line still reads as one finding. A grouped
/// line for five or fewer pages therefore names every one of them, so
/// the collapse costs nothing at the scale where a user would have read
/// the whole list anyway.
const STALE_SAMPLE: usize = 5;

/// `, e.g. a.md, b.md (and 835 more; \`--json\` lists every one)` — the
/// tail a grouped finding carries so it points somewhere instead of only
/// counting. The second half is not decoration: the human listing is
/// capped (`print.rs`), so for a page past that cap this tail is the only
/// pointer the user gets.
///
/// A bare count is a dead end: the user cannot tell a systemic rewrite
/// from one odd page, and has nowhere to look. `--json` carries the full
/// list (every stale page is in `repairable` by construction), so this
/// only has to be enough to start.
fn sample_suffix(sample: &[String], total: usize) -> String {
    if sample.is_empty() {
        return String::new();
    }
    let rest = total.saturating_sub(sample.len());
    let more = if rest > 0 {
        format!(" (and {rest} more; `--json` lists every one)")
    } else {
        String::new()
    };
    format!(", e.g. {}{more}", sample.join(", "))
}

/// Compare every page in the tree against its `.md` projection, and
/// record what `--repair` may safely act on.
///
/// Three repairable shapes, and one deliberately-not-repairable one:
///
/// - `.md` absent → the page exists in the op log but was never
///   projected here. Safe to write: nothing on disk to lose.
/// - `.md` present, hash matches its sidecar (a *faithful* projection),
///   but the tree now renders differently → the projection is stale.
///   Safe to rewrite: the on-disk bytes carry no unreconciled edit.
/// - `.md` present, no sidecar, and its bytes equal what the tree
///   renders → only the sidecar is missing. Safe: the `.md` is
///   rewritten byte-identical and the sidecar rebuilt from the tree.
/// - `.md` present, no sidecar, bytes differ from the tree → the file
///   may hold content the log never saw. **Never** repaired here;
///   `outl reconcile` owns the `.md → tree` direction.
///
/// The final call at repair time belongs to
/// `outl_actions::apply_page_md_with_sidecar_if_stale`, which re-runs
/// the faithful/stale test itself. What lives here is detection only —
/// `outl-actions` exposes no dry-run of that decision.
///
/// `log_damaged` comes from the caller's [`super::oplog::OpLogHealth`]: a
/// torn op log replays a truncated tree, which makes every page look like
/// it carries unlogged content. That verdict belongs to the log, not the
/// pages, so the unlogged-content check stands down and the caller's gate
/// reports the recoverable cause instead.
pub(super) fn check_projections(
    b: &mut Builder,
    ws: &Workspace,
    root: &std::path::Path,
    log_damaged: bool,
) -> Plan {
    let mut plan = Plan::default();
    let mut absent = 0usize;
    let mut stale = 0usize;
    let mut sidecar_only = 0usize;
    let mut pending_edit = 0usize;
    let mut ahead = 0usize;
    let mut ahead_lines = 0usize;
    let mut removed_lines = 0usize;
    let mut stale_clean = 0usize;
    let mut stale_clean_sample: Vec<String> = Vec::new();

    for page in survey_page_projections(ws, root, log_damaged) {
        let path = page.path;
        match page.state {
            PageProjectionState::InSync => {}
            PageProjectionState::Absent => {
                absent += 1;
                b.warn(format!(
                    "{}: page `{}` is in the op log but has no `.md` on disk",
                    path.display(),
                    page.slug
                ));
                // Nothing on disk, so nothing to remove. Counting it as
                // a zero keeps the common bulk case — a device that just
                // paired and has the whole graph unprojected — from
                // tripping a guard aimed at deletion.
                plan.reproject
                    .push(PageWrite::additive(page.page_root, path));
            }
            PageProjectionState::Unreadable { error } => {
                b.warn(format!("{}: unreadable: {error}", path.display()));
            }
            // Neither of the next two adds to `plan.reproject`, and that
            // is the point of both: a re-projection stops at the same
            // gate the survey already hit, so offering one would promise
            // a repair the writing pass refuses (root `CLAUDE.md`
            // invariant 8).
            PageProjectionState::MarkdownNotHereYet { reason } => {
                b.warn(format!("{}: {reason}", path.display()));
            }
            PageProjectionState::HashWithheldButClean => {
                b.warn(format!(
                    "{}: its sidecar still carries the withheld-hash sentinel, but the \
                     content it was withheld for is no longer on disk — `outl reconcile` \
                     restamps it; `--repair` cannot (a re-projection stops at the same gate)",
                    path.display()
                ));
            }
            PageProjectionState::SidecarMissingButFaithful => {
                sidecar_only += 1;
                // Byte-identical by precondition — the sidecar is what
                // is missing, not the content.
                plan.rebuild_sidecar
                    .push(PageWrite::additive(page.page_root, path));
            }
            PageProjectionState::SidecarMissingAndDrifted => {
                b.warn(format!(
                    "{}: no sidecar AND content differs from the op log — \
                     `--repair` will not touch it, run `outl reconcile` so the `.md` \
                     is matched back into the log first",
                    path.display()
                ));
            }
            // An external edit is pending. `outl reconcile` owns it;
            // saying it twice as a warning would drown the real signal.
            PageProjectionState::PendingExternalEdit => pending_edit += 1,
            PageProjectionState::SidecarCannotAnswer => {
                // Not "nothing at risk" — "I cannot tell". The write
                // guard declines these, so offering a repair here would
                // be a listing promising something the pass refuses.
                //
                // The wording says what was read, not where the sidecar
                // came from — "written before 0.11" was a claim about
                // provenance this check cannot make (issue #332).
                b.warn(format!(
                    "{}: the `.md` is stale and holds content its sidecar records no text \
                     for, so nothing can say whether the op log knows it — `--repair` \
                     leaves it alone; `outl reconcile` rebuilds the sidecar",
                    path.display()
                ));
            }
            PageProjectionState::AheadOfLog { lines, sample } => {
                ahead += 1;
                ahead_lines += lines;
                b.warn(format!(
                    "{}: `.md` holds {lines} line(s) that exist in no op (e.g. {sample:?}) — \
                     `--repair` will not touch it, run `outl reconcile --ahead-of-log` so they enter \
                     the op log first",
                    path.display(),
                ));
            }
            PageProjectionState::Stale { lines_removed } => {
                stale += 1;
                // Measured before the plan is even offered, because
                // `--repair` printing `708 fixed` after the fact is exactly
                // how 1,426 lines went unnoticed (RFC 0210).
                removed_lines += lines_removed;
                if lines_removed > 0 {
                    // Named individually, always, however many there are.
                    // This is the page where the user has something to
                    // decide, and a count cannot carry that. The pages
                    // that remove nothing are counted instead, and the
                    // asymmetry is the design: a count is enough when
                    // there is nothing to decide, and never enough when
                    // there is.
                    b.warn(format!(
                        "{}: `.md` is a stale projection — the op log renders different content \
                         (re-projecting removes {lines_removed} content line(s) from disk)",
                        path.display()
                    ));
                } else {
                    stale_clean += 1;
                    if stale_clean_sample.len() < STALE_SAMPLE {
                        stale_clean_sample.push(path.display().to_string());
                    }
                }
                plan.reproject.push(PageWrite {
                    page_root: page.page_root,
                    path,
                    lines_removed,
                });
            }
        }
    }

    if ahead > 0 {
        b.warn(format!(
            "{ahead} page(s) hold {ahead_lines} line(s) of content that reached the `.md` but \
             never the op log — they do not sync to other devices, and `--repair` leaves them \
             alone. `outl reconcile --ahead-of-log` is what brings them into the log"
        ));
    }

    if stale_clean > 0 {
        // One line for the whole set, because every page in it carries the
        // same verdict and the same action, and 840 copies of one sentence
        // is how a report with two real findings reads as a broken
        // workspace ([#286](https://github.com/outlmd/outl/issues/286)).
        // Measured on a 2,865-page workspace: 908 warnings, 840 of them
        // this exact sentence with a different path.
        //
        // A stale page is in `plan.reproject` by construction, so
        // `repairable` carries every path and `--json` prints all of them.
        // **The human listing does not**: `print.rs` caps it at `LIST_CAP`,
        // so from the 21st page on, this one line plus `sample_suffix` is
        // the whole human-readable account of that page. That is what the
        // `(and N more; \`--json\` lists every one)` tail exists to say, and
        // it is why "repairable names them anyway" is not an argument for
        // widening this grouping — check that cap before you do.
        b.warn(format!(
            "{stale_clean} page(s) hold a stale `.md` projection that re-projects without \
             removing anything — usually a property reordered or whitespace normalised. \
             `outl doctor --repair` rewrites them{}",
            sample_suffix(&stale_clean_sample, stale_clean)
        ));
    }

    if removed_lines > 0 {
        // The headline the old output never had. `--repair` used to
        // print a page count and nothing about content, so a pass that
        // removed 1,426 lines read as `708 fixed`. Stated in both modes:
        // a read-only run is where the user decides whether to authorise
        // the write at all.
        b.warn(format!(
            "re-projecting the stale page(s) above removes {removed_lines} content line(s) \
             across {} page(s) — read the list before running `--repair`",
            plan.reproject
                .iter()
                .filter(|p| p.lines_removed > 0)
                .count()
        ));
    }

    if pending_edit > 0 {
        b.info(format!(
            "{pending_edit} page(s) carry an unreconciled external edit — run `outl reconcile`"
        ));
    }
    if sidecar_only > 0 {
        b.warn(format!(
            "{sidecar_only} page(s) have a correct `.md` but no sidecar — `--repair` rebuilds them"
        ));
    }
    if absent + stale + sidecar_only == 0 {
        b.ok("every page in the op log has a matching `.md` projection on disk");
    }
    plan
}

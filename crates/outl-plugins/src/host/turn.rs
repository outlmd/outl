//! One plugin turn, split so the JS never runs under a workspace lock.
//!
//! A turn is three steps, and only the first and the last touch a
//! [`Workspace`]:
//!
//! 1. **snapshot**, `&Workspace`: [`TurnSnapshot::capture`] copies out what
//!    the JS will read (and, for the stale-intent check, what it saw).
//! 2. **run**, no workspace: `run_*_turn` executes the plugin's JS against the
//!    snapshot and returns a [`PendingTurn`] holding the intents it emitted.
//!    This is where a plugin waits on the network, so a client holds no lock
//!    here.
//! 3. **apply**, `&mut Workspace`: [`PluginHost::apply_turn`] drops the intents
//!    whose target changed since the snapshot, applies the rest in one batch
//!    (one append per destination, not one fsync per intent), and records
//!    which ops are the plugin's own so the `onOp` sweep never refires on them.
//!
//! `run_command`, `sync_hooks` and the other entry points on `PluginHost` are
//! these three calls back to back, for the clients that can hold the workspace
//! the whole time (TUI, CLI). A client that cannot (the desktop and mobile
//! plugin thread) calls the pieces itself.
//!
//! **If the caller abandons a run** (the workspace it snapshotted is gone, e.g.
//! the user opened another one), it calls [`PluginHost::abandon_turn`] with the
//! pending turn and never applies it: the intents would address another
//! workspace's ids, so they are discarded; the `ctx.storage` writes are still
//! persisted, because the JS already ran and its external side effects
//! happened. Dropping a `PendingTurn` without either call discards both.

use std::collections::HashMap;
use std::path::Path;

use serde_json::{Map, Value};

use outl_core::hlc::{Hlc, HlcGenerator};
use outl_core::id::NodeId;
use outl_core::workspace::Workspace;

use crate::capability::Capability;
use crate::error::{PluginError, Result};
use crate::model::{HostIntent, LogOpView, PageViewResult, ReadLaterEvent, ReadModel, TurnOutput};
use crate::permission::Permission;

use super::applied::{enclosing_page, kind, own_ops_since, parse_node, Touched};
use super::intents::apply_one;
use super::ledger::{drafts, Reason, Rejection, StepWrites};
use super::project::{build_projection, project_op, Projection};
use super::stale::{judge, Step, Verdict};
use super::views::ReadLaterVerdict;
use super::{PluginHost, PluginRun};

/// What the JS of one turn reads, copied out of the workspace.
///
/// Also what the apply step compares the live workspace against: an intent
/// whose target no longer looks like it did here is skipped.
pub struct TurnSnapshot {
    projection: Projection,
    root: Option<std::path::PathBuf>,
}

impl TurnSnapshot {
    /// Copy out the read model (every block, page and template) and the page
    /// roots. O(nodes); take it under the lock and release the lock.
    pub fn capture(workspace: &Workspace) -> Self {
        Self {
            projection: build_projection(workspace),
            root: workspace.root.clone(),
        }
    }

    /// The workspace root this snapshot was taken from (`None` for an
    /// in-memory workspace).
    pub fn root(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    pub(super) fn read_model(&self) -> &ReadModel {
        &self.projection.read_model
    }

    pub(super) fn page_ids(&self) -> &HashMap<String, NodeId> {
        &self.projection.page_ids
    }
}

/// A snapshot for an `onOp` sweep: the ops to dispatch plus where the sweep
/// stops. Made by [`PluginHost::snapshot_hooks`].
pub struct HookSweep {
    snapshot: TurnSnapshot,
    views: Vec<LogOpView>,
    end: SweepEnd,
}

/// Where a sweep leaves the host once its results are applied.
struct SweepEnd {
    /// Log length at the snapshot; every op below it was dispatched or skipped.
    total: usize,
    /// The plugin's own ops the sweep walked past, to forget once it is done.
    passed_own: Vec<Hlc>,
}

/// A turn whose JS has run and whose intents are waiting to be applied.
///
/// Apply it with [`PluginHost::apply_turn`] (or
/// [`PluginHost::apply_read_later`]), or give it up with
/// [`PluginHost::abandon_turn`].
#[must_use = "a pending turn does nothing until it is applied or abandoned"]
pub struct PendingTurn {
    snapshot: TurnSnapshot,
    steps: Vec<Step>,
    /// Logs, notifications, views and the errors of the JS side so far.
    run: PluginRun,
    /// `ctx.storage` writes the turn made, by plugin id, not yet on disk.
    storage: HashMap<String, Map<String, Value>>,
    sweep: Option<SweepEnd>,
    /// A hook threw: the sweep counts as consumed even if it is abandoned, so
    /// a hook that always throws is not dispatched the same ops forever.
    js_failed: bool,
    /// Read-later only: the capture must land as the plain line.
    fallback: bool,
}

impl PendingTurn {
    fn new(snapshot: TurnSnapshot) -> Self {
        Self {
            snapshot,
            steps: Vec::new(),
            run: PluginRun::default(),
            storage: HashMap::new(),
            sweep: None,
            js_failed: false,
            fallback: false,
        }
    }

    /// The workspace root the snapshot was taken from. A caller whose
    /// workspace can be swapped compares it with the live one before applying
    /// and abandons the turn when they differ.
    pub fn root(&self) -> Option<&Path> {
        self.snapshot.root()
    }
}

/// What a page view needs to render, copied out of the workspace.
pub struct PageViewSnapshot {
    plugin_id: String,
    page_type: String,
    page: Value,
    read_model: ReadModel,
}

impl PluginHost {
    // ---- snapshot ---------------------------------------------------------

    /// Snapshot an `onOp` sweep, or `None` when there is nothing to run: no
    /// new op, no loaded plugin holding `op-hook`, or only the plugin's own
    /// ops since the last sweep. In those cases the sweep is already over and
    /// no read model was built.
    pub fn snapshot_hooks(&mut self, workspace: &Workspace) -> Option<HookSweep> {
        let total = workspace.log().len();
        if total <= self.last_seen {
            self.last_seen = total;
            return None;
        }
        let hooked = self.plugins.iter().any(|p| p.has(Capability::OpHook));
        let mut views = Vec::new();
        let mut passed_own = Vec::new();
        for lo in workspace.log().iter().skip(self.last_seen) {
            if self.own_ops.contains(&lo.ts) {
                passed_own.push(lo.ts);
            } else if hooked {
                views.extend(project_op(workspace, lo));
            }
        }
        let end = SweepEnd { total, passed_own };
        if views.is_empty() {
            self.finish_sweep(end);
            return None;
        }
        Some(HookSweep {
            snapshot: TurnSnapshot::capture(workspace),
            views,
            end,
        })
    }

    /// Snapshot what rendering `slug` through `plugin_id` needs.
    ///
    /// `Ok(None)` is "show the normal outline" for the reasons
    /// [`PluginHost::render_page_view`] lists.
    pub fn snapshot_page_view(
        &self,
        workspace: &Workspace,
        plugin_id: &str,
        slug: &str,
    ) -> Result<Option<PageViewSnapshot>> {
        let idx = self.index_of(plugin_id)?;
        if !self.plugins[idx].has(Capability::PageView) {
            return Ok(None);
        }
        let Some(mut snap) = super::project::project_page(workspace, slug) else {
            return Ok(None);
        };
        // Which form the client will draw, so a view can skip HTML nobody will
        // see. A client that can run a rich transformer has a webview; the
        // TUI and `outl plugin view` do not declare it.
        snap.json["form"] = if self
            .client_caps
            .contains(&Capability::ContentTransformerRich)
        {
            "rich"
        } else {
            "text"
        }
        .into();
        let Some(page_type) = snap.page_type else {
            return Ok(None);
        };
        let declared = self.plugins[idx]
            .manifest
            .contributes
            .page_views
            .iter()
            .any(|v| v.page_type.trim().eq_ignore_ascii_case(&page_type));
        if !declared {
            return Ok(None);
        }
        // Only a page whose `type::` a plugin declared gets here, so the
        // O(blocks) snapshot is paid for a page that renders, never per open.
        Ok(Some(PageViewSnapshot {
            plugin_id: plugin_id.to_string(),
            page_type,
            page: snap.json,
            read_model: build_projection(workspace).read_model,
        }))
    }

    // ---- run --------------------------------------------------------------

    /// Run one command's JS against `snapshot`. No workspace is touched.
    ///
    /// A throw is an `Err` and there is nothing to apply; what the handler
    /// wrote to `ctx.storage` before throwing is still persisted, as it always
    /// was. On success the storage writes wait for the apply.
    pub fn run_command_turn(
        &mut self,
        snapshot: TurnSnapshot,
        plugin_id: &str,
        command_id: &str,
        args: Option<&Value>,
    ) -> Result<PendingTurn> {
        let idx = self.index_of(plugin_id)?;
        let mut pending = PendingTurn::new(snapshot);
        self.prepare_turn_over(idx, &pending.storage);
        let turn = {
            let p = &mut self.plugins[idx];
            let config = p.config.clone();
            p.engine
                .run_command(command_id, args, pending.snapshot.read_model(), &config)
        };
        self.settle_storage(idx, &mut pending.storage, turn.is_err());
        let turn = turn.map_err(|e| PluginError::Engine(e.to_string()))?;
        self.collect_step(idx, turn, &mut pending);
        Ok(pending)
    }

    /// Dispatch the sweep's ops to every `op-hook` plugin. No workspace is
    /// touched. A hook that throws becomes a line in the run's errors.
    pub fn run_hooks_turn(&mut self, sweep: HookSweep) -> PendingTurn {
        let HookSweep {
            snapshot,
            views,
            end,
        } = sweep;
        let mut pending = PendingTurn::new(snapshot);
        pending.sweep = Some(end);
        let hooked: Vec<usize> = (0..self.plugins.len())
            .filter(|&i| self.plugins[i].has(Capability::OpHook))
            .collect();
        for view in &views {
            for &i in &hooked {
                self.prepare_turn_over(i, &pending.storage);
                let turn = {
                    let p = &mut self.plugins[i];
                    let config = p.config.clone();
                    p.engine
                        .dispatch_op(view, pending.snapshot.read_model(), &config)
                };
                self.settle_storage(i, &mut pending.storage, turn.is_err());
                match turn {
                    Ok(turn) => self.collect_step(i, turn, &mut pending),
                    Err(e) => {
                        pending
                            .run
                            .errors
                            .push(format!("{}: {e}", self.plugins[i].manifest.id));
                        pending.js_failed = true;
                    }
                }
            }
        }
        pending
    }

    /// Hand a prepared capture to every read-later plugin. No workspace is
    /// touched. Settle it with [`PluginHost::apply_read_later`].
    pub fn run_read_later_turn(
        &mut self,
        snapshot: TurnSnapshot,
        event: &ReadLaterEvent,
    ) -> Result<PendingTurn> {
        let event_json = serde_json::to_value(event)?;
        let handlers: Vec<usize> = (0..self.plugins.len())
            .filter(|&i| {
                self.plugins[i].has(Capability::CaptureReadLater)
                    && self.plugins[i].engine.has_read_later_handler()
            })
            .collect();
        let mut pending = PendingTurn::new(snapshot);
        if handlers.is_empty() {
            pending.fallback = true;
            return Ok(pending);
        }
        for i in handlers {
            self.prepare_turn_over(i, &pending.storage);
            let turn = {
                let p = &mut self.plugins[i];
                let config = p.config.clone();
                p.engine
                    .dispatch_read_later(&event_json, pending.snapshot.read_model(), &config)
            };
            self.settle_storage(i, &mut pending.storage, turn.is_err());
            match turn {
                Ok(turn) => self.collect_step(i, turn, &mut pending),
                Err(e) => {
                    tracing::warn!(plugin = %self.plugins[i].manifest.id, "read-later hook failed: {e}");
                    // A hook that threw after emitting intents has them
                    // dropped, so a retry cannot double-apply them. The
                    // earlier handlers' writes go down with them: report
                    // those as abandoned now, and keep each step's ack, which
                    // commits with its storage.
                    self.ledger_append(drafts(&pending.steps, None));
                    for step in &mut pending.steps {
                        step.intents.clear();
                        step.writes.written_off();
                    }
                    pending.fallback = true;
                    break;
                }
            }
        }
        Ok(pending)
    }

    /// Render a page view against its snapshot. No workspace is touched, and
    /// a view has no apply step, so its `ctx.storage` writes persist here.
    pub fn run_page_view_turn(&mut self, snap: PageViewSnapshot) -> Result<Option<PageViewResult>> {
        let idx = self.index_of(&snap.plugin_id)?;
        self.prepare_turn(idx);
        let config = self.plugins[idx].config.clone();
        let produced = self.plugins[idx].engine.render_page_view(
            &snap.page_type,
            &snap.page,
            &snap.read_model,
            &config,
        );
        self.finish_turn(idx);
        let Some(json) = produced.map_err(|e| PluginError::Engine(e.to_string()))? else {
            return Ok(None);
        };
        Ok(Some(serde_json::from_str::<PageViewResult>(&json)?))
    }

    // ---- apply ------------------------------------------------------------

    /// Apply a pending turn to `workspace`.
    ///
    /// Intents whose target changed since the snapshot are skipped, each as a
    /// line in [`PluginRun::errors`] and not counted in `applied`; the rest run
    /// in one batch. A failure to persist the batch is also an error line.
    /// Records the turn's own ops, fills [`PluginRun::touched_pages`], and
    /// persists the `ctx.storage` writes the turn made.
    ///
    /// Call it with the workspace the snapshot came from: the caller checks
    /// [`PendingTurn::root`] and abandons otherwise.
    pub fn apply_turn(
        &mut self,
        workspace: &mut Workspace,
        hlc: &HlcGenerator,
        pending: PendingTurn,
    ) -> PluginRun {
        let PendingTurn {
            snapshot,
            steps,
            mut run,
            storage,
            sweep,
            ..
        } = pending;

        let verdicts = judge(workspace, &snapshot, &steps);
        let mut touched = Touched::default();
        // A block that moves or is deleted leaves its page; the ops that
        // follow only name where it landed.
        for (step, step_verdicts) in steps.iter().zip(&verdicts) {
            for (intent, verdict) in step.intents.iter().zip(step_verdicts) {
                if let (
                    Verdict::Apply,
                    HostIntent::Move { node, .. } | HostIntent::Delete { node },
                ) = (verdict, intent)
                {
                    if let Some(id) = parse_node(node) {
                        touched.add(enclosing_page(workspace, id));
                    }
                }
            }
        }

        // Every op the plugin writes has a ts above this one.
        let marker = hlc.next();
        // What did not land, per intent, for the `ctx.writes` ledger.
        let mut rejections: Vec<Vec<Option<Rejection>>> = Vec::with_capacity(steps.len());
        {
            let mut batch = workspace.begin_batch();
            for (step, step_verdicts) in steps.iter().zip(&verdicts) {
                let mut row = Vec::with_capacity(step.intents.len());
                for (intent, verdict) in step.intents.iter().zip(step_verdicts) {
                    let id = &step.plugin_id;
                    row.push(match verdict {
                        Verdict::Denied(perm) => {
                            run.errors.push(format!("{id}: denied `{perm}` for intent"));
                            Some(Rejection::new(Reason::Denied, format!("denied `{perm}`")))
                        }
                        Verdict::Stale(why) => {
                            run.errors.push(format!(
                                "{id}: skipped `{}`: {why} while the plugin ran",
                                kind(intent)
                            ));
                            Some(Rejection::new(
                                Reason::Stale,
                                format!("{why} while the plugin ran"),
                            ))
                        }
                        Verdict::Apply => match apply_one(&mut batch, hlc, intent) {
                            Ok(()) => {
                                run.applied += 1;
                                None
                            }
                            Err(e) => {
                                run.errors.push(format!("{id}: {e}"));
                                Some(Rejection::new(Reason::Failed, e.to_string()))
                            }
                        },
                    });
                }
                rejections.push(row);
            }
            if let Err(e) = batch.commit() {
                run.errors
                    .push(format!("plugin ops were applied but not persisted: {e}"));
            }
        }

        // The ledger append goes first and without the ack, then storage, then
        // the ack: a crash in between redelivers a report, never loses one.
        self.ledger_append(drafts(&steps, Some(&rejections)));

        let own = own_ops_since(workspace, marker);
        for &node in &own.nodes {
            touched.add(enclosing_page(workspace, node));
        }
        run.touched_pages = touched.live(workspace);

        if let Some(end) = sweep {
            self.finish_sweep(end);
        }
        self.own_ops.extend(own.ts);
        for (id, kv) in &storage {
            self.write_storage(id, kv);
        }
        self.ledger_ack(&steps);
        run
    }

    /// Apply a read-later turn and decide what the capture becomes.
    ///
    /// [`ReadLaterVerdict::Fallback`] when no plugin handled it, **any** hook
    /// threw, or the intents they emitted did not all apply (none emitted,
    /// denied, failed, stale): the capture then lands as the plain line, never
    /// lost. An extra line is recoverable, a missing one is not. The run is
    /// returned too, for its `touched_pages`.
    pub fn apply_read_later(
        &mut self,
        workspace: &mut Workspace,
        hlc: &HlcGenerator,
        pending: PendingTurn,
    ) -> (ReadLaterVerdict, PluginRun) {
        let fallback = pending.fallback;
        let run = self.apply_turn(workspace, hlc, pending);
        for e in &run.errors {
            tracing::warn!("read-later: {e}");
        }
        let verdict = if fallback || run.applied == 0 || !run.errors.is_empty() {
            ReadLaterVerdict::Fallback
        } else {
            ReadLaterVerdict::Handled
        };
        (verdict, run)
    }

    /// Give a pending turn up without applying it.
    ///
    /// Its intents are discarded, but its `ctx.storage` writes are persisted:
    /// the JS already ran and may have made external writes (HTTP) that the
    /// plugin records there, and the host's storage dir is its own, so it
    /// never lands in the other workspace. An `onOp` sweep is **not**
    /// advanced, so the same ops are dispatched again next time. The exception
    /// is a sweep in which a hook threw: that counts as consumed, or a hook
    /// that always throws would be handed the same ops on every sweep.
    ///
    /// A plugin that used `ctx.writes` in the turn gets every intent back as an
    /// `abandoned` entry, and its ack is committed, as its storage is.
    pub fn abandon_turn(&mut self, pending: PendingTurn) {
        self.ledger_append(drafts(&pending.steps, None));
        for (id, kv) in &pending.storage {
            self.write_storage(id, kv);
        }
        self.ledger_ack(&pending.steps);
        if let (true, Some(end)) = (pending.js_failed, pending.sweep) {
            self.finish_sweep(end);
        }
    }

    // ---- internals --------------------------------------------------------

    /// Move the sweep cursor past what a sweep covered and forget the
    /// plugin's own ops it walked over.
    fn finish_sweep(&mut self, end: SweepEnd) {
        self.last_seen = self.last_seen.max(end.total);
        for ts in &end.passed_own {
            self.own_ops.remove(ts);
        }
    }

    /// [`PluginHost::prepare_turn`], then override the plugin's KV with the
    /// writes earlier steps of this turn made and have not persisted yet, so a
    /// later step sees them.
    fn prepare_turn_over(&mut self, idx: usize, deferred: &HashMap<String, Map<String, Value>>) {
        self.prepare_turn(idx);
        let p = &mut self.plugins[idx];
        if let Some(kv) = deferred.get(&p.manifest.id) {
            let enabled = p.perms.check(&Permission::StorageLocal);
            p.engine.set_storage(enabled, kv.clone());
        }
    }

    /// Take what the step wrote to `ctx.storage`. A step that threw persists it
    /// now (the next `prepare_turn` would discard it); one that returned holds
    /// it until the apply.
    fn settle_storage(
        &mut self,
        idx: usize,
        deferred: &mut HashMap<String, Map<String, Value>>,
        threw: bool,
    ) {
        let Some(kv) = self.plugins[idx].engine.take_dirty_storage() else {
            return;
        };
        let id = self.plugins[idx].manifest.id.clone();
        if threw {
            self.write_storage(&id, &kv);
            deferred.remove(&id);
        } else {
            deferred.insert(id, kv);
        }
    }

    /// File one plugin's output into the pending turn.
    fn collect_step(&self, idx: usize, mut turn: TurnOutput, pending: &mut PendingTurn) {
        let p = &self.plugins[idx];
        let writes = StepWrites::from_turn(&mut turn, self.ledger_visible(&p.manifest.id));
        pending.run.logs.extend(turn.logs);
        pending.run.notifications.extend(turn.notifications);
        if p.has(Capability::UiRender) {
            pending.run.views.extend(turn.views);
        }
        pending.steps.push(Step {
            plugin_id: p.manifest.id.clone(),
            perms: p.perms.clone(),
            intents: turn.intents,
            writes,
        });
    }
}

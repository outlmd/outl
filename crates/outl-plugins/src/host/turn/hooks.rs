//! The two turns that hand one capture to several plugins: the `onOp` sweep and
//! a read-later capture. Part of [`super`]; split out to keep that file small.

use std::collections::HashSet;

use crate::capability::Capability;
use crate::error::Result;
use crate::model::ReadLaterEvent;
use crate::runtime::EngineError;

use super::super::ledger::drafts;
use super::super::PluginHost;
use super::{HookSweep, PendingTurn, TurnSnapshot};

impl PluginHost {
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
            .filter(|&i| self.plugins[i].has(Capability::OpHook) && !self.is_paused(i))
            .collect();
        // A plugin the engine stopped, paused or lost keeps no place in the
        // rest of the sweep: each op it was fed would cost a whole budget on
        // the one plugin thread, or one more line saying the same thing.
        let mut benched: HashSet<usize> = HashSet::new();
        for view in &views {
            for &i in &hooked {
                if benched.contains(&i) || self.is_paused(i) {
                    continue;
                }
                self.prepare_turn_over(i, &pending.storage);
                let turn = {
                    let p = &mut self.plugins[i];
                    let config = p.config.clone();
                    p.engine
                        .dispatch_op(view, pending.snapshot.read_model(), &config)
                };
                self.settle_storage(i, &mut pending.storage, turn.is_err());
                let cut_off = match &turn {
                    Ok(t) => t.limit_hit.is_some(),
                    Err(e) => matches!(
                        e,
                        EngineError::Limit(_) | EngineError::Paused(_) | EngineError::Crashed(_)
                    ),
                };
                if cut_off {
                    benched.insert(i);
                }
                match turn {
                    Ok(turn) => self.collect_step(i, turn, &mut pending),
                    Err(e) => {
                        let line = self.hook_error(i, &e);
                        pending.run.errors.push(line);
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
                    && !self.is_paused(i)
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
                    tracing::warn!(plugin = %self.plugins[i].manifest.id, "read-later hook failed: {}", self.hook_error(i, &e));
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
}

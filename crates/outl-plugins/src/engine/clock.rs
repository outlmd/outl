//! The clock a plugin turn runs against, and the first line of every native.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use boa_engine::error::EngineError as BoaError;
use boa_engine::{js_string, JsError, JsResult, JsValue};

use crate::limits::{self, LimitHit, TurnKind};

use super::EngineShared;

/// The clock of one turn.
#[derive(Clone, Copy)]
pub(super) struct ActiveTurn {
    kind: TurnKind,
    budget: Duration,
    /// `None` only when the budget is too large to add to `Instant`.
    deadline: Option<Instant>,
}

impl EngineShared {
    /// Start the clock for a turn of `kind` and forget the last turn's hit.
    pub(super) fn start_turn(&mut self, kind: TurnKind) {
        let budget = self
            .budgets
            .get(&kind)
            .copied()
            .unwrap_or_else(|| limits::budget(kind));
        self.turn = Some(ActiveTurn {
            kind,
            budget,
            deadline: Instant::now().checked_add(budget),
        });
        self.meter.reset();
        self.net_wait = Duration::ZERO;
        self.hit = None;
    }

    /// `Err` once the turn has reached a limit: the one it reached before, or
    /// the clock if that ran out since. Called first by every host call.
    pub(super) fn check(&mut self) -> Result<(), LimitHit> {
        self.check_after(Duration::ZERO)
    }

    /// [`check`](Self::check) with `grace` allowed past the deadline. The
    /// sticky hit is never excused.
    pub(super) fn check_after(&mut self, grace: Duration) -> Result<(), LimitHit> {
        if let Some(hit) = &self.hit {
            return Err(hit.clone());
        }
        if let Some(t) = self.turn {
            let due = t.deadline.and_then(|d| d.checked_add(grace));
            if due.is_some_and(|d| Instant::now() >= d) {
                return Err(self.stop(LimitHit::turn_time(t.kind, t.budget)));
            }
        }
        Ok(())
    }

    /// The turn is over: the limit it reached, or the clock if it ran out
    /// since the last host call. A turn that ends by itself after its deadline
    /// is as stopped as one a host call cut short.
    pub(super) fn finish_turn(&mut self) -> Option<LimitHit> {
        let _ = self.check();
        self.hit.take()
    }

    /// Count one promise job, after the same check a host call makes.
    pub(super) fn charge_job(&mut self) -> Result<(), LimitHit> {
        self.check()?;
        self.meter.charge_job().map_err(|hit| self.stop(hit))
    }

    /// Boa ends a script that reaches one of its own caps with an error JS
    /// cannot catch. That is a stop, not a bug in the plugin's code: left as a
    /// script error, an endless loop would never count toward the pause.
    pub(super) fn note_runtime_limit(&mut self, e: &JsError) {
        if let Some(BoaError::RuntimeLimit(limit)) = e.as_engine() {
            if self.hit.is_none() {
                self.stop(LimitHit::runtime(*limit));
            }
        }
    }

    fn stop(&mut self, hit: LimitHit) -> LimitHit {
        self.hit = Some(hit.clone());
        hit
    }

    /// How long the turn has left; a fetch is cut to this.
    pub(super) fn time_left(&self) -> Duration {
        self.turn
            .and_then(|t| t.deadline)
            .map_or(Duration::MAX, |d| {
                d.saturating_duration_since(Instant::now())
            })
    }
}

/// What a plugin sees when a host call stops it. The sticky hit is what the
/// host reads; this only has to end the JS.
pub(super) fn limit_error(hit: &LimitHit) -> JsError {
    JsError::from_opaque(JsValue::from(js_string!(hit.to_string())))
}

/// First line of every native: refuse once the turn is over its limits, before
/// anything is borrowed or evaluated.
pub(super) fn guard(shared: &Rc<RefCell<EngineShared>>) -> JsResult<()> {
    shared.borrow_mut().check().map_err(|hit| limit_error(&hit))
}

/// [`guard`] for the calls that save `ctx.storage`: see
/// [`limits::STORAGE_GRACE`].
pub(super) fn guard_save(shared: &Rc<RefCell<EngineShared>>) -> JsResult<()> {
    shared
        .borrow_mut()
        .check_after(limits::STORAGE_GRACE)
        .map_err(|hit| limit_error(&hit))
}

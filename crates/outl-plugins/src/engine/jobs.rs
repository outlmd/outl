//! The promise-job queue of a plugin turn, with a budget.
//!
//! Boa's default executor runs jobs until its queues are empty, so a promise
//! that schedules itself again (`const spin = () => Promise.resolve().then(spin)`)
//! never returns and the plugin thread with it. This executor counts every
//! job against [`crate::limits::MAX_JOBS_PER_TURN`] and checks the turn's clock
//! between jobs, and stops with the sticky hit that every host call then
//! reports too.
//!
//! The plugin sandbox has no timers, so timeout, interval, async and
//! finalization jobs are dropped on arrival instead of kept.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use boa_engine::job::{GenericJob, Job, JobExecutor, PromiseJob};
use boa_engine::{Context, JsResult};

use super::{limit_error, EngineShared};

enum Queued {
    Promise(PromiseJob),
    Generic(GenericJob),
}

/// See the module docs.
pub(super) struct BudgetedJobs {
    shared: Rc<RefCell<EngineShared>>,
    queue: RefCell<VecDeque<Queued>>,
}

impl BudgetedJobs {
    pub(super) fn new(shared: Rc<RefCell<EngineShared>>) -> Self {
        Self {
            shared,
            queue: RefCell::new(VecDeque::new()),
        }
    }
}

impl BudgetedJobs {
    /// Forget what a turn left behind, so it cannot run inside the next one.
    pub(super) fn clear(&self) {
        self.queue.borrow_mut().clear();
    }
}

impl JobExecutor for BudgetedJobs {
    fn enqueue_job(self: Rc<Self>, job: Job, _context: &mut Context) {
        let queued = match job {
            Job::PromiseJob(j) => Queued::Promise(j),
            Job::GenericJob(j) => Queued::Generic(j),
            _ => return,
        };
        self.queue.borrow_mut().push_back(queued);
    }

    fn run_jobs(self: Rc<Self>, context: &mut Context) -> JsResult<()> {
        loop {
            // Popped before the job runs: the job may enqueue more.
            let Some(job) = self.queue.borrow_mut().pop_front() else {
                return Ok(());
            };
            // Not held across the job: the job's host calls borrow it too.
            let charged = self.shared.borrow_mut().charge_job();
            if let Err(hit) = charged {
                self.queue.borrow_mut().clear();
                return Err(limit_error(&hit));
            }
            let ran = match job {
                Queued::Promise(j) => j.call(context),
                Queued::Generic(j) => j.call(context),
            };
            if let Err(e) = ran {
                self.shared.borrow_mut().note_runtime_limit(&e);
                self.queue.borrow_mut().clear();
                return Err(e);
            }
            context.clear_kept_objects();
        }
    }
}

//! What waits for the first frame, and what is allowed to wait for it.
//!
//! A cold launch has two consumers of the same CPU and the same disk: the
//! work the user is waiting for (open the workspace, paint today's
//! journal) and the work that makes the app a *synced* app (bind the iroh
//! endpoint, start the filesystem watcher, load the plugin host, take a
//! backup, sweep orphan `.md`, re-persist the boot cache). The second set
//! is not optional and not urgent, and every item in it used to start the
//! moment the workspace was published — which on a phone is the same
//! moment the webview is laying out the first screen.
//!
//! So this gate exists, and the rule it encodes is narrow: **deferred
//! means deferred until the user has something on screen, never
//! cancelled.**
//!
//! # Why a deadline is not a nicety
//!
//! The painted signal comes from the webview, over IPC. A webview that
//! failed to load, a frontend built before this signal existed, a
//! `boot_mark` lost to a reload mid-boot — each leaves the signal
//! unsent, and without a deadline that is an app that syncs with nobody,
//! silently, forever. That is the failure mode root `CLAUDE.md`
//! invariant 10 item 2 names: "degrades gracefully" is a claim until the
//! path is written down and reachable.
//!
//! [`FirstPaintGate::arm_deadline`] is that path. It is armed by the
//! client at boot, next to the opener, so the gate cannot be constructed
//! without one in review.
//!
//! # Why the callbacks run on their own thread
//!
//! `painted()` is called from a Tauri command, i.e. the IPC thread. The
//! queued work spawns threads, takes the workspace lock and touches the
//! network stack. Running it inline would put all of that in front of
//! the next keystroke the webview sends — the stall this gate exists to
//! move, relocated one layer up rather than removed (invariant 9).
//!
//! # The one job that may leave early
//!
//! A background window (an iOS `BGAppRefreshTask` cold launch) has no
//! painted frame to wait for and about thirty seconds to spend, so the
//! sync start cannot sit behind the paint or the 6 s deadline.
//! [`FirstPaintGate::on_open_or_expedite`] registers a job that
//! [`FirstPaintGate::expedite`] can release early, and **only** that job:
//! the snapshot refresh and the orphan sweep stay on the paint, because a
//! sync needs neither.
//!
//! Two properties keep that from being a way around the memory gate:
//!
//! - **A request made before the job is registered is remembered**, and
//!   the job runs the moment it registers. The client registers it after
//!   the workspace open returned, so "start now" can never mean "start
//!   while the open is replaying" (both peak in the hundreds of MB).
//! - **The job runs exactly once** whichever of the paint, the deadline
//!   and a request gets there first. The queue and the request share one
//!   slot, and taking the job out of it is the guarantee.
//!
//! An expedited job runs **inline, on the thread that asked**. That is
//! only acceptable because the one job registered this way is a channel
//! `send`; a job that blocks does not belong here.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use tracing::{info, warn};

/// One deferred job: a label for the log, and the work.
type Job = (&'static str, Box<dyn FnOnce() + Send + 'static>);

/// The work of a job that [`FirstPaintGate::expedite`] may release early.
type Work = Box<dyn FnOnce() + Send + 'static>;

/// Where an expeditable job waits. The gate's queue and the expedite
/// request both hold a clone, and whoever `take`s the work out runs it:
/// that is the exactly-once guarantee, so it needs no flag of its own.
type Slot = Arc<Mutex<Option<Work>>>;

/// What [`FirstPaintGate::expedite`] found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expedite {
    /// A waiting job was released and has run, on the calling thread.
    Released,
    /// No expeditable job has registered yet. The request is remembered:
    /// the job runs the moment it registers.
    Pending,
    /// Nothing is left to release: the job already ran (the paint, the
    /// deadline or an earlier request), or another caller is running it
    /// right now.
    AlreadyRan,
}

/// Bookkeeping for the jobs registered through
/// [`FirstPaintGate::on_open_or_expedite`].
#[derive(Default)]
struct Expeditable {
    /// Registered and not yet released by a request. A job the paint
    /// already ran stays here with an empty slot until the next request
    /// drains it.
    waiting: Vec<(&'static str, Slot)>,
    /// `expedite()` was called. Sticky: a job registering later runs at once.
    requested: bool,
    /// An expeditable job was registered at some point, which is what
    /// tells "not yet" ([`Expedite::Pending`]) from "already done".
    registered: bool,
}

/// What the gate is holding: jobs not yet released, or the channel that
/// feeds the one worker running them.
enum Gate {
    /// Closed. Jobs accumulate in registration order.
    Closed(Vec<Job>),
    /// Open. A single worker drains this, so a job registered **after**
    /// the gate opened still runs on that one thread, in order.
    ///
    /// This is not a detail. Both clients register their jobs *after*
    /// the open returns, and the deadline can fire before that on a
    /// workspace slow enough to need the gate at all — so "registered
    /// onto an already-open gate" is the ordinary path, not the edge
    /// case. Spawning per job there put four threads on the workspace
    /// mutex at once, which is the contention the gate exists to avoid.
    Open(mpsc::Sender<Job>),
}

/// Runs queued boot work once the client reports a painted frame, or
/// once the deadline elapses — whichever comes first, and exactly once.
pub struct FirstPaintGate {
    state: Mutex<Gate>,
    /// Whether the client's signal (rather than the deadline) opened it.
    /// Reported in the log, because "we waited" and "we gave up waiting"
    /// are different launches and the difference is a bug report.
    by_client: AtomicBool,
    /// Jobs a background window may release before the paint.
    expedite: Mutex<Expeditable>,
}

impl FirstPaintGate {
    /// A closed gate with nothing queued.
    pub fn new() -> Arc<Self> {
        Arc::new(FirstPaintGate {
            state: Mutex::new(Gate::Closed(Vec::new())),
            by_client: AtomicBool::new(false),
            expedite: Mutex::new(Expeditable::default()),
        })
    }

    /// Queue `job` to run when the gate opens, or run it now if it
    /// already has.
    ///
    /// `label` names the work in the log. **Jobs run in registration
    /// order, on one thread**, whether they were queued before the gate
    /// opened or handed to it afterwards — so two of them can never
    /// contend for the workspace mutex against each other.
    pub fn on_open<F>(self: &Arc<Self>, label: &'static str, job: F)
    where
        F: FnOnce() + Send + 'static,
    {
        let mut state = self.lock_state();
        match &mut *state {
            Gate::Closed(jobs) => jobs.push((label, Box::new(job))),
            // Already open: the worker owns the ordering now. A send
            // that fails means the worker is gone (it panicked, or the
            // process is shutting down); running the job inline is the
            // honest fallback, since dropping it would strand sync.
            Gate::Open(tx) => {
                if let Err(mpsc::SendError((label, job))) = tx.send((label, Box::new(job))) {
                    drop(state);
                    warn!("interactive-phase worker is gone; running {label} inline");
                    job();
                }
            }
        }
    }

    /// Like [`Self::on_open`], and the job also runs when
    /// [`Self::expedite`] asks for it before the gate opens.
    ///
    /// The job runs **exactly once**: on the paint, on the deadline, or on
    /// a request, whichever comes first. Without a request this behaves
    /// as `on_open` does, in registration order on the one worker, so the
    /// foreground launch is unchanged.
    ///
    /// A request that arrived before this call is remembered, and the job
    /// runs **now, on the calling thread**. Register only after the
    /// workspace open has returned, and only a job that is a single
    /// `send`: it can run inline here and in [`Self::expedite`].
    pub fn on_open_or_expedite<F>(self: &Arc<Self>, label: &'static str, job: F)
    where
        F: FnOnce() + Send + 'static,
    {
        let slot: Slot = Arc::new(Mutex::new(Some(Box::new(job))));
        let requested = {
            let mut ex = self.lock_expedite();
            ex.registered = true;
            if !ex.requested {
                ex.waiting.push((label, Arc::clone(&slot)));
            }
            ex.requested
        };
        if requested {
            if let Some(work) = take_work(&slot) {
                info!("boot: {label} was requested before it registered; running it now");
                run_inline(label, work);
            }
            return;
        }
        self.on_open(label, move || {
            // `None` means a request got there first and already ran it.
            if let Some(work) = take_work(&slot) {
                work();
            }
        });
    }

    /// Release the jobs registered through [`Self::on_open_or_expedite`]
    /// without waiting for the paint or the deadline.
    ///
    /// Everything registered with plain [`Self::on_open`] keeps waiting.
    /// A released job runs inline on this thread; see the module docs for
    /// why that is only acceptable for a channel `send`. Never panics:
    /// a panicking job is logged and swallowed, because the caller may be
    /// an FFI entry point that must not unwind.
    pub fn expedite(&self) -> Expedite {
        let (waiting, registered) = {
            let mut ex = self.lock_expedite();
            ex.requested = true;
            (std::mem::take(&mut ex.waiting), ex.registered)
        };
        if !registered {
            return Expedite::Pending;
        }
        let mut released = false;
        for (label, slot) in waiting {
            if let Some(work) = take_work(&slot) {
                info!("boot: {label} released before first paint by a background request");
                run_inline(label, work);
                released = true;
            }
        }
        if released {
            Expedite::Released
        } else {
            Expedite::AlreadyRan
        }
    }

    fn lock_expedite(&self) -> std::sync::MutexGuard<'_, Expeditable> {
        match self.expedite.lock() {
            Ok(g) => g,
            Err(e) => e.into_inner(),
        }
    }

    /// Take the state lock, resuming through a poisoned one.
    ///
    /// Poisoning is close to unreachable: jobs run on the worker
    /// thread, outside this lock, so nothing foreign panics under it.
    /// If it happened anyway the state behind it is still a readable
    /// `Gate`, and stranding sync behind a mutex would be the worse
    /// answer.
    fn lock_state(&self) -> std::sync::MutexGuard<'_, Gate> {
        match self.state.lock() {
            Ok(s) => s,
            Err(e) => e.into_inner(),
        }
    }

    /// The client reported a painted frame. Opens the gate.
    ///
    /// Idempotent: a frontend that reports twice (a reload re-runs its
    /// boot sequence) does not re-run the queue.
    pub fn painted(self: &Arc<Self>) {
        self.by_client.store(true, Ordering::Relaxed);
        self.open("first paint");
    }

    /// Open the gate `after` regardless of whether the client reported.
    ///
    /// Call once, at boot. The thread exits as soon as it has opened the
    /// gate; if the client got there first, opening is a no-op.
    pub fn arm_deadline(self: &Arc<Self>, after: Duration) {
        let gate = Arc::clone(self);
        let spawned = std::thread::Builder::new()
            .name("outl-first-paint-deadline".to_string())
            .spawn(move || {
                std::thread::sleep(after);
                if gate.by_client.load(Ordering::Relaxed) {
                    return;
                }
                gate.open("deadline (no painted frame reported)");
            });
        if let Err(e) = spawned {
            // Nothing deferred may be lost to a thread that would not
            // start, so open now and take the stall over the silence.
            warn!("first-paint deadline thread failed to start ({e}); opening gate now");
            self.open("deadline thread unavailable");
        }
    }

    fn open(&self, why: &str) {
        let queued = {
            let mut state = self.lock_state();
            match &mut *state {
                Gate::Closed(jobs) => {
                    let queued = std::mem::take(jobs);
                    // Install the worker's channel **under the same
                    // lock** that drained the queue, so a job arriving
                    // between the two cannot be dropped or reordered
                    // ahead of what was already waiting.
                    match start_worker(queued) {
                        Some((tx, count)) => {
                            *state = Gate::Open(tx);
                            count
                        }
                        None => {
                            // The worker would not start. Leave the gate
                            // closed rather than accepting jobs into a
                            // channel nothing drains.
                            warn!("interactive-phase worker failed to start; gate stays closed");
                            return;
                        }
                    }
                }
                // Already open. Not a warning: the deadline racing a
                // painted frame is the ordinary case.
                Gate::Open(_) => return,
            }
        };
        // Said even when the queue was empty, because that is the
        // interesting case: it means the clients have not registered
        // yet, and everything they register next runs immediately.
        info!("boot: interactive phase opened by {why}, {queued} job(s) waiting");
    }
}

/// Take the work out of a slot, resuming through a poisoned lock. `None`
/// means somebody already took it.
fn take_work(slot: &Slot) -> Option<Work> {
    match slot.lock() {
        Ok(mut g) => g.take(),
        Err(e) => e.into_inner().take(),
    }
}

/// Run `work` on this thread without letting a panic out of it.
fn run_inline(label: &str, work: Work) {
    if catch_unwind(AssertUnwindSafe(work)).is_err() {
        warn!("boot: expedited job {label} panicked");
    }
}

/// Start the one worker that drains every deferred job, seeded with
/// whatever was already queued. Returns its sender and that seed count.
fn start_worker(queued: Vec<Job>) -> Option<(mpsc::Sender<Job>, usize)> {
    let count = queued.len();
    let (tx, rx) = mpsc::channel::<Job>();
    let spawned = std::thread::Builder::new()
        .name("outl-interactive-phase".to_string())
        .spawn(move || {
            for (label, job) in queued.into_iter().chain(rx) {
                let at = std::time::Instant::now();
                job();
                info!(
                    "boot: deferred job {label} started in {}ms",
                    at.elapsed().as_millis()
                );
            }
        });
    match spawned {
        Ok(_) => Some((tx, count)),
        Err(e) => {
            warn!("interactive-phase thread failed to start: {e}");
            None
        }
    }
}

#[cfg(test)]
mod tests;

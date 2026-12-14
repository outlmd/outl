//! Read-later captures on the GUI clients: fetch off-thread, deliver to the
//! plugin, land the line only when nobody took it.
//!
//! A read-later capture is a link the host has to *fetch* before a plugin
//! sees it, and a fetch is up to 60 s of network. So the drain, which runs
//! as a command and holds the workspace lock while it lands each capture,
//! never does it. It hands the capture to [`ReadLaterJobs`] and answers
//! [`ReadLaterVerdict::Keep`]; the file stays in the inbox and counts as
//! pending. One worker thread then fetches and delivers, and records a
//! verdict, and the **next** drain consumes it: `Handled` deletes the file,
//! `Fallback` lands the `text` line through the ordinary land path.
//!
//! Why the verdict is parked rather than acted on by the worker: landing a
//! line needs the host (`&S: AppHost`: commit hooks, backlink index,
//! projection writer), which is borrowed and so cannot move to a thread.
//! The worker can only do what needs no host, and that is everything but
//! the landing.
//!
//! Where the state lives, since it is state crossing a boundary:
//!
//! - **who writes it**: the drain (inserts `Running`, forgets an entry once
//!   its file is gone) and the worker (`Running` to `Done`, or removes on
//!   failure, and notes which asset a running job stored);
//! - **who reads it**: the drain, and a worker deciding whether an asset is
//!   still wanted by a job running beside it;
//! - **a test's own copy**: it is a field of [`ReadLaterJobs`], never a
//!   global, and the handler is a trait so a test needs no plugin thread or
//!   network;
//! - **what cleans it up**: the drain forgets any entry whose file is gone
//!   (a consumed verdict stays until then, so a failed delete re-answers
//!   instead of fetching again, and drains are serialized),
//!   and a job that fails or panics removes its own entry, which is what
//!   makes the capture retry on the next drain instead of waiting forever.
//!
//! **The retry counter is state too.** Without it a link that always fails
//! to deliver (a plugin that throws on load, a host that never answers) is
//! fetched on every drain, forever. It is `<ULID>.attempts` beside the
//! capture (`outl_actions::capture::read_later_attempts`): the worker writes
//! it after a failed or panicked delivery, `verdict_for` reads it, and
//! `remove_capture` deletes it with the capture, so a restart does not reset
//! it and nothing outlives the file it describes. A failure because the
//! workspace was not open yet is not counted, or a slow boot would turn the
//! link into a line after three drains. At
//! [`MAX_READ_LATER_ATTEMPTS`] the answer is `Fallback`: the line lands.
//!
//! **A `Fallback` after a stored article leaves an orphan, and the worker
//! removes it.** `prepare` writes `assets/<hash>.md` before any plugin has
//! looked. When the plugin declines, the file is deleted unless the
//! workspace references it (the plugin answered with `asset_in_use`, asked
//! under the workspace lock) or a job running at the same time stored the
//! same bytes (content addressing). Two Fallbacks racing on one URL can both
//! see the other as holding it and both keep the file; that is a harmless
//! orphan, not a loss. A delivery that fails outright keeps its asset: the
//! next attempt dedupes onto it.
//!
//! Apart from that orphan, nothing in the worker deletes a file. A capture
//! file goes only after the drain acted on a `Handled` or `Fallback` verdict.

use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;

use outl_actions::asset::remove_unreferenced_read_later_asset;
use outl_actions::capture::{
    read_later_attempts, record_read_later_attempt, PendingCapture, ReadLaterVerdict,
    MAX_READ_LATER_ATTEMPTS,
};
use outl_plugins::ReadLaterEvent;
use parking_lot::Mutex;
use tracing::warn;

use crate::first_paint::FirstPaintGate;
use crate::plugin_service::PluginService;
use crate::state::ERR_LOADING;

/// What a delivery decided, and what the plugin thread saw while it held
/// the workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Delivery {
    pub verdict: outl_plugins::ReadLaterVerdict,
    /// Whether the workspace now references the event's asset (a block or a
    /// property mentions it). Asked on the plugin thread because that thread
    /// already holds the workspace lock, so no second lock and no second
    /// request. `false` when the event had no asset.
    pub asset_in_use: bool,
}

/// What the drain needs from whatever handles read-later links, so a test
/// can stand in for the plugin thread.
pub trait ReadLaterHandler: Send + Sync + 'static {
    /// Whether a handler exists, from a cache. **Never blocks**: the drain
    /// calls it on the IPC thread. `None` is "not known yet".
    fn handles_cached(&self) -> Option<bool>;
    /// [`Self::handles_cached`], waiting for the answer. Worker thread only.
    fn handles(&self) -> bool;
    /// Fetch and extract `url` (blocking, up to 60 s). The seam that lets a
    /// test hand over an event without a network.
    fn prepare(
        &self,
        root: &Path,
        capture_id: &str,
        url: &str,
        captured_at_ms: i64,
        journal: &str,
    ) -> ReadLaterEvent {
        outl_plugins::read_later::prepare(root, capture_id, url, captured_at_ms, journal)
    }
    /// Deliver a prepared capture. `Err` means nothing was decided.
    fn deliver(&self, event: ReadLaterEvent) -> Result<Delivery, String>;
}

impl ReadLaterHandler for PluginService {
    fn handles_cached(&self) -> Option<bool> {
        self.read_later_handler_cached()
    }

    fn handles(&self) -> bool {
        self.has_read_later_handler()
    }

    fn deliver(&self, event: ReadLaterEvent) -> Result<Delivery, String> {
        self.read_later(event)
    }
}

/// Called after a worker recorded a verdict, so the client can ask the
/// webview to drain again. Not called on a failure: the retry that follows
/// a failure is the next ordinary drain, and waking on it would loop.
pub type Wake = Arc<dyn Fn() + Send + Sync>;

/// The [`Wake`] both GUI clients install: ask the main webview to drain
/// again, through the same hook a native share extension uses
/// (`@outl/shared/capture` installs `window.__outlCapturesArrived`). A
/// webview that is not there yet or has no hook ignores it, and the next
/// foreground drain picks the verdict up instead.
pub fn webview_drain_wake(app: tauri::AppHandle) -> Wake {
    Arc::new(move || {
        if let Some(win) = tauri::Manager::get_webview_window(&app, "main") {
            let _ = win.eval("window.__outlCapturesArrived && window.__outlCapturesArrived()");
        }
    })
}

enum Job {
    /// In flight. `asset` is what its fetch stored, once it has.
    Running {
        asset: Option<String>,
    },
    Done(ReadLaterVerdict),
}

/// What the worker needs to fetch and deliver one capture.
pub(crate) struct Task {
    path: PathBuf,
    capture_id: String,
    url: String,
    captured_at_ms: i64,
    journal: String,
}

/// The read-later state of one running app: the handler, the verdicts
/// waiting for a drain, and the optional wake.
pub struct ReadLaterJobs {
    handler: Arc<dyn ReadLaterHandler>,
    jobs: Arc<Mutex<HashMap<PathBuf, Job>>>,
    drain: Mutex<()>,
    wake: Option<Wake>,
}

impl ReadLaterJobs {
    pub fn new(handler: Arc<dyn ReadLaterHandler>) -> Self {
        Self {
            handler,
            jobs: Arc::default(),
            drain: Mutex::new(()),
            wake: None,
        }
    }

    /// The jobs backed by the plugin thread.
    pub fn for_plugins(plugins: PluginService) -> Self {
        Self::new(Arc::new(plugins))
    }

    /// Install the callback a worker runs once a verdict is waiting.
    pub fn with_wake(mut self, wake: Wake) -> Self {
        self.wake = Some(wake);
        self
    }

    /// Forget verdicts whose file is gone (deleted by hand, or by another
    /// process), so the table cannot outlive what it describes.
    pub(crate) fn forget_vanished(&self) {
        self.jobs.lock().retain(|path, _| path.exists());
    }

    /// Held for a whole drain, so two drains never interleave: a drain that
    /// listed the inbox before another one deleted a file would otherwise find
    /// the capture again with its verdict already forgotten, and fetch and
    /// deliver it a second time.
    pub(crate) fn serialize_drain(&self) -> parking_lot::MutexGuard<'_, ()> {
        self.drain.lock()
    }

    /// The drain's answer for one read-later capture. Never blocks and
    /// never touches the network: a capture with no verdict yet becomes a
    /// [`Task`] in `started` and answers `Keep`.
    pub(crate) fn verdict_for(
        &self,
        capture: &PendingCapture,
        can_fetch: bool,
        day_slug: impl FnOnce() -> String,
        started: &mut Vec<Task>,
    ) -> ReadLaterVerdict {
        let Some(url) = capture.url() else {
            return ReadLaterVerdict::Fallback;
        };
        let mut jobs = self.jobs.lock();
        match jobs.get(&capture.path) {
            // The verdict stays until the file is gone (`forget_vanished`),
            // so a drain that acted on it but failed to delete the file asks
            // the table again and gets the same answer, never a second fetch.
            Some(Job::Done(verdict)) => return *verdict,
            Some(Job::Running { .. }) => return ReadLaterVerdict::Keep,
            None => {}
        }
        // Persisted beside the file, so a restart does not give a link that
        // never delivers three fresh chances.
        if read_later_attempts(&capture.path) >= MAX_READ_LATER_ATTEMPTS {
            return ReadLaterVerdict::Fallback;
        }
        if self.handler.handles_cached() == Some(false) {
            return ReadLaterVerdict::Fallback;
        }
        if !can_fetch {
            return ReadLaterVerdict::Keep;
        }
        jobs.insert(capture.path.clone(), Job::Running { asset: None });
        started.push(Task {
            path: capture.path.clone(),
            capture_id: capture.id.to_string(),
            url: url.to_string(),
            captured_at_ms: capture.record.captured_at_ms,
            journal: day_slug(),
        });
        ReadLaterVerdict::Keep
    }

    /// Hand `tasks` to one worker thread, started through `gate` when the
    /// host has one so nothing fetches before the first frame.
    pub(crate) fn start(
        &self,
        gate: Option<&Arc<FirstPaintGate>>,
        root: PathBuf,
        tasks: Vec<Task>,
    ) {
        if tasks.is_empty() {
            return;
        }
        let worker = Worker {
            handler: self.handler.clone(),
            jobs: self.jobs.clone(),
            wake: self.wake.clone(),
            root,
        };
        let spawn = move || worker.spawn(tasks);
        match gate {
            // A job on the gate is a `spawn`, not the work: they share one thread.
            Some(gate) => gate.on_open("read-later fetch", spawn),
            None => spawn(),
        }
    }
}

struct Worker {
    handler: Arc<dyn ReadLaterHandler>,
    jobs: Arc<Mutex<HashMap<PathBuf, Job>>>,
    wake: Option<Wake>,
    root: PathBuf,
}

impl Worker {
    fn spawn(self, tasks: Vec<Task>) {
        let paths: Vec<PathBuf> = tasks.iter().map(|t| t.path.clone()).collect();
        let jobs = self.jobs.clone();
        let spawned = thread::Builder::new()
            .name("outl-read-later".into())
            .spawn(move || self.run(tasks));
        if let Err(e) = spawned {
            warn!("read-later worker did not start: {e}");
            let mut jobs = jobs.lock();
            for path in &paths {
                jobs.remove(path);
            }
        }
    }

    fn run(self, tasks: Vec<Task>) {
        for task in tasks {
            let outcome = catch_unwind(AssertUnwindSafe(|| self.fetch_and_deliver(&task)));
            let verdict = match outcome {
                Ok(Ok(verdict)) => Some(verdict),
                Ok(Err(e)) => {
                    warn!("read-later capture stays in the inbox: {e}");
                    // Not the link's fault: the workspace was still opening.
                    if e != ERR_LOADING {
                        count_failed_attempt(&task.path);
                    }
                    None
                }
                Err(_) => {
                    warn!("read-later worker panicked; the capture stays in the inbox");
                    count_failed_attempt(&task.path);
                    None
                }
            };
            let mut jobs = self.jobs.lock();
            match verdict {
                Some(verdict) => {
                    jobs.insert(task.path, Job::Done(verdict));
                    drop(jobs);
                    if let Some(wake) = &self.wake {
                        wake();
                    }
                }
                // No entry means the next drain starts it again.
                None => {
                    jobs.remove(&task.path);
                }
            }
        }
    }

    fn fetch_and_deliver(&self, task: &Task) -> Result<ReadLaterVerdict, String> {
        if !self.handler.handles() {
            return Ok(ReadLaterVerdict::Fallback);
        }
        let event = self.handler.prepare(
            &self.root,
            &task.capture_id,
            &task.url,
            task.captured_at_ms,
            &task.journal,
        );
        let asset = event.asset_path.clone();
        self.note_asset(&task.path, asset.as_deref());
        let delivery = self.handler.deliver(event)?;
        match delivery.verdict {
            outl_plugins::ReadLaterVerdict::Handled => Ok(ReadLaterVerdict::Handled),
            outl_plugins::ReadLaterVerdict::Fallback => {
                if let (Some(asset), false) = (asset, delivery.asset_in_use) {
                    self.release_orphan(&task.path, &asset);
                }
                Ok(ReadLaterVerdict::Fallback)
            }
        }
    }

    /// Record what this job's fetch stored, so a job running beside it that
    /// stored the same bytes does not delete them from under it.
    fn note_asset(&self, path: &Path, asset: Option<&str>) {
        if let Some(Job::Running { asset: slot }) = self.jobs.lock().get_mut(path) {
            *slot = asset.map(str::to_string);
        }
    }

    /// Delete the article a declined capture stored, unless another running
    /// job holds the same file. The table lock is held across the delete so
    /// a job cannot register the asset between the check and the removal.
    fn release_orphan(&self, path: &Path, asset: &str) {
        let jobs = self.jobs.lock();
        let held = jobs.iter().any(|(other, job)| {
            other.as_path() != path && matches!(job, Job::Running { asset: Some(a) } if a == asset)
        });
        if held {
            return;
        }
        if let Err(e) = remove_unreferenced_read_later_asset(&self.root, asset) {
            warn!("read-later: could not remove the orphan article {asset}: {e}");
        }
    }
}

fn count_failed_attempt(capture: &Path) {
    if let Err(e) = record_read_later_attempt(capture) {
        warn!("read-later: could not record a failed attempt: {e}");
    }
}

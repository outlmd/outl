//! Shared fixtures for the read-later drain tests: a `ReadLaterHandler` the
//! test steers (so no plugin thread and no network), a host over it, and the
//! small helpers both test files use.

#![allow(dead_code)]

use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

use outl_actions::capture::inbox_in_workspace;
use outl_actions::SyncTransport;
use outl_core::hlc::HlcGenerator;
use outl_core::id::ActorId;
use outl_core::workspace::Workspace;
use outl_exec::RuntimeRegistry;
use outl_plugins::{ReadLaterEvent, ReadLaterVerdict};
use outl_tauri_shared::capture_inbox::{drain_capture_dir, CaptureDrainDto};
use outl_tauri_shared::host::AppHost;
use outl_tauri_shared::read_later::{Delivery, ReadLaterHandler, ReadLaterJobs};
use parking_lot::Mutex;
use tempfile::TempDir;
use walkdir::WalkDir;

/// A link the strict fetch policy refuses without touching the network, so
/// `prepare` returns an error event whether or not the build can fetch.
pub const URL: &str = "http://127.0.0.1:9/article";

/// What the fake handler does on its next `deliver`.
pub enum Step {
    Verdict(ReadLaterVerdict),
    /// A verdict, with the workspace referencing the event's asset.
    InUse(ReadLaterVerdict),
    Fail,
    Panic,
}

pub struct Fake {
    pub cached: Option<bool>,
    pub handles: bool,
    pub steps: Mutex<VecDeque<Step>>,
    /// When set, `deliver` blocks on it: the drain must not.
    pub hold: Mutex<Option<Receiver<()>>>,
    pub delivered: Mutex<Vec<ReadLaterEvent>>,
    /// When set, `prepare` stores this file under the root and reports it
    /// as the article, instead of fetching.
    pub asset: Mutex<Option<String>>,
}

impl Fake {
    pub fn new(cached: Option<bool>, handles: bool, steps: Vec<Step>) -> Arc<Self> {
        Arc::new(Self {
            cached,
            handles,
            steps: Mutex::new(steps.into()),
            hold: Mutex::new(None),
            delivered: Mutex::new(Vec::new()),
            asset: Mutex::new(None),
        })
    }

    pub fn deliveries(&self) -> usize {
        self.delivered.lock().len()
    }
}

impl ReadLaterHandler for Fake {
    fn handles_cached(&self) -> Option<bool> {
        self.cached
    }

    fn handles(&self) -> bool {
        self.handles
    }

    fn prepare(
        &self,
        root: &Path,
        capture_id: &str,
        url: &str,
        captured_at_ms: i64,
        journal: &str,
    ) -> ReadLaterEvent {
        let Some(rel) = self.asset.lock().clone() else {
            return outl_plugins::read_later::prepare(
                root,
                capture_id,
                url,
                captured_at_ms,
                journal,
            );
        };
        fs::create_dir_all(root.join("assets")).unwrap();
        fs::write(root.join(&rel), "an article").unwrap();
        ReadLaterEvent {
            capture_id: capture_id.to_string(),
            url: url.to_string(),
            asset_path: Some(rel),
            captured_at_ms,
            journal: journal.to_string(),
            ..ReadLaterEvent::default()
        }
    }

    fn deliver(&self, event: ReadLaterEvent) -> Result<Delivery, String> {
        self.delivered.lock().push(event);
        let hold = self.hold.lock().take();
        if let Some(hold) = hold {
            let _ = hold.recv();
        }
        let delivery = |verdict, asset_in_use| Delivery {
            verdict,
            asset_in_use,
        };
        match self.steps.lock().pop_front() {
            Some(Step::Verdict(v)) => Ok(delivery(v, false)),
            Some(Step::InUse(v)) => Ok(delivery(v, true)),
            Some(Step::Fail) | None => Err("plugin host unavailable".into()),
            Some(Step::Panic) => panic!("hook panicked"),
        }
    }
}

pub struct TestHost {
    pub workspace: Arc<Mutex<Option<Workspace>>>,
    pub hlc: HlcGenerator,
    pub root: PathBuf,
    pub registry: Arc<RuntimeRegistry>,
    pub jobs: Option<ReadLaterJobs>,
}

impl AppHost for TestHost {
    fn workspace(&self) -> &Mutex<Option<Workspace>> {
        &self.workspace
    }
    fn workspace_arc(&self) -> Arc<Mutex<Option<Workspace>>> {
        self.workspace.clone()
    }
    fn hlc(&self) -> &HlcGenerator {
        &self.hlc
    }
    fn storage_root(&self) -> Result<PathBuf, String> {
        Ok(self.root.clone())
    }
    fn sync_transport(&self) -> Option<Arc<dyn SyncTransport>> {
        None
    }
    fn exec_registry(&self) -> Arc<RuntimeRegistry> {
        self.registry.clone()
    }
    fn read_later(&self) -> Option<&ReadLaterJobs> {
        self.jobs.as_ref()
    }
}

/// A host over `fake`, plus a channel that ticks each time a worker
/// recorded a verdict.
pub fn host(fake: Option<Arc<Fake>>) -> (TempDir, TestHost, Receiver<()>) {
    let tmp = TempDir::new().unwrap();
    let actor = ActorId::new();
    let (tx, woke) = mpsc::channel();
    let jobs = fake.map(|fake| {
        ReadLaterJobs::new(fake).with_wake(Arc::new(move || {
            let _ = tx.send(());
        }))
    });
    let host = TestHost {
        workspace: Arc::new(Mutex::new(Some(Workspace::open_in_memory(actor).unwrap()))),
        hlc: HlcGenerator::new(actor),
        root: tmp.path().to_path_buf(),
        registry: Arc::new(RuntimeRegistry::new()),
        jobs,
    };
    (tmp, host, woke)
}

pub fn inbox_of(host: &TestHost) -> PathBuf {
    inbox_in_workspace(&host.root)
}

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// Capture files in `dir`. The `<ULID>.attempts` counters beside them are
/// not captures; the tests that care about them say so.
pub fn files_in(dir: &Path) -> usize {
    fs::read_dir(dir)
        .map(|d| {
            d.flatten()
                .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
                .count()
        })
        .unwrap_or(0)
}

pub fn all_files_in(dir: &Path) -> usize {
    fs::read_dir(dir).map(|d| d.count()).unwrap_or(0)
}

/// Whether any projected `.md` in the workspace holds `needle`.
pub fn projected(root: &Path, needle: &str) -> bool {
    WalkDir::new(root)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().is_some_and(|x| x == "md"))
        .any(|e| fs::read_to_string(e.path()).is_ok_and(|text| text.contains(needle)))
}

pub fn wait_for(what: &str, mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !ready() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

pub fn drain(host: &TestHost) -> CaptureDrainDto {
    drain_capture_dir(host, &inbox_of(host)).expect("drain")
}

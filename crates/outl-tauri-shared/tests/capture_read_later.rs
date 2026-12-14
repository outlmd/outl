//! The capture drain and read-later links: the drain never waits on a
//! fetch, a file goes only after `Handled` or `Fallback`, and every way a
//! worker can fail leaves the file where the next drain finds it.
//!
//! The plugin thread is replaced by a `ReadLaterHandler` the test steers,
//! which is the seam `outl_tauri_shared::read_later` exists to provide.

use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

use outl_actions::capture::{inbox_in_workspace, write_capture, write_read_later};
use outl_actions::SyncTransport;
use outl_core::hlc::HlcGenerator;
use outl_core::id::ActorId;
use outl_core::workspace::Workspace;
use outl_exec::RuntimeRegistry;
use outl_plugins::{ReadLaterEvent, ReadLaterVerdict};
use outl_tauri_shared::capture_inbox::{drain_capture_dir, CaptureDrainDto};
use outl_tauri_shared::host::AppHost;
use outl_tauri_shared::read_later::{ReadLaterHandler, ReadLaterJobs};
use parking_lot::Mutex;
use tempfile::TempDir;
use walkdir::WalkDir;

/// A link the strict fetch policy refuses without touching the network, so
/// `prepare` returns an error event whether or not the build can fetch.
const URL: &str = "http://127.0.0.1:9/article";

/// What the fake handler does on its next `deliver`.
enum Step {
    Verdict(ReadLaterVerdict),
    Fail,
    Panic,
}

struct Fake {
    cached: Option<bool>,
    handles: bool,
    steps: Mutex<VecDeque<Step>>,
    /// When set, `deliver` blocks on it: the drain must not.
    hold: Mutex<Option<Receiver<()>>>,
    delivered: Mutex<Vec<ReadLaterEvent>>,
}

impl Fake {
    fn new(cached: Option<bool>, handles: bool, steps: Vec<Step>) -> Arc<Self> {
        Arc::new(Self {
            cached,
            handles,
            steps: Mutex::new(steps.into()),
            hold: Mutex::new(None),
            delivered: Mutex::new(Vec::new()),
        })
    }

    fn deliveries(&self) -> usize {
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

    fn deliver(&self, event: ReadLaterEvent) -> Result<ReadLaterVerdict, String> {
        self.delivered.lock().push(event);
        let hold = self.hold.lock().take();
        if let Some(hold) = hold {
            let _ = hold.recv();
        }
        match self.steps.lock().pop_front() {
            Some(Step::Verdict(v)) => Ok(v),
            Some(Step::Fail) | None => Err("plugin host unavailable".into()),
            Some(Step::Panic) => panic!("hook panicked"),
        }
    }
}

struct TestHost {
    workspace: Arc<Mutex<Option<Workspace>>>,
    hlc: HlcGenerator,
    root: PathBuf,
    registry: Arc<RuntimeRegistry>,
    jobs: Option<ReadLaterJobs>,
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
fn host(fake: Option<Arc<Fake>>) -> (TempDir, TestHost, Receiver<()>) {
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

fn inbox_of(host: &TestHost) -> PathBuf {
    inbox_in_workspace(&host.root)
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn files_in(dir: &Path) -> usize {
    fs::read_dir(dir).map(|d| d.count()).unwrap_or(0)
}

/// Whether any projected `.md` in the workspace holds `needle`.
fn projected(root: &Path, needle: &str) -> bool {
    WalkDir::new(root)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().is_some_and(|x| x == "md"))
        .any(|e| fs::read_to_string(e.path()).is_ok_and(|text| text.contains(needle)))
}

fn wait_for(what: &str, mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !ready() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn drain(host: &TestHost) -> CaptureDrainDto {
    drain_capture_dir(host, &inbox_of(host)).expect("drain")
}

#[test]
fn a_host_without_jobs_lands_the_link_as_the_line_it_is() {
    let (_tmp, host, _woke) = host(None);
    write_read_later(&inbox_of(&host), URL, "share", now_ms()).unwrap();

    let out = drain(&host);

    assert_eq!(out.landed, 1);
    assert_eq!(files_in(&inbox_of(&host)), 0);
    assert!(projected(&host.root, URL));
}

#[test]
fn no_handler_means_the_line_lands_in_the_same_drain() {
    let fake = Fake::new(Some(false), false, vec![]);
    let (_tmp, host, _woke) = host(Some(fake.clone()));
    write_read_later(&inbox_of(&host), URL, "share", now_ms()).unwrap();

    let out = drain(&host);

    assert_eq!(out.landed, 1, "exactly the drain as it was");
    assert_eq!(out.skipped, 0);
    assert_eq!(files_in(&inbox_of(&host)), 0);
    assert_eq!(fake.deliveries(), 0, "nothing was fetched or delivered");
}

#[test]
fn a_line_capture_never_asks_the_handler() {
    let fake = Fake::new(Some(true), true, vec![]);
    let (_tmp, host, _woke) = host(Some(fake.clone()));
    write_capture(&inbox_of(&host), "just a thought", "cli", now_ms()).unwrap();

    let out = drain(&host);

    assert_eq!(out.landed, 1);
    assert_eq!(fake.deliveries(), 0);
}

#[test]
fn the_drain_returns_while_the_fetch_is_still_running_and_the_file_stays() {
    let fake = Fake::new(
        Some(true),
        true,
        vec![Step::Verdict(ReadLaterVerdict::Handled)],
    );
    let (release, hold) = mpsc::channel();
    *fake.hold.lock() = Some(hold);
    let (_tmp, host, woke) = host(Some(fake.clone()));
    write_read_later(&inbox_of(&host), URL, "share", now_ms()).unwrap();

    let first = drain(&host);
    assert_eq!(
        (first.landed, first.skipped),
        (0, 1),
        "in flight is pending"
    );
    assert_eq!(files_in(&inbox_of(&host)), 1);

    wait_for("the worker to reach the handler", || fake.deliveries() == 1);
    let second = drain(&host);
    assert_eq!((second.landed, second.skipped), (0, 1));
    assert_eq!(
        fake.deliveries(),
        1,
        "one worker per capture, not per drain"
    );

    release.send(()).unwrap();
    woke.recv_timeout(Duration::from_secs(10)).expect("wake");
    let third = drain(&host);
    assert_eq!((third.landed, third.skipped), (1, 0));
    assert_eq!(files_in(&inbox_of(&host)), 0, "deleted after Handled");
    assert!(
        !projected(&host.root, URL),
        "a handled link lands no journal line"
    );
    let event = fake.delivered.lock()[0].clone();
    assert_eq!(event.url, URL);
    assert!(
        event.error.is_some(),
        "the refused fetch is reported to the plugin"
    );
    assert!(!event.capture_id.is_empty());
}

#[test]
fn a_fallback_verdict_lands_the_line_then_deletes_the_file() {
    let fake = Fake::new(
        Some(true),
        true,
        vec![Step::Verdict(ReadLaterVerdict::Fallback)],
    );
    let (_tmp, host, woke) = host(Some(fake));
    write_read_later(&inbox_of(&host), URL, "share", now_ms()).unwrap();

    assert_eq!(drain(&host).landed, 0);
    woke.recv_timeout(Duration::from_secs(10)).expect("wake");
    let out = drain(&host);

    assert_eq!(out.landed, 1);
    assert_eq!(out.page_ids.len(), 1);
    assert_eq!(files_in(&inbox_of(&host)), 0);
    assert!(projected(&host.root, URL));
}

#[test]
fn a_handler_that_is_not_known_yet_is_asked_on_the_worker_not_the_drain() {
    // `handles_cached` is `None` (the plugin host has not loaded): the
    // drain cannot say no, so it queues, and the worker finds out.
    let fake = Fake::new(None, false, vec![]);
    let (_tmp, host, woke) = host(Some(fake.clone()));
    write_read_later(&inbox_of(&host), URL, "share", now_ms()).unwrap();

    assert_eq!(drain(&host).skipped, 1);
    woke.recv_timeout(Duration::from_secs(10)).expect("wake");
    let out = drain(&host);

    assert_eq!(out.landed, 1, "no handler after all: the line lands");
    assert_eq!(files_in(&inbox_of(&host)), 0);
    assert_eq!(fake.deliveries(), 0, "and nothing was fetched for it");
}

#[test]
fn a_failed_delivery_keeps_the_file_and_the_next_drain_retries() {
    let fake = Fake::new(
        Some(true),
        true,
        vec![Step::Fail, Step::Verdict(ReadLaterVerdict::Handled)],
    );
    let (_tmp, host, woke) = host(Some(fake.clone()));
    write_read_later(&inbox_of(&host), URL, "share", now_ms()).unwrap();

    drain(&host);
    wait_for("the first attempt", || fake.deliveries() == 1);
    // A failure records nothing, so it must not wake the webview into a loop.
    assert!(woke.recv_timeout(Duration::from_millis(100)).is_err());
    assert_eq!(files_in(&inbox_of(&host)), 1);

    // Any of these drains may be the one that consumes the verdict, so
    // count what they land rather than assuming which one did.
    let mut landed = 0;
    wait_for("the retry to start", || {
        landed += drain(&host).landed;
        fake.deliveries() == 2
    });
    woke.recv_timeout(Duration::from_secs(10)).expect("wake");
    landed += drain(&host).landed;
    assert_eq!(landed, 1);
    assert_eq!(files_in(&inbox_of(&host)), 0);
}

#[test]
fn a_panicking_worker_keeps_the_file_and_does_not_strand_the_job() {
    let fake = Fake::new(
        Some(true),
        true,
        vec![Step::Panic, Step::Verdict(ReadLaterVerdict::Fallback)],
    );
    let (_tmp, host, woke) = host(Some(fake.clone()));
    write_read_later(&inbox_of(&host), URL, "share", now_ms()).unwrap();

    drain(&host);
    wait_for("the panicking attempt", || fake.deliveries() == 1);
    assert_eq!(files_in(&inbox_of(&host)), 1, "never lost");

    // Any of these drains may be the one that consumes the verdict, so
    // count what they land rather than assuming which one did.
    let mut landed = 0;
    wait_for("the retry to start", || {
        landed += drain(&host).landed;
        fake.deliveries() == 2
    });
    woke.recv_timeout(Duration::from_secs(10)).expect("wake");
    landed += drain(&host).landed;
    assert_eq!(landed, 1);
    assert!(projected(&host.root, URL));
}

#[test]
fn a_verdict_for_a_file_that_vanished_is_forgotten() {
    let fake = Fake::new(
        Some(true),
        true,
        vec![
            Step::Verdict(ReadLaterVerdict::Handled),
            Step::Verdict(ReadLaterVerdict::Fallback),
        ],
    );
    let (_tmp, host, woke) = host(Some(fake.clone()));
    let first = write_read_later(&inbox_of(&host), URL, "share", now_ms()).unwrap();

    drain(&host);
    woke.recv_timeout(Duration::from_secs(10)).expect("wake");
    fs::remove_file(&first).unwrap(); // deleted by hand before the drain consumed it
    assert_eq!(drain(&host).landed, 0);

    // A new capture is a new file with its own verdict, not the stale one.
    write_read_later(&inbox_of(&host), URL, "share", now_ms() + 1).unwrap();
    drain(&host);
    woke.recv_timeout(Duration::from_secs(10)).expect("wake");
    assert_eq!(drain(&host).landed, 1);
    assert!(projected(&host.root, URL), "the second capture fell back");
}

#[cfg(unix)]
#[test]
fn a_handled_capture_whose_delete_failed_is_not_delivered_again() {
    use std::os::unix::fs::PermissionsExt;

    let fake = Fake::new(
        Some(true),
        true,
        vec![
            Step::Verdict(ReadLaterVerdict::Handled),
            Step::Verdict(ReadLaterVerdict::Handled),
        ],
    );
    let (_tmp, host, woke) = host(Some(fake.clone()));
    write_read_later(&inbox_of(&host), URL, "share", now_ms()).unwrap();
    drain(&host);
    woke.recv_timeout(Duration::from_secs(10)).expect("wake");

    // A read-only inbox makes the delete after `Handled` fail.
    let inbox = inbox_of(&host);
    fs::set_permissions(&inbox, fs::Permissions::from_mode(0o555)).unwrap();
    drain(&host);
    let kept = files_in(&inbox);
    fs::set_permissions(&inbox, fs::Permissions::from_mode(0o755)).unwrap();
    if kept == 0 {
        return; // running as a user the mode does not bind: nothing to observe
    }

    drain(&host);
    assert_eq!(files_in(&inbox), 0, "the next drain deletes it");
    assert_eq!(fake.deliveries(), 1, "the capture was delivered once");
}

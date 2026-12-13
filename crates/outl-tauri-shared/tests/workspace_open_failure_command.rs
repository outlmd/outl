//! `workspace_open_failure` and `wait_workspace_ready` when the boot
//! opener fails (#717).
//!
//! The opener used to log and return, so a client behind the loading
//! screen waited on a latch nobody would ever flip. What this layer can
//! get wrong: a host with no latch, a failure that is not reported, a
//! wait that sits out its timeout, and a failure that outlives the
//! recovery that follows it.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use outl_actions::SyncTransport;
use outl_core::hlc::HlcGenerator;
use outl_core::id::ActorId;
use outl_core::workspace::Workspace;
use outl_exec::RuntimeRegistry;
use outl_tauri_shared::commands::boot::{wait_workspace_ready, workspace_open_failure};
use outl_tauri_shared::host::AppHost;
use outl_tauri_shared::{WorkspaceOpenFailure, WorkspaceReady};
use parking_lot::Mutex;
use tauri::async_runtime::block_on;

struct TestHost {
    workspace: Arc<Mutex<Option<Workspace>>>,
    hlc: HlcGenerator,
    registry: Arc<RuntimeRegistry>,
    ready: Option<Arc<WorkspaceReady>>,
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
        Err("no storage root in this test".into())
    }
    fn sync_transport(&self) -> Option<Arc<dyn SyncTransport>> {
        None
    }
    fn exec_registry(&self) -> Arc<RuntimeRegistry> {
        self.registry.clone()
    }
    fn workspace_ready(&self) -> Option<&Arc<WorkspaceReady>> {
        self.ready.as_ref()
    }
}

fn host(ready: Option<Arc<WorkspaceReady>>) -> TestHost {
    let actor = ActorId::new();
    TestHost {
        workspace: Arc::new(Mutex::new(None)),
        hlc: HlcGenerator::new(actor),
        registry: Arc::new(RuntimeRegistry::new()),
        ready,
    }
}

fn failure() -> WorkspaceOpenFailure {
    WorkspaceOpenFailure {
        path: "C:\\Users\\a\\outl".into(),
        reason: "the folder no longer exists".into(),
    }
}

#[test]
fn a_host_without_a_latch_reports_no_failure() {
    assert_eq!(workspace_open_failure(&host(None)), None);
}

#[test]
fn an_open_that_has_not_failed_reports_none() {
    let h = host(Some(Arc::new(WorkspaceReady::new())));
    assert_eq!(workspace_open_failure(&h), None);
}

#[test]
fn a_recorded_failure_reaches_the_client() {
    let ready = Arc::new(WorkspaceReady::new());
    ready.fail(failure());
    assert_eq!(workspace_open_failure(&host(Some(ready))), Some(failure()));
}

#[test]
fn a_later_successful_open_clears_it() {
    let ready = Arc::new(WorkspaceReady::new());
    ready.fail(failure());
    ready.publish();
    assert_eq!(workspace_open_failure(&host(Some(ready))), None);
}

/// The client's wait must end at the failure, not at its own timeout,
/// or the error screen shows up a full wait late on every failed launch.
#[test]
fn the_wait_returns_at_the_failure_rather_than_its_timeout() {
    let ready = Arc::new(WorkspaceReady::new());
    let opener = Arc::clone(&ready);
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        opener.fail(failure());
    });
    let h = host(Some(ready));
    let at = Instant::now();
    let answer = block_on(wait_workspace_ready(&h, Some(30_000))).expect("wait");
    assert!(!answer, "a failed open is not ready");
    assert!(at.elapsed() < Duration::from_secs(5), "slept through it");
    assert_eq!(workspace_open_failure(&h), Some(failure()));
}

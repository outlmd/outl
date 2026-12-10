//! The three deep-link commands through the IPC surface: ask, yes, no.
//!
//! The rule under test is that **nothing is written without a yes** and
//! that the webview holds a nonce, never content. `outl-actions` pins the
//! write itself; this pins the adapter: the slot is taken before the
//! write, a stale nonce writes nothing, and a host that never wired the
//! slot refuses.

use std::path::PathBuf;
use std::sync::Arc;

use outl_actions::link_append::PendingLinkAppend;
use outl_actions::{deep_link_payload, SyncTransport};
use outl_core::hlc::HlcGenerator;
use outl_core::id::ActorId;
use outl_core::workspace::Workspace;
use outl_exec::RuntimeRegistry;
use outl_tauri_shared::commands::link_append::{
    deep_link_append_cancel, deep_link_append_confirm, deep_link_append_status, LinkAppendStatus,
};
use outl_tauri_shared::host::AppHost;
use parking_lot::Mutex;
use tempfile::TempDir;

const LINK: &str =
    "outl://daily/2026-12-10?append=-%20Weekly%20sync%0A%20%20-%20%5B%5B%40Ana%5D%5D\
                    &key=uid%7C1&source=calblend";

struct TestHost {
    workspace: Arc<Mutex<Option<Workspace>>>,
    hlc: HlcGenerator,
    root: PathBuf,
    registry: Arc<RuntimeRegistry>,
    pending: Option<PendingLinkAppend>,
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
    fn pending_link_append(&self) -> Option<&PendingLinkAppend> {
        self.pending.as_ref()
    }
}

impl TestHost {
    fn new(wired: bool) -> (TempDir, Self) {
        let tmp = TempDir::new().expect("temp dir");
        let actor = ActorId::new();
        let host = TestHost {
            workspace: Arc::new(Mutex::new(Some(
                Workspace::open_in_memory(actor).expect("in-memory workspace"),
            ))),
            hlc: HlcGenerator::new(actor),
            root: tmp.path().to_path_buf(),
            registry: Arc::new(RuntimeRegistry::new()),
            pending: wired.then(PendingLinkAppend::default),
        };
        (tmp, host)
    }

    /// Deliver `LINK` the way a client does and return the nonce.
    fn open_link(&self) -> String {
        let pending = self.pending.as_ref().expect("wired host");
        let payload = deep_link_payload(LINK, pending).expect("link parses");
        assert_eq!(payload["kind"], "daily-append");
        payload["nonce"].as_str().expect("nonce").to_string()
    }

    fn op_count(&self) -> usize {
        self.workspace
            .lock()
            .as_ref()
            .expect("workspace")
            .log()
            .len()
    }
}

#[test]
fn a_fresh_link_asks_with_the_exact_text_and_writes_nothing() {
    let (_tmp, host) = TestHost::new(true);
    let nonce = host.open_link();
    let before = host.op_count();

    let status = deep_link_append_status(&host, nonce.clone()).expect("status");
    assert_eq!(
        status,
        LinkAppendStatus::Pending {
            nonce,
            date: "2026-12-10".into(),
            source: Some("calblend".into()),
            markdown: "- Weekly sync\n  - [[@Ana]]".into(),
        }
    );
    assert_eq!(host.op_count(), before, "asking must not write");
}

#[test]
fn confirm_writes_once_and_a_second_tap_is_expired() {
    let (_tmp, host) = TestHost::new(true);
    let nonce = host.open_link();

    let landed = deep_link_append_confirm(&host, nonce.clone()).expect("confirm");
    assert_eq!(landed.view.page.slug, "2026-12-10");
    assert!(!landed.block_id.is_empty());
    let after = host.op_count();

    let again = deep_link_append_confirm(&host, nonce).unwrap_err();
    assert_eq!(again, "This link expired, open it again.");
    assert_eq!(host.op_count(), after, "a second tap must not write");

    let md = std::fs::read_to_string(host.root.join("journals/2026-12-10.md")).expect("journal md");
    assert!(
        md.contains("Weekly sync") && md.contains("[[@Ana]]"),
        "{md}"
    );
    assert!(!md.contains("uid|1") && !md.contains("calblend"), "{md}");
}

#[test]
fn cancel_writes_nothing_and_ends_the_link() {
    let (_tmp, host) = TestHost::new(true);
    let nonce = host.open_link();
    let before = host.op_count();

    deep_link_append_cancel(&host, nonce.clone()).expect("cancel");
    assert_eq!(host.op_count(), before);
    assert!(deep_link_append_confirm(&host, nonce).is_err());
    assert_eq!(host.op_count(), before);
}

#[test]
fn a_link_that_already_landed_is_existing_and_asks_nothing() {
    let (_tmp, host) = TestHost::new(true);
    let first = host.open_link();
    let landed = deep_link_append_confirm(&host, first).expect("confirm");
    let after = host.op_count();

    let second = host.open_link();
    let status = deep_link_append_status(&host, second.clone()).expect("status");
    assert_eq!(
        status,
        LinkAppendStatus::Existing {
            slug: "2026-12-10".into(),
            block_id: landed.block_id,
        }
    );
    assert_eq!(host.op_count(), after);
    assert!(
        deep_link_append_confirm(&host, second).is_err(),
        "an answered link leaves nothing to confirm"
    );
}

#[test]
fn an_unknown_nonce_writes_nothing() {
    let (_tmp, host) = TestHost::new(true);
    let _real = host.open_link();
    let before = host.op_count();
    assert!(deep_link_append_status(&host, "nope".into()).is_err());
    assert!(deep_link_append_confirm(&host, "nope".into()).is_err());
    assert_eq!(host.op_count(), before);
}

#[test]
fn a_host_that_did_not_wire_the_slot_refuses() {
    let (_tmp, host) = TestHost::new(false);
    let before = host.op_count();
    assert!(deep_link_append_status(&host, "x".into()).is_err());
    assert!(deep_link_append_confirm(&host, "x".into()).is_err());
    assert!(deep_link_append_cancel(&host, "x".into()).is_err());
    assert_eq!(host.op_count(), before);
}

//! `journal_spine` and `journal_stream_days` through the IPC surface.
//!
//! Which days exist and how a block row looks are `outl_actions`' and
//! tested there. What only this layer can get wrong: a read that writes,
//! a missing day that gets created, an input the stream's ordering
//! cannot trust, and a batch that pays per day what it should pay once.

use std::path::PathBuf;
use std::sync::Arc;

use outl_actions::{
    append_block, apply_page_md_with_sidecar, delete_page, list_pages, open_or_create_page,
    PageKind, SyncTransport, PREVIEW_MAX_ROWS, STREAM_BATCH_MAX,
};
use outl_config::BacklinksOrder;
use outl_core::hlc::HlcGenerator;
use outl_core::id::ActorId;
use outl_core::workspace::Workspace;
use outl_exec::RuntimeRegistry;
use outl_tauri_shared::commands::journal_stream::{
    journal_spine, journal_stream_days, stream_days_in, StreamDayReply,
};
use outl_tauri_shared::host::AppHost;
use parking_lot::Mutex;
use tauri::async_runtime::block_on;
use tempfile::TempDir;

struct TestHost {
    workspace: Arc<Mutex<Option<Workspace>>>,
    hlc: HlcGenerator,
    root: PathBuf,
    registry: Arc<RuntimeRegistry>,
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
}

impl TestHost {
    fn new() -> (TempDir, Self) {
        let tmp = TempDir::new().expect("temp dir");
        let actor = ActorId::new();
        let host = TestHost {
            workspace: Arc::new(Mutex::new(Some(
                Workspace::open_in_memory(actor).expect("in-memory workspace"),
            ))),
            hlc: HlcGenerator::new(actor),
            root: tmp.path().to_path_buf(),
            registry: Arc::new(RuntimeRegistry::new()),
        };
        (tmp, host)
    }

    /// A journal day with one block per line, projected to disk.
    fn day(&self, slug: &str, lines: &[&str]) {
        let mut guard = self.workspace.lock();
        let ws = guard.as_mut().expect("workspace");
        let page =
            open_or_create_page(ws, &self.hlc, slug, slug, PageKind::Journal).expect("journal");
        for line in lines {
            append_block(ws, &self.hlc, Some(page), Some(line)).expect("block");
        }
        apply_page_md_with_sidecar(ws, &self.root, page).expect("projection");
    }

    fn pages(&self) -> usize {
        let guard = self.workspace.lock();
        list_pages(guard.as_ref().expect("workspace")).len()
    }

    fn batch(&self, slugs: &[&str]) -> Vec<StreamDayReply> {
        block_on(journal_stream_days(
            self,
            slugs.iter().map(|s| s.to_string()).collect(),
        ))
        .expect("journal_stream_days")
    }
}

#[test]
fn journal_stream_days_never_creates_a_missing_day() {
    let (tmp, host) = TestHost::new();
    host.day("2026-12-01", &["written"]);
    let before = host.pages();

    let replies = host.batch(&["2026-12-01", "2026-11-30"]);

    assert_eq!(replies.len(), 2);
    assert!(replies[0].view.is_some());
    assert_eq!(replies[1].slug, "2026-11-30");
    assert!(replies[1].view.is_none(), "a missing day has no view");
    assert_eq!(replies[1].hidden_rows, 0);
    assert_eq!(host.pages(), before, "no page was created");
    assert!(
        !tmp.path().join("journals/2026-11-30.md").exists(),
        "no .md was written for it"
    );
}

#[test]
fn a_day_deleted_between_spine_and_batch_comes_back_null() {
    let (_tmp, host) = TestHost::new();
    host.day("2026-12-01", &["keeps"]);
    host.day("2026-11-30", &["goes away"]);

    let spine = block_on(journal_spine(&host, "2026-12-05".to_string())).expect("spine");
    assert_eq!(spine, ["2026-12-01", "2026-11-30"]);

    {
        let mut guard = host.workspace.lock();
        delete_page(guard.as_mut().expect("workspace"), &host.hlc, "2026-11-30")
            .expect("delete day");
    }

    let replies = host.batch(&["2026-12-01", "2026-11-30"]);
    assert!(replies[0].view.is_some());
    assert_eq!(replies[1].slug, "2026-11-30");
    assert!(replies[1].view.is_none(), "a trashed day is not served");
}

#[test]
fn journal_spine_rejects_a_non_date_cursor() {
    let (_tmp, host) = TestHost::new();
    for bad in ["not-a-date", "2026-12-3", "", "2026-13-01"] {
        let err = block_on(journal_spine(&host, bad.to_string()))
            .expect_err(&format!("{bad:?} must be refused"));
        assert!(err.contains("ISO"), "{err}");
    }
    let err = block_on(journal_stream_days(&host, vec!["2026-12-3".into()]))
        .expect_err("a non-ISO slug in a batch is refused too");
    assert!(err.contains("ISO"), "{err}");
}

#[test]
fn a_batch_over_the_cap_is_refused() {
    let (_tmp, host) = TestHost::new();
    let slugs = vec!["2026-12-01".to_string(); STREAM_BATCH_MAX + 1];
    assert!(block_on(journal_stream_days(&host, slugs)).is_err());
}

/// `backlinks_order` is a value the batch is handed, so N days cannot
/// each go back to the config file. A day that re-read it would carry
/// whatever the machine's config says; these carry what was passed.
#[test]
fn stream_batch_loads_config_once() {
    let (_tmp, host) = TestHost::new();
    host.day("2026-12-01", &["a"]);
    host.day("2026-11-30", &["b"]);
    host.day("2026-11-29", &["c"]);
    let slugs: Vec<String> = ["2026-12-01", "2026-11-30", "2026-11-29"]
        .map(String::from)
        .into();

    for order in [BacklinksOrder::Oldest, BacklinksOrder::Newest] {
        let guard = host.workspace.lock();
        let replies = stream_days_in(guard.as_ref().expect("workspace"), &slugs, order);
        assert_eq!(replies.len(), 3);
        for reply in replies {
            let view = reply.view.expect("day");
            assert_eq!(view.backlinks_order, order);
            assert!(view.backlinks.is_empty(), "previews carry no backlinks");
            assert!(!view.md_ahead_of_log_checked, "no re-projection was run");
        }
    }
}

#[test]
fn huge_day_preview_is_capped() {
    let (_tmp, host) = TestHost::new();
    {
        let mut guard = host.workspace.lock();
        let ws = guard.as_mut().expect("workspace");
        let page =
            open_or_create_page(ws, &host.hlc, "2026-12-01", "2026-12-01", PageKind::Journal)
                .expect("journal");
        for i in 0..3000 {
            append_block(ws, &host.hlc, Some(page), Some(&format!("row {i}"))).expect("block");
        }
    }

    let replies = host.batch(&["2026-12-01"]);
    let view = replies[0].view.as_ref().expect("day");
    assert_eq!(view.outline.len(), PREVIEW_MAX_ROWS);
    assert_eq!(replies[0].hidden_rows as usize, 3000 - PREVIEW_MAX_ROWS);
}

#[test]
fn scrolling_writes_no_markdown() {
    let (tmp, host) = TestHost::new();
    host.day("2026-12-01", &["written"]);
    let md = tmp.path().join("journals/2026-12-01.md");
    let before = std::fs::read(&md).expect("projected");
    let mtime = std::fs::metadata(&md)
        .expect("meta")
        .modified()
        .expect("mtime");

    block_on(journal_spine(&host, "2026-12-05".to_string())).expect("spine");
    host.batch(&["2026-12-01"]);

    assert_eq!(std::fs::read(&md).expect("still there"), before);
    assert_eq!(
        std::fs::metadata(&md)
            .expect("meta")
            .modified()
            .expect("mtime"),
        mtime
    );
}

/// A day's page properties come out of the batch's one property pass.
/// They must still be exactly what `page_properties` answers, and the
/// command must not ask that per-day scan again.
#[test]
fn stream_batch_page_properties_match_the_per_page_read() {
    use outl_actions::property::page_properties;
    let (_tmp, host) = TestHost::new();
    host.day("2026-12-01", &["a"]);
    host.day("2026-11-30", &["b"]);
    {
        let mut guard = host.workspace.lock();
        let ws = guard.as_mut().expect("workspace");
        for slug in ["2026-12-01", "2026-11-30"] {
            let page = outl_actions::find_by_slug(ws, slug).expect("page");
            outl_actions::page::set_property(
                ws,
                &host.hlc,
                page,
                "icon",
                Some(outl_core::property::PropValue::Text(slug.into())),
            )
            .expect("prop");
        }
    }
    let slugs: Vec<String> = ["2026-12-01", "2026-11-30"].map(String::from).into();
    let guard = host.workspace.lock();
    let ws = guard.as_ref().expect("workspace");
    let replies = stream_days_in(ws, &slugs, BacklinksOrder::Newest);
    for reply in replies {
        let root = outl_actions::find_by_slug(ws, &reply.slug).expect("page");
        let view = reply.view.expect("day");
        let want = page_properties(ws, root);
        assert!(!want.is_empty());
        assert_eq!(view.page_properties, want);
    }
}

/// "Cheap once": the batch body takes page properties from the grouped
/// pass, so it must not call the per-page read (one whole-map scan each).
#[test]
fn stream_days_in_never_asks_the_per_page_property_scan() {
    let src = include_str!("../src/commands/journal_stream.rs");
    let body = src.split("pub fn stream_days_in").nth(1).expect("body");
    assert!(
        !body.contains("page_properties("),
        "per-day property scan is back"
    );
}

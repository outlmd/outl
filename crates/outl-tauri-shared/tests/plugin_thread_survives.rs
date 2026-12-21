//! The plugin thread outlives a request that panics, and has the stack to run
//! a plugin that recurses deep in native code.
//!
//! Every plugin runs on one thread. A panic that ends it ends them all, and the
//! app has no way to start it again, so a panic is served as a failed request.
//! The fault is a storage-root provider that panics once, which is code the
//! thread runs outside any plugin's JS (a panic inside a plugin's own engine is
//! contained earlier, in `outl-plugins`).

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use outl_core::hlc::HlcGenerator;
use outl_core::id::ActorId;
use outl_core::workspace::Workspace;
use outl_plugins::{Capability, ClientCapabilities};
use outl_tauri_shared::host::StorageRootProvider;
use outl_tauri_shared::PluginService;
use parking_lot::Mutex;
use tempfile::TempDir;

/// A root that panics the next time it is read, once.
struct Flaky {
    root: PathBuf,
    armed: Arc<AtomicBool>,
}

impl StorageRootProvider for Flaky {
    fn current(&self) -> Option<PathBuf> {
        if self.armed.swap(false, Ordering::SeqCst) {
            panic!("injected provider panic");
        }
        Some(self.root.clone())
    }
}

fn capabilities() -> ClientCapabilities {
    [Capability::SlashCommand].into_iter().collect()
}

fn write_plugin(root: &std::path::Path) {
    let dir = root.join(".outl/plugins/_dev/quiet");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("plugin.json"),
        r#"{
            "id": "run.avelino.quiet", "name": "quiet", "version": "1.0.0", "api": "^1.0",
            "main": "index.js", "capabilities": ["slash-command"], "permissions": [],
            "contributes": { "commands": [
                { "id": "quiet", "title": "Quiet" },
                { "id": "deep", "title": "Deep" }
            ] }
        }"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("index.js"),
        r#"globalThis.__outl_register({ activate(ctx) {
            ctx.commands.register('quiet', () => {});
            // `JSON.stringify` recurses in Rust, one frame per level.
            ctx.commands.register('deep', () => {
                let a = [];
                for (let i = 0; i < 1000; i++) a = [a];
                ctx.ui.notify('len ' + JSON.stringify(a).length);
            });
        } });"#,
    )
    .unwrap();
}

fn service(armed: Arc<AtomicBool>) -> (PluginService, TempDir) {
    let dir = TempDir::new().unwrap();
    let root = dir.path().to_path_buf();
    std::fs::create_dir_all(root.join("ops")).unwrap();
    write_plugin(&root);
    let actor = ActorId::new();
    let storage = outl_core::storage::JsonlStorage::open(root.join("ops"), actor).unwrap();
    let ws = Workspace::open_with_storage(actor, Box::new(storage), Some(root.clone())).unwrap();
    let svc = PluginService::spawn(
        "desktop",
        capabilities,
        Arc::new(Mutex::new(Some(ws))),
        Flaky { root, armed },
        HlcGenerator::new(actor),
    );
    (svc, dir)
}

#[test]
fn a_request_that_panics_is_a_failed_request_and_the_thread_serves_the_next() {
    let armed = Arc::new(AtomicBool::new(true));
    let (svc, _dir) = service(armed.clone());

    let first = svc.list_commands();

    assert!(first.is_empty(), "the request that panicked has no answer");
    assert!(!armed.load(Ordering::SeqCst), "the fault fired");
    let second = svc.list_commands();
    let ids: Vec<_> = second.iter().map(|c| c.command_id.as_str()).collect();
    assert_eq!(ids, ["quiet", "deep"], "the thread is still serving");
}

/// A plugin that nests 1,000 levels deep and stringifies it needs about 3 MiB
/// of native stack in a debug build: it overflows the default 2 MiB of a
/// spawned thread, and a stack overflow aborts the whole process. Only
/// meaningful unoptimized, where frames are large.
#[test]
fn the_plugin_thread_has_the_stack_for_deep_native_recursion() {
    let (svc, _dir) = service(Arc::new(AtomicBool::new(false)));

    let run = svc
        .run_command("run.avelino.quiet".into(), "deep".into())
        .unwrap();

    assert_eq!(run.errors, Vec::<String>::new());
    assert_eq!(run.notifications, vec!["len 2002"]);
}

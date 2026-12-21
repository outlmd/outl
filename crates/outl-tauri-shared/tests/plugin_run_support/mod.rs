//! Shared rig for the plugin-run tests: a real workspace on disk, a real
//! `PluginService` over it, a dev plugin, and a loopback HTTP server that
//! holds its response until the test lets go. Tests synchronise on channels,
//! never on sleeps.

#![allow(dead_code)]

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;

use outl_actions::tree::children_of;
use outl_actions::{append_block, open_or_create_page, render_page_md, HistoryStacks, PageKind};
use outl_actions::{apply_page_md_with_sidecar, SyncTransport};
use outl_core::hlc::HlcGenerator;
use outl_core::id::{ActorId, NodeId};
use outl_core::workspace::Workspace;
use outl_exec::RuntimeRegistry;
use outl_plugins::{Capability, ClientCapabilities};
use outl_tauri_shared::host::AppHost;
use outl_tauri_shared::PluginService;
use parking_lot::Mutex;
use tempfile::TempDir;

pub type Slot = Arc<Mutex<Option<Workspace>>>;
pub type History = Mutex<HashMap<NodeId, HistoryStacks<String>>>;

/// A loopback server that answers every request only after the test sends on
/// `release`, and tells the test on `started` when a request has arrived.
pub struct Server {
    pub port: u16,
    pub started: Receiver<()>,
    pub release: Sender<()>,
}

pub fn serve() -> Server {
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind loopback");
    let port = listener.local_addr().unwrap().port();
    let (started_tx, started) = mpsc::channel();
    let (release, release_rx) = mpsc::channel::<()>();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            read_head(&mut stream);
            if started_tx.send(()).is_err() || release_rx.recv().is_err() {
                break;
            }
            let _ = stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok");
            let _ = stream.flush();
        }
    });
    Server {
        port,
        started,
        release,
    }
}

fn read_head(stream: &mut TcpStream) {
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        match stream.read(&mut byte) {
            Ok(1) => head.push(byte[0]),
            _ => break,
        }
    }
}

pub fn capabilities() -> ClientCapabilities {
    [Capability::SlashCommand, Capability::OpHook]
        .into_iter()
        .collect()
}

/// A plugin with two commands:
/// - `slow` waits on `port` (the response is held), then appends `plugin says
///   <status>` to the `log` page;
/// - `touch` appends `touched` to the `one` page, no network.
///
/// It also has an `onOp` hook that copies every edited text onto the `seen` page.
pub fn write_plugin(root: &Path, port: u16) {
    let dir = root.join(".outl/plugins/_dev/slow");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("plugin.json"),
        r#"{
            "id": "run.avelino.slow",
            "name": "slow",
            "version": "1.0.0",
            "api": "^1.0",
            "main": "index.js",
            "capabilities": ["slash-command", "op-hook"],
            "permissions": ["read-page", "write-page", "submit-op", "read-op-log", "network:127.0.0.1"],
            "contributes": {
                "commands": [
                    { "id": "slow", "title": "Slow" },
                    { "id": "touch", "title": "Touch" }
                ]
            }
        }"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("index.js"),
        format!(
            r#"
    globalThis.__outl_register({{
        activate(ctx) {{
            ctx.commands.register('slow', () => {{
                const r = ctx.net.fetch('http://127.0.0.1:{port}/hold', {{ timeoutMs: 20000 }});
                ctx.page.appendTree('log', [{{ text: 'plugin says ' + r.status }}]);
            }});
            ctx.commands.register('touch', () => {{
                ctx.page.appendTree('one', [{{ text: 'touched' }}]);
            }});
            ctx.ops.onOp((op) => {{
                if (op.kind === 'Edit' && op.text) {{
                    ctx.page.appendTree('seen', [{{ text: op.text }}]);
                }}
            }});
        }}
    }});
"#
        ),
    )
    .unwrap();
}

/// The app side the shared command bodies run against.
pub struct Host {
    pub workspace: Slot,
    pub hlc: HlcGenerator,
    pub root: PathBuf,
    pub history: Arc<History>,
    registry: Arc<RuntimeRegistry>,
}

impl AppHost for Host {
    fn workspace(&self) -> &Mutex<Option<Workspace>> {
        &self.workspace
    }
    fn workspace_arc(&self) -> Slot {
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
    fn history(&self) -> Option<&History> {
        Some(&self.history)
    }
    fn history_arc(&self) -> Option<Arc<History>> {
        Some(self.history.clone())
    }
}

pub struct Rig {
    pub dir: TempDir,
    pub host: Arc<Host>,
    pub svc: PluginService,
    pub server: Server,
    /// The `log` page and its one user block.
    pub log: NodeId,
    pub user_block: NodeId,
    /// The `one` and `two` pages, each with a block.
    pub one: NodeId,
    pub two: NodeId,
}

impl Rig {
    pub fn new() -> Self {
        let dir = TempDir::new().unwrap();
        let root = dir.path().to_path_buf();
        let server = serve();
        write_plugin(&root, server.port);
        let actor = ActorId::new();
        let hlc = HlcGenerator::new(actor);
        let mut ws = open_at(&root, actor);
        let log = open_or_create_page(&mut ws, &hlc, "log", "Log", PageKind::Page).unwrap();
        let user_block = append_block(&mut ws, &hlc, Some(log), Some("user")).unwrap();
        let one = open_or_create_page(&mut ws, &hlc, "one", "One", PageKind::Page).unwrap();
        append_block(&mut ws, &hlc, Some(one), Some("one block")).unwrap();
        let two = open_or_create_page(&mut ws, &hlc, "two", "Two", PageKind::Page).unwrap();
        append_block(&mut ws, &hlc, Some(two), Some("two block")).unwrap();
        // The projection every page already has on disk.
        for page in [log, one, two] {
            apply_page_md_with_sidecar(&ws, &root, page).unwrap();
        }
        let workspace: Slot = Arc::new(Mutex::new(Some(ws)));
        let svc = PluginService::spawn(
            "desktop",
            capabilities,
            workspace.clone(),
            root.clone(),
            hlc.clone(),
        );
        let host = Arc::new(Host {
            workspace,
            hlc,
            root,
            history: Arc::new(Mutex::new(HashMap::new())),
            registry: Arc::new(RuntimeRegistry::new()),
        });
        Self {
            dir,
            host,
            svc,
            server,
            log,
            user_block,
            one,
            two,
        }
    }

    /// Wait until the thread has loaded the host (requests are served in
    /// order, so the reply proves it). The load marks the log synced, so ops
    /// made before it never reach `onOp`.
    pub fn loaded(&self) {
        self.svc.list_commands();
    }

    /// Texts of the blocks on page `slug`, in order.
    pub fn texts(&self, slug: &str) -> Vec<String> {
        let guard = self.host.workspace.lock();
        let ws = guard.as_ref().unwrap();
        let Some(page) = outl_actions::page::find_by_slug(ws, slug) else {
            return Vec::new();
        };
        children_of(ws, page)
            .into_iter()
            .map(|(id, _)| ws.block_text(id).unwrap_or_default())
            .collect()
    }

    pub fn render(&self, page: NodeId) -> String {
        let guard = self.host.workspace.lock();
        render_page_md(guard.as_ref().unwrap(), page)
    }

    /// Where `page`'s `.md` lives. Ask before the page is trashed.
    pub fn md_path(&self, page: NodeId) -> PathBuf {
        let guard = self.host.workspace.lock();
        let meta = outl_actions::page::page_meta(guard.as_ref().unwrap(), page).unwrap();
        outl_actions::page_md_path(&self.host.root, &meta)
    }
}

pub fn open_at(root: &Path, actor: ActorId) -> Workspace {
    std::fs::create_dir_all(root.join("ops")).unwrap();
    std::fs::create_dir_all(root.join("pages")).unwrap();
    let storage = outl_core::storage::JsonlStorage::open(root.join("ops"), actor).unwrap();
    Workspace::open_with_storage(actor, Box::new(storage), Some(root.to_path_buf())).unwrap()
}

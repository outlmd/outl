//! iroh P2P sync wiring for the mobile client.
//!
//! The build + start + reload-bridge machinery lives in
//! `outl_tauri_shared::iroh_sync`; this module keeps what is genuinely
//! mobile:
//!
//! - **Where the device identity lives.** Unlike the desktop / TUI
//!   (which use `~/.outl/`), iOS has no meaningful home directory — the
//!   sandbox `$HOME` is per-install and opaque. We resolve
//!   `identity.key` from the Tauri **app local data dir** so it sits
//!   next to the persisted `actor` ULID and survives across launches.
//!   [`iroh_dir`] is the single source of that per-device path. The
//!   identity is per-DEVICE (one node id per install), never per-graph.
//!
//! - **Which event signals a reload.** The transport's "peer ops landed"
//!   signal bridges to `workspace-ready` — the same event the background
//!   opener fires, which the frontend already listens for to reload the
//!   current view (iroh has no native watcher, so it reuses the Tauri
//!   event).
//!
//! - **The background-window hook.** The live transport is registered into
//!   `bg_sync` so a background window can drive a forced sync pass, together
//!   with the way to ask for the transport to start (see below). A `None`
//!   from here is recorded there too, so a window never waits for a
//!   registration that will not come.
//!
//! - **Resilience.** Any failure binding the identity / peer store logs
//!   and returns `None`. The app keeps running without sync rather than
//!   crashing startup; a later relaunch retries.

use std::path::PathBuf;
use std::sync::Arc;

use crate::bg_sync::DisableReason;
use outl_core::id::ActorId;
use outl_sync_iroh::{IrohSyncTransport, TransportOutcome};
use outl_tauri_shared::iroh_sync::start_with_reload_bridge;
use outl_tauri_shared::{Expedite, FirstPaintGate};
use tauri::Manager;
use tracing::{info, warn};

/// Directory holding the device's iroh identity.
///
/// Lives under the Tauri app local data dir (the same place the `actor`
/// ULID is persisted) — never the iCloud container. The device identity
/// is per-install and must not sync between devices: two devices sharing
/// one `identity.key` would advertise the same node id and collide.
/// `bg-sync-windows.json` lives here too, for the same reason.
pub(crate) fn iroh_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_local_data_dir()
        .map_err(|e| format!("app local data dir: {e}"))?;
    Ok(dir)
}

pub(crate) fn identity_path(dir: &std::path::Path) -> PathBuf {
    dir.join("identity.key")
}

/// Build + start the iroh transport when the config asks for it.
///
/// Returns the live [`IrohSyncTransport`] so the caller can stash it in
/// `AppState` (keeping its background tokio runtime alive). Returns
/// `None` when:
///
/// - the config selects the file transport (`transport = "file"`),
/// - another process on this device already holds the endpoint (never on iOS
///   today — one app, one sandbox — but the decision has one owner), or
/// - the app local data dir / identity / peer store can't be resolved
///   (logged, never fatal).
///
/// Every `None` is also recorded in `bg_sync` here, in one place, **with its
/// reason** (nothing is retried until the next launch): a background window that
/// finds the slot `Disabled` answers "no transport" at once, where one that
/// found it empty would wait out its whole budget for a registration that
/// never comes. The reason matters to the peer count. Only the config choice
/// is a durable "no iroh"; a busy endpoint or a failed build is a transient
/// fault, and reading it as zero peers made Swift cancel its task requests, so
/// one bad boot ended background sync until the user paired again.
pub(crate) fn wire_iroh_transport(
    app: &tauri::AppHandle,
    workspace_root: PathBuf,
    actor: ActorId,
    open_done: std::sync::mpsc::Receiver<()>,
    first_paint: Arc<FirstPaintGate>,
) -> Option<IrohSyncTransport> {
    match build_and_register(app, workspace_root, actor, open_done, first_paint) {
        Ok(transport) => Some(transport),
        Err(reason) => {
            crate::bg_sync::mark_disabled(reason);
            None
        }
    }
}

fn build_and_register(
    app: &tauri::AppHandle,
    workspace_root: PathBuf,
    actor: ActorId,
    open_done: std::sync::mpsc::Receiver<()>,
    first_paint: Arc<FirstPaintGate>,
) -> Result<IrohSyncTransport, DisableReason> {
    let dir = match iroh_dir(app) {
        Ok(d) => d,
        Err(e) => {
            warn!("iroh disabled: {e}");
            return Err(DisableReason::Failed);
        }
    };
    if let Err(e) = std::fs::create_dir_all(&dir) {
        warn!("iroh disabled: create {}: {e}", dir.display());
        return Err(DisableReason::Failed);
    }
    // Before the transport is built, so a window that ends "no transport"
    // (config says file, endpoint busy) is still recorded. The file sits
    // beside `identity.key`: per-device, never in the workspace.
    crate::bg_sync::set_log_dir(dir.clone());

    let transport = match outl_sync_iroh::build_transport(&identity_path(&dir), &workspace_root) {
        Ok(TransportOutcome::Ready(t)) => t,
        Ok(TransportOutcome::EndpointBusy(why)) => {
            info!("no iroh endpoint here ({why}); iroh disabled");
            return Err(DisableReason::EndpointBusy);
        }
        Ok(TransportOutcome::Disabled) => {
            info!("sync transport = file; iroh disabled by config");
            return Err(DisableReason::Config);
        }
        Err(e) => {
            warn!("iroh disabled: {e}");
            return Err(DisableReason::Failed);
        }
    };

    // Bridge each "peer ops landed" signal to the `workspace-ready` Tauri
    // event so the frontend reloads — but not until the background opener
    // says it is done.
    //
    // Building the transport above is cheap (identity + peer store, no
    // socket); STARTING it binds the endpoint and immediately dials every
    // known peer for an initial sync. On a device meeting a large history
    // for the first time that dial pulls the whole op log, and the opener is
    // concurrently replaying it. Both peak in the hundreds of MB, and
    // together they took the Android app out with `Scudo ERROR: internal map
    // failure` and a `SIGABRT` on every launch — the log had no
    // `boot phases:` line at all, because the open never got to finish.
    //
    // A transport that exists but has not started is an already-supported
    // state: `sync_now()` is a no-op and `peer_health()` is empty until
    // `start()` runs, so `AppState` can hold it from here. What the wait
    // costs is inbound dials during the open, which peers retry.
    //
    // The wait is for the open and the first paint, and a background window
    // can end the second half early: it has no painted frame to wait for, and
    // a cold launch for a ~30s task cannot spend the first part of it idle.
    // `register` below hands it `expedite`, which releases the one job that
    // sends `open_done` (see `spawn_workspace_opener`) and nothing else. That
    // job registers only **after** the open returned and a request made
    // earlier is remembered until then, so "start now" never means "start
    // while the open is replaying" — the memory gate above keeps its meaning.
    let starting = transport.clone();
    let root = workspace_root.clone();
    let handle = app.clone();
    std::thread::spawn(move || {
        // Err means the opener thread died without signalling; start anyway
        // rather than leave the device with no sync at all.
        let _ = open_done.recv();
        start_with_reload_bridge(&starting, root, actor, handle, "workspace-ready");
        info!("iroh sync transport started");
    });

    // Expose the live transport + workspace root to the background windows:
    // each drives a forced sync pass, the peer-count gate reads
    // `<root>/.outl/peers.json` to decide whether scheduling a window is worth
    // it at all, and `request_start` is how a window that finds the transport
    // registered but not started gets it started (see `bg_sync`). `true` means
    // a start was released or is on its way, `false` that it had already run.
    crate::bg_sync::register(
        &transport,
        workspace_root,
        Arc::new(move || first_paint.expedite() != Expedite::AlreadyRan),
    );
    Ok(transport)
}

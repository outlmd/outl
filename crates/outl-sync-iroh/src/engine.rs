//! IrohSyncTransport — implements SyncTransport using iroh QUIC + iroh-gossip.

use std::path::PathBuf;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};
use outl_actions::{PeerHealthSnapshot, SyncTransport};
use outl_core::hlc::Hlc;
use outl_core::id::ActorId;
use outl_core::WorkspaceId;
use tracing::warn;

use crate::health::PeerHealthMap;
use crate::traffic::SyncTraffic;

/// A local-op announcement queued from the sync side for the gossip task.
///
/// `(workspace_id, hlc)` — the gossip task formats it as `"workspace_id\nactor\nhlc"`
/// to match the receive-side parser in [`crate::engine_gossip`].
pub(crate) type Announce = (String, Hlc);

use crate::engine_pairing::{pair_host_on_hub, pair_join_on_hub, PairingHub};
use crate::engine_run::{run_iroh, RunContext};
use crate::identity::IrohIdentity;
use crate::peers::{PeerEntry, PeersStore};
// Wire protocol: `engine_sync` (initiator) + `engine_serve` (responder), re-exported
// so `crate::engine::{delta_sync, SyncProtocolHandler}` keeps resolving everywhere.
pub(crate) use crate::{engine_serve::SyncProtocolHandler, engine_sync::delta_sync};

/// iroh-based P2P transport.
///
/// Spawns a tokio runtime in a dedicated background thread.
/// All iroh I/O runs inside that runtime; the `SyncTransport` API is sync.
#[derive(Clone)]
pub struct IrohSyncTransport {
    identity: Arc<IrohIdentity>,
    peers: Arc<Mutex<PeersStore>>,
    /// Relay URL for the sync endpoint, from `[sync] relay_url` in the user
    /// config. `None` (or empty, normalized to `None` by `SyncConfig::relay_url`)
    /// uses outl's default relay (`relay.outl.app`); `Some(url)` swaps in a
    /// different relay via [`crate::bind::bind_ipv4_only`]. The one-shot
    /// pairing and status endpoints read the same config value themselves
    /// (`device::configured_relay_url`); only test endpoints pass `None`.
    relay_url: Option<String>,
    /// Sender used to trigger graceful shutdown.
    shutdown_tx: Arc<Mutex<Option<tokio::sync::oneshot::Sender<()>>>>,
    /// Sender that pushes local-op announcements into the gossip task.
    ///
    /// Populated by `start()`; `announce_local_ops` sends through it. `None`
    /// before the transport starts (or after the runtime tears down).
    announce_tx: Arc<Mutex<Option<tokio::sync::mpsc::UnboundedSender<Announce>>>>,
    /// Sender that triggers an immediate forced sync pass against all peers.
    ///
    /// Populated by `start()`; `sync_now()` sends a unit through it, drained by
    /// the `drain_sync_now` task (`crate::engine_run`). `None` before the transport
    /// starts (or after the runtime tears down), so `sync_now()` is a no-op when
    /// nothing is running — same guard shape as `announce_tx`.
    pub(crate) sync_now_tx: Arc<Mutex<Option<tokio::sync::mpsc::UnboundedSender<()>>>>,
    /// Feeds [`Self::resume_network`] calls to the runtime. `None` before
    /// `start()` and after `shutdown()`.
    pub(crate) resume_tx: Arc<Mutex<Option<tokio::sync::mpsc::UnboundedSender<()>>>>,
    /// The connection pool of the running session, `None` between sessions.
    pub(crate) live_conns: Arc<Mutex<Option<crate::peer_conn::PeerConnections>>>,
    /// Per-peer reachability, written by the transport's own dials (boot
    /// connect, catch-up loop, gossip-triggered sync, inbound serve) and read
    /// by `peer_health()` for the GUI status indicator.
    ///
    /// This is the whole reason the status path no longer binds a transient
    /// probe endpoint: a second endpoint sharing the device identity hijacks
    /// the relay route from this long-lived sync endpoint. See `crate::health`.
    health: PeerHealthMap,
    /// Pairing coordinator, published by `run_iroh` once the live endpoint is
    /// bound. `pair_host` / `pair_join` reach the live endpoint + peer store
    /// through it, so GUI pairing reuses the one sync endpoint instead of
    /// binding a second one with the same identity. See `crate::engine_pairing`.
    /// `None` until the transport has started (and again after shutdown).
    pub(crate) pairing_hub: Arc<Mutex<Option<Arc<PairingHub>>>>,
    /// Count of **completed forced sync passes** (each `sync_now` request that
    /// finished its full dial cycle over every peer in `peers.json`).
    ///
    /// Incremented by the `drain_sync_now` task when `force_sync_all` returns —
    /// i.e. every peer dial in that pass either succeeded or failed. Read via
    /// [`Self::completed_sync_passes`] so a caller that fired `sync_now()` can
    /// observe completion (snapshot before, poll until it advances) instead of
    /// sleeping a fixed worst-case window. This is what lets the iOS background
    /// FFI return early and hand the unused window back to the OS.
    pub(crate) sync_passes: Arc<AtomicU64>,
    /// Count of forced sync passes **requested** — bumped by
    /// [`Self::sync_now_seq`] as it hands a request to the drain task.
    ///
    /// Paired with `sync_passes` this turns "a pass finished" into "**my** pass
    /// finished". The drain is a FIFO unbounded channel that bumps
    /// `sync_passes` exactly once per drained request, so request *n* is done
    /// the moment `sync_passes >= n` — no correlation id, no per-request
    /// channel.
    ///
    /// Without it a waiter can only poll "did the counter move", which any
    /// *other* request satisfies. That is not hypothetical: the mobile client
    /// fires `sync_now()` on a 3s foreground timer, so an iOS background flush
    /// snapshotting the counter observed the in-flight foreground pass complete
    /// ~250ms later, released its `beginBackgroundTask` assertion, and let iOS
    /// suspend the process — with the pass it was waiting for still queued.
    /// The mechanism built to finish the sync was ending it.
    ///
    /// **Neither counter is ever reset, and a transport is single-use.**
    /// `start()` installs a fresh channel but keeps both `Arc`s, so a
    /// `shutdown()` that leaves requests undrained shifts the two apart by
    /// exactly that many, and every later waiter then sits until its cap.
    /// Every client builds a new transport instead of restarting one
    /// (`build_default_transport`), so this is a contract to keep rather than
    /// a bug to fix — but it is a contract, so it is written down. Restarting
    /// one means resetting both together, and only while no waiter is live.
    pub(crate) sync_requests: Arc<AtomicU64>,
    /// Count of inbound responder-side `serve` exchanges currently running,
    /// bumped for the duration of every accepted sync (RAII, see
    /// [`crate::coordination::begin_inbound_serve`]).
    ///
    /// Owned by the transport, not by `run_iroh`, because
    /// [`Self::inbound_serves`] must read it from outside the runtime. The
    /// outbound in-flight set stays inside `run_iroh`: nothing outside needs
    /// it, and a background caller waiting on our own dials can never finish
    /// while a peer is unreachable.
    pub(crate) inbound_serves: InboundServes,
    /// What this transport has moved and who it reached, read by
    /// [`Self::traffic`] and [`Self::peers_reached_since`]. Written only by the
    /// two exchange paths (`engine_sync` / `engine_serve`); see `crate::traffic`.
    pub(crate) traffic: Arc<SyncTraffic>,
    /// Sink for [`outl_actions::SyncProgress`] updates, registered by the GUI
    /// bridge via `set_progress_sink` **before** `start()`. Read once in
    /// `start()` to build the [`crate::progress::ProgressSink`] threaded through
    /// the initiator-side sync paths. `None` (no GUI, or the CLI/tests) makes
    /// every progress emit a no-op — it is purely cosmetic, never load-bearing.
    progress_tx: Arc<Mutex<Option<std::sync::mpsc::Sender<outl_actions::SyncProgress>>>>,
    /// This device's endpoint claim, attached by [`crate::build_transport`].
    ///
    /// **`start()` takes it out of here and moves it into the `outl-iroh-sync`
    /// thread**, so the claim ends exactly when `run_iroh` returns — and the
    /// reason is that neither neighbour of that instant is safe.
    ///
    /// *Released too early* — the transport holding it and being dropped while
    /// the thread is still inside `router.shutdown()` + `endpoint.close()`.
    /// [`SyncTransport::shutdown`] only sends the oneshot and returns, so a
    /// desktop workspace switch drops the transport immediately afterwards:
    /// another process could take the lease and bind while the outgoing
    /// endpoint is still registered on the relay. Two endpoints on one node id
    /// is the collision this lease exists to prevent.
    ///
    /// *Released too late* — the transport holding it after the thread is gone.
    /// `bind()` is the only `?` in `run_iroh`, so a failed bind kills the thread
    /// while the client keeps the transport in its slot for the rest of the
    /// process. Nothing on the device could ever bind again, and the MCP server
    /// never re-asks (it early-returns on a populated slot): issue #220 back,
    /// this time with a padlock on it.
    ///
    /// Owning the lease from the thread makes both impossible: the endpoint and
    /// the claim on it live and die in the same scope.
    ///
    /// `None` for a transport built directly through [`IrohSyncTransport::new`]
    /// (tests, `pair`), which is the caller promising no other endpoint is up,
    /// and `None` again once `start()` has taken it. A transport that is built
    /// but **never** started keeps holding it (the `outl sync` path that exits
    /// early), which is what we want: no other process may bind while this one
    /// still might.
    endpoint_lease: Arc<Mutex<Option<crate::lease::EndpointLease>>>,
}

// The concurrency handles the sync tasks coordinate through live in
// `coordination`; re-exported so `crate::engine::AppendLock` and friends keep
// resolving for `engine_sync` / `engine_catchup` / `engine_gossip` /
// `engine_pairing` / `test_support`.
pub(crate) use crate::coordination::{
    try_acquire_in_flight, AppendLock, InFlightPeers, InboundServes, SharedWorkspaceId,
};

impl std::fmt::Debug for IrohSyncTransport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IrohSyncTransport")
            .field("node_id", &self.identity.node_id().fmt_short().to_string())
            .finish()
    }
}

impl IrohSyncTransport {
    /// Create a new transport. Call `SyncTransport::start` to activate it.
    ///
    /// `relay_url` comes from `[sync] relay_url` in the user config
    /// (`outl_config::SyncConfig::relay_url`). `None` uses outl's default relay
    /// (`relay.outl.app`); `Some(url)` points the long-lived sync endpoint at a
    /// different relay.
    pub fn new(identity: IrohIdentity, peers: PeersStore, relay_url: Option<String>) -> Self {
        Self {
            identity: Arc::new(identity),
            peers: Arc::new(Mutex::new(peers)),
            relay_url,
            shutdown_tx: Arc::new(Mutex::new(None)),
            announce_tx: Arc::new(Mutex::new(None)),
            sync_now_tx: Arc::new(Mutex::new(None)),
            resume_tx: Arc::new(Mutex::new(None)),
            live_conns: Arc::new(Mutex::new(None)),
            health: PeerHealthMap::default(),
            pairing_hub: Arc::new(Mutex::new(None)),
            sync_passes: Arc::new(AtomicU64::new(0)),
            sync_requests: Arc::new(AtomicU64::new(0)),
            inbound_serves: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            traffic: Arc::new(SyncTraffic::default()),
            progress_tx: Arc::new(Mutex::new(None)),
            endpoint_lease: Arc::new(Mutex::new(None)),
        }
    }

    /// Attach the device endpoint lease this transport was authorised by.
    ///
    /// Called only from [`crate::build_transport`], which is the one place that
    /// acquires a lease. The transport parks it until `start()` hands it to the
    /// endpoint thread, so a client never has to keep a separate guard alive —
    /// and never gets the chance to drop one while its endpoint keeps running.
    /// See the `endpoint_lease` field for why the thread, and not the
    /// transport, is where the claim ends.
    pub(crate) fn with_endpoint_lease(self, lease: crate::lease::EndpointLease) -> Self {
        *self
            .endpoint_lease
            .lock()
            .expect("endpoint lease mutex poisoned") = Some(lease);
        self
    }

    /// Host one pairing session over the **live sync endpoint** and return the
    /// stored [`PeerEntry`] once a device completes the handshake.
    ///
    /// `on_ticket` fires synchronously the moment the ticket is known, so the
    /// GUI can render the QR while the user walks it to the second device; the
    /// future then resolves on a successful pair (or a timeout). The handshake
    /// runs on the transport's own tokio runtime via the live endpoint's
    /// [`PAIRING_ALPN`](crate::PAIRING_ALPN) router handler — **no second endpoint is bound**, so the
    /// relay route the sync endpoint owns is never hijacked.
    ///
    /// Returns an error if the transport hasn't started yet (no live endpoint to
    /// pair through). GUI clients call this instead of [`crate::host_pairing`].
    pub async fn pair_host<F>(&self, alias: Option<String>, on_ticket: F) -> Result<PeerEntry>
    where
        F: FnOnce(&str) + Send + 'static,
    {
        let hub = self.require_hub()?;
        pair_host_on_hub(hub, alias, on_ticket).await
    }

    /// Join a pairing session from a host's `ticket` over the **live sync
    /// endpoint**, persisting the host as a peer and kicking an immediate sync.
    ///
    /// Like [`Self::pair_host`], this dials out over the one long-lived endpoint
    /// (no second bind). Returns an error if the transport hasn't started yet.
    /// GUI clients call this instead of [`crate::join_pairing`].
    pub async fn pair_join(&self, ticket: String, alias: Option<String>) -> Result<PeerEntry> {
        let hub = self.require_hub()?;
        pair_join_on_hub(hub, ticket, alias).await
    }

    /// Fetch the live pairing hub, or error if the transport hasn't started.
    fn require_hub(&self) -> Result<Arc<PairingHub>> {
        self.pairing_hub
            .lock()
            .expect("pairing hub mutex poisoned")
            .clone()
            .context("iroh transport not started yet; cannot pair (no live endpoint)")
    }

    /// List known peers.
    pub fn peers(&self) -> Vec<PeerEntry> {
        self.peers
            .lock()
            .expect("peers mutex poisoned")
            .list()
            .to_vec()
    }

    /// Remove a peer by node_id prefix. Returns true if removed.
    pub fn remove_peer(&self, prefix: &str) -> Result<bool> {
        self.peers
            .lock()
            .expect("peers mutex poisoned")
            .remove(prefix)
    }
}

impl SyncTransport for IrohSyncTransport {
    fn start(
        &self,
        workspace_root: PathBuf,
        actor: ActorId,
        peer_ready_tx: std::sync::mpsc::Sender<()>,
    ) {
        // The one field that is MOVED, not cloned: the device endpoint lease
        // belongs to the endpoint, and the endpoint lives on the thread below.
        // Leaving it on the transport strands it when `run_iroh` dies on a
        // failed `bind()`, and releases it too early when the client drops the
        // transport right after `shutdown()`. See the field doc.
        let endpoint_lease = self
            .endpoint_lease
            .lock()
            .expect("endpoint lease mutex poisoned")
            .take();

        // Snapshot the progress sink registered by the GUI bridge (if any).
        // Purely cosmetic: a missing sink makes every progress emit a no-op.
        let progress = match self
            .progress_tx
            .lock()
            .expect("progress mutex poisoned")
            .clone()
        {
            Some(tx) => crate::progress::ProgressSink::new(tx),
            None => crate::progress::ProgressSink::default(),
        };

        // Resolve the STABLE, SHARED workspace identity once, before binding.
        // Generated + persisted at `<root>/.outl/workspace-id` on first open
        // (migration path for existing workspaces); the same bytes on every
        // paired device. This is what the gossip topic + sync request key on,
        // NOT the local path (which differs per device). A read/create failure
        // falls back to an ephemeral id so the transport still boots; it just
        // won't agree with peers until the file is readable.
        let workspace_id = match WorkspaceId::read_or_create(&workspace_root) {
            Ok(id) => id,
            Err(e) => {
                warn!("workspace id read/create failed ({e}); using ephemeral id");
                WorkspaceId::new()
            }
        };

        let (shutdown_tx, mut shutdown_rx) = tokio::sync::oneshot::channel::<()>();
        *self.shutdown_tx.lock().expect("shutdown mutex poisoned") = Some(shutdown_tx);

        // Bridge the sync side (`announce_local_ops`) to the tokio gossip task.
        let (announce_tx, announce_rx) = tokio::sync::mpsc::unbounded_channel::<Announce>();
        *self.announce_tx.lock().expect("announce mutex poisoned") = Some(announce_tx);

        // Bridge the sync side (`sync_now`) to the forced-sync drain task.
        let (sync_now_tx, sync_now_rx) = tokio::sync::mpsc::unbounded_channel::<()>();
        *self.sync_now_tx.lock().expect("sync_now mutex poisoned") = Some(sync_now_tx);

        // Bridge the sync side (`resume_network`) to the session loop.
        let (resume_tx, resume_rx) = tokio::sync::mpsc::unbounded_channel::<()>();
        *self.resume_tx.lock().expect("resume mutex poisoned") = Some(resume_tx);

        let identity = self.identity.clone();
        let peers = self.peers.clone();
        let health = self.health.clone();
        let pairing_hub = self.pairing_hub.clone();
        let live_conns = self.live_conns.clone();
        let relay_url = self.relay_url.clone();
        let sync_passes = self.sync_passes.clone();
        let sync_requests = self.sync_requests.clone();
        let sync_now_tx = self.sync_now_tx.clone();
        let inbound_serves = self.inbound_serves.clone();
        let traffic = self.traffic.clone();

        std::thread::Builder::new()
            .name("outl-iroh-sync".into())
            .spawn(move || {
                // Declared FIRST so it is dropped LAST: the runtime below drops
                // before it, so the endpoint is closed and its tasks are gone by
                // the time the device's claim is released.
                let _endpoint_lease = endpoint_lease;

                let rt = tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .build()
                    .expect("tokio runtime for iroh sync");

                let ctx = RunContext {
                    identity,
                    peers,
                    health,
                    pairing_hub,
                    live_conns,
                    relay_url,
                    sync_passes,
                    sync_requests,
                    sync_now_tx,
                    inbound_serves,
                    traffic,
                    runtime: rt.handle().clone(),
                    workspace_root,
                    workspace_id: Arc::new(std::sync::RwLock::new(workspace_id)),
                    actor,
                    peer_ready_tx,
                    progress,
                    announce_rx: Arc::new(tokio::sync::Mutex::new(announce_rx)),
                    sync_now_rx: Arc::new(tokio::sync::Mutex::new(sync_now_rx)),
                };
                rt.block_on(async move {
                    if let Err(e) = run_iroh(ctx, resume_rx, &mut shutdown_rx).await {
                        warn!("iroh sync exited with error: {e:#}");
                    }
                });
            })
            .expect("spawn outl-iroh-sync thread");
    }

    fn set_progress_sink(&self, tx: std::sync::mpsc::Sender<outl_actions::SyncProgress>) {
        // Stash it; `start()` reads it once to build the threaded `ProgressSink`.
        // Registering after `start()` has no effect (the sink was already
        // snapshotted) — the GUI bridge always calls this first, by contract.
        *self.progress_tx.lock().expect("progress mutex poisoned") = Some(tx);
    }

    fn announce_local_ops(&self, workspace_id: &str, hlc: outl_core::hlc::Hlc) {
        // Two wake-up paths, fired together, because either one alone is too
        // weak for reliable real-time propagation:
        //
        // 1. Gossip announce — light, but only reaches peers already joined to
        //    the gossip swarm. Across different networks the swarm often hasn't
        //    formed (the flaky iroh 1.0 multipath connect), so the announce
        //    never crosses and the edit only lands on the peer's next catch-up
        //    tick — what felt like "sync is slow, I had to hit refresh".
        // 2. A forced sync pass — dials every known peer directly and runs the
        //    bidirectional delta-sync, PUSHING the new ops without depending on
        //    the gossip swarm. This is exactly what the manual refresh button
        //    does, now fired automatically on every commit so desktop→mobile
        //    propagates on its own. The in-flight guard + cheap no-op delta-sync
        //    (matching vector clocks) keep a burst of edits from piling up dials.
        if let Some(tx) = self
            .announce_tx
            .lock()
            .expect("announce mutex poisoned")
            .as_ref()
        {
            let _ = tx.send((workspace_id.to_string(), hlc));
        }
        if let Some(tx) = self
            .sync_now_tx
            .lock()
            .expect("sync_now mutex poisoned")
            .as_ref()
        {
            let _ = tx.send(());
        }
    }

    fn shutdown(&self) {
        // Signal only — the teardown (`router.shutdown()` + `endpoint.close()`)
        // happens on the sync thread after this returns, and the endpoint lease
        // is released there, at the end of it. Callers routinely drop the
        // transport the moment this returns (desktop workspace switch); that
        // must NOT hand the device's endpoint to another process while this one
        // is still on the relay. See the `endpoint_lease` field.
        if let Ok(mut resume) = self.resume_tx.lock() {
            *resume = None;
        }
        if let Some(tx) = self
            .shutdown_tx
            .lock()
            .expect("shutdown mutex poisoned")
            .take()
        {
            let _ = tx.send(());
        }
    }

    fn peer_health(&self) -> Vec<PeerHealthSnapshot> {
        self.health.snapshot()
    }

    fn sync_now(&self) {
        // Fire-and-forget wrapper over `sync_now_seq`, which owns the enqueue
        // (and the runtime-is-down no-op, same contract as `announce_local_ops`).
        // Callers that need to know when *their* pass finished use the
        // sequenced form directly.
        let _ = self.sync_now_seq();
    }
}

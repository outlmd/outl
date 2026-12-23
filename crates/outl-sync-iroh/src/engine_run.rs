//! The transport's runtime: one endpoint session at a time.
//!
//! Split from `engine.rs`, which owns the `IrohSyncTransport` struct and its
//! sync-side API. [`run_iroh`] runs on the `outl-iroh-sync` thread and keeps a
//! [`Session`] (endpoint, pool, router and tasks) alive until shutdown. A
//! resume that finds the endpoint dead replaces the session on the same thread,
//! with the same identity, peers, relay and endpoint lease
//! (`crate::engine_resume`).

use std::path::PathBuf;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result};
use iroh::protocol::Router;
use iroh_gossip::{Gossip, TopicId};
use outl_core::id::ActorId;
use outl_core::WorkspaceId;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use tokio::task::JoinHandle;
use tracing::{debug, info, warn};

use crate::coordination::{
    try_acquire_in_flight, AppendLock, InFlightPeers, InboundServes, SharedWorkspaceId,
};
use crate::engine::{delta_sync, Announce, SyncProtocolHandler};
use crate::engine_assets::AssetProtocolHandler;
use crate::engine_catchup::{catch_up_loop, drain_sync_now};
use crate::engine_observe::enqueue_forced_pass;
use crate::engine_pairing::{drain_pair_completions, PairingHub, PairingProtocolHandler};
use crate::engine_resume::{next_resume, recover, Recovery};
use crate::engine_snapshot::SnapshotProtocolHandler;
use crate::health::PeerHealthMap;
use crate::identity::IrohIdentity;
use crate::peer_conn::PeerConnections;
use crate::peers::PeersStore;
use crate::protocol::{ASSET_ALPN, PAIRING_ALPN, SNAPSHOT_ALPN, SYNC_ALPN};
use crate::traffic::SyncTraffic;

/// How long a rebuild waits for the outgoing endpoint to finish closing.
const CLOSE_TIMEOUT: Duration = Duration::from_secs(10);

/// A receiver that outlives the session draining it. The draining task holds
/// the lock, so teardown must await the task before the next one can take over.
pub(crate) type SharedReceiver<T> = Arc<tokio::sync::Mutex<UnboundedReceiver<T>>>;

/// What every session is built from, kept across rebuilds.
///
/// Holds only the pieces the runtime needs, never a clone of the transport:
/// dropping the last transport is what drops `shutdown_tx` and ends the thread.
pub(crate) struct RunContext {
    pub(crate) identity: Arc<IrohIdentity>,
    pub(crate) peers: Arc<Mutex<PeersStore>>,
    pub(crate) health: PeerHealthMap,
    pub(crate) pairing_hub: Arc<Mutex<Option<Arc<PairingHub>>>>,
    pub(crate) live_conns: Arc<Mutex<Option<PeerConnections>>>,
    pub(crate) relay_url: Option<String>,
    pub(crate) sync_passes: Arc<AtomicU64>,
    pub(crate) sync_requests: Arc<AtomicU64>,
    pub(crate) sync_now_tx: Arc<Mutex<Option<UnboundedSender<()>>>>,
    pub(crate) inbound_serves: InboundServes,
    pub(crate) traffic: Arc<SyncTraffic>,
    pub(crate) runtime: tokio::runtime::Handle,
    pub(crate) workspace_root: PathBuf,
    /// Shared, live workspace identity. `delta_sync`/serve read it at call
    /// time, and pairing adoption (via the hub) writes it, so a joiner that
    /// adopts the host's id starts syncing as that workspace immediately.
    pub(crate) workspace_id: SharedWorkspaceId,
    pub(crate) actor: ActorId,
    pub(crate) peer_ready_tx: std::sync::mpsc::Sender<()>,
    pub(crate) progress: crate::progress::ProgressSink,
    pub(crate) announce_rx: SharedReceiver<Announce>,
    pub(crate) sync_now_rx: SharedReceiver<()>,
}

/// Everything bound to one endpoint.
pub(crate) struct Session {
    pub(crate) endpoint: iroh::Endpoint,
    pub(crate) router: Router,
    pub(crate) conns: PeerConnections,
    pub(crate) in_flight: InFlightPeers,
    tasks: [JoinHandle<()>; 4],
    /// The published slots, cleared by [`Session::stop`].
    pairing_hub: Arc<Mutex<Option<Arc<PairingHub>>>>,
    live_conns: Arc<Mutex<Option<PeerConnections>>>,
}

impl Session {
    /// Tear the session down and return once its endpoint is closed.
    async fn stop(self) {
        // Drop the published hub FIRST: the endpoint is about to close, so any
        // later `pair_host` / `pair_join` must error ("not started") rather than
        // touch a dead endpoint, and `is_running` must stop reading `true`
        // before the drain below goes away.
        *self.pairing_hub.lock().expect("pairing hub mutex poisoned") = None;
        *self.live_conns.lock().expect("live pool mutex poisoned") = None;
        for task in &self.tasks {
            task.abort();
        }
        // Awaited, so the shared receivers are unlocked for the next session.
        for task in self.tasks {
            let _ = task.await;
        }
        // Close pooled connections before the endpoint goes: peers then see a
        // clean close instead of waiting out an idle timeout, which is what
        // makes a restarted device look offline to its peers for a minute.
        self.conns.close_all(b"shutdown");
        self.router.shutdown().await.ok();
        self.endpoint.close().await;
        // Both calls above return early when a close is already under way.
        while !self.endpoint.is_closed() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
}

/// Run sessions until shutdown. Only a failed first bind is an error.
pub(crate) async fn run_iroh(
    ctx: RunContext,
    mut resume_rx: UnboundedReceiver<()>,
    shutdown_rx: &mut tokio::sync::oneshot::Receiver<()>,
) -> Result<()> {
    let mut session = start_session(&ctx).await?;
    loop {
        // Shutdown wins at every await inside the other arm.
        let rebuild = tokio::select! {
            biased;
            _ = &mut *shutdown_rx => false,
            () = serve_resumes(&ctx, &session, &mut resume_rx) => true,
        };
        let mut closing = tokio::spawn(session.stop());
        if !rebuild {
            if tokio::time::timeout(CLOSE_TIMEOUT, &mut closing)
                .await
                .is_err()
            {
                warn!("iroh endpoint did not close in time");
            }
            return Ok(());
        }
        let next = tokio::select! {
            biased;
            _ = &mut *shutdown_rx => None,
            next = reopen(&ctx, closing, &mut resume_rx) => next,
        };
        let Some(next) = next else {
            return Ok(());
        };
        session = next;
        enqueue_forced_pass(&ctx.sync_now_tx, &ctx.sync_requests);
    }
}

/// Handle resume requests on a live session. Returns when it has to be rebuilt.
async fn serve_resumes(ctx: &RunContext, session: &Session, resume_rx: &mut UnboundedReceiver<()>) {
    while next_resume(resume_rx).await {
        if recover(ctx, session).await == Recovery::Rebuild {
            return;
        }
    }
    // Every sender is gone, so shutdown is on its way.
    std::future::pending::<()>().await;
}

/// Bind the replacement session, only once the previous endpoint has closed:
/// two endpoints on one node id must never be up at the same time. A failure
/// waits for the next resume. `None` when no resume can arrive anymore.
async fn reopen(
    ctx: &RunContext,
    mut closing: JoinHandle<()>,
    resume_rx: &mut UnboundedReceiver<()>,
) -> Option<Session> {
    let mut closed = false;
    loop {
        if !closed {
            closed = tokio::time::timeout(CLOSE_TIMEOUT, &mut closing)
                .await
                .is_ok();
        }
        if !closed {
            warn!("resume: previous endpoint still closing, not binding a second one");
        } else {
            match start_session(ctx).await {
                Ok(session) => return Some(session),
                Err(e) => warn!("resume: rebuilding the endpoint failed: {e:#}"),
            }
        }
        if !next_resume(resume_rx).await {
            return None;
        }
    }
}

/// Bind the endpoint, mount the protocols and spawn the sync tasks.
///
/// The bind is the only await, so dropping this future leaves nothing behind.
async fn start_session(ctx: &RunContext) -> Result<Session> {
    // Build the iroh endpoint with our identity and the n0 discovery preset.
    //
    // Advertise ALL the ALPNs on the ONE endpoint (one endpoint per identity —
    // a separate endpoint would hijack the relay route and kill sync):
    // `SYNC_ALPN` for op-sync, `PAIRING_ALPN` so GUI pairing rides this same
    // endpoint, `SNAPSHOT_ALPN` so a freshly-paired peer can pull this device's
    // materialized snapshot (Phase 2 snapshot sync), and `ASSET_ALPN` so peers
    // can transfer content-addressed binary assets (uploaded files) that never
    // enter the op log (see `crate::engine_assets`).
    //
    // STOPGAP: IPv4-only bind. iroh 1.0.0 multipath stalls on unreachable IPv6
    // direct paths; binding IPv4-only stops this endpoint from advertising a
    // dead global IPv6 addr to peers. Relay + LAN-IPv4 direct stay. Revert to
    // the plain dual-stack builder when iroh > 1.0.0 ships the multipath
    // fallback fix. See `crate::bind`.
    //
    // `relay_url` (from `[sync] relay_url`) selects the relay this long-lived
    // endpoint registers with: `None` uses outl's `relay.outl.app` default,
    // `Some(url)` swaps in a different relay. CLI pairing / status read the
    // same value (`device::configured_relay_url`, issue #418).
    let endpoint = crate::bind::bind_ipv4_only(
        ctx.relay_url.as_deref(),
        ctx.identity.secret_key(),
        vec![
            SYNC_ALPN.to_vec(),
            PAIRING_ALPN.to_vec(),
            SNAPSHOT_ALPN.to_vec(),
            ASSET_ALPN.to_vec(),
        ],
        crate::bind::Advertise::Yes,
    )
    .await
    .context("bind iroh endpoint")?;

    info!(node_id = %endpoint.id().fmt_short(), "iroh endpoint bound");

    let workspace_root = ctx.workspace_root.clone();
    let workspace_id = ctx.workspace_id.clone();
    let actor = ctx.actor;
    let peer_ready_tx = ctx.peer_ready_tx.clone();
    let progress = ctx.progress.clone();

    // Process-wide append guard shared by every writer (boot, catch-up, gossip,
    // and the inbound serve side) so two batches never interleave on the same
    // ops-<actor>.jsonl. This is the load-bearing fix for the `}}}{` glued-op
    // corruption. See `AppendLock`. One per session is enough: teardown awaits
    // every writer of the previous one.
    let append_lock: AppendLock = Arc::new(tokio::sync::Mutex::new(()));
    // Defense in depth: skip launching a second delta_sync for a peer that
    // already has one running. See `InFlightPeers`.
    let in_flight = InFlightPeers::default();

    // One pool for every sync path. A connection opened by the boot connect is
    // the same one the catch-up loop, gossip-triggered sync and forced passes
    // reuse — which is the whole point: the connect is paid once per peer, not
    // once per sync.
    let conns =
        PeerConnections::with_recorders(endpoint.clone(), ctx.health.clone(), ctx.traffic.clone());

    let gossip = Gossip::builder().spawn(endpoint.clone());

    // The on-disk path peers.json lives at, so the catch-up loop below can
    // reload peers added by pairing AFTER this transport booted.
    let peers_path = ctx
        .peers
        .lock()
        .expect("peers mutex poisoned")
        .path()
        .to_path_buf();

    // The pairing hub the GUI's `pair_host` / `pair_join` reach the live
    // endpoint through. The router's PAIRING_ALPN handler shares the same hub,
    // so an inbound pairing dial completes the host-side handshake here instead
    // of on a second endpoint. `pair_done_rx` drives an immediate sync against
    // each freshly paired peer (see `drain_pair_completions`).
    let (pairing_hub, pair_done_rx, wid_changed_rx) = PairingHub::new(
        endpoint.clone(),
        ctx.identity.clone(),
        peers_path.clone(),
        ctx.runtime.clone(),
        workspace_root.clone(),
        workspace_id.clone(),
    );

    // Build router — registers gossip + our sync protocol + pairing.
    let router = Router::builder(endpoint.clone())
        .accept(iroh_gossip::ALPN, gossip.clone())
        .accept(
            SYNC_ALPN,
            SyncProtocolHandler {
                workspace_root: workspace_root.clone(),
                workspace_id: workspace_id.clone(),
                actor,
                peer_ready_tx: peer_ready_tx.clone(),
                append_lock: append_lock.clone(),
                inbound_serves: ctx.inbound_serves.clone(),
                health: ctx.health.clone(),
                traffic: ctx.traffic.clone(),
                endpoint: endpoint.clone(),
            },
        )
        .accept(
            PAIRING_ALPN,
            PairingProtocolHandler {
                hub: pairing_hub.clone(),
            },
        )
        .accept(
            SNAPSHOT_ALPN,
            SnapshotProtocolHandler {
                workspace_root: workspace_root.clone(),
                actor,
            },
        )
        .accept(
            ASSET_ALPN,
            AssetProtocolHandler {
                workspace_root: workspace_root.clone(),
            },
        )
        .spawn();

    // Published only now, with the router accepting: the hub slot is what
    // `IrohSyncTransport::is_running` reads. The sync-now channel was installed
    // by `start()` long before, so a caller that waits for readiness never sees
    // `sync_now_seq() == 0` while this is `Some`.
    *ctx.live_conns.lock().expect("live pool mutex poisoned") = Some(conns.clone());
    *ctx.pairing_hub.lock().expect("pairing hub mutex poisoned") = Some(pairing_hub.clone());

    // Drain pair-completions: dial each freshly paired peer once for an
    // immediate delta_sync (reuses the append lock + in-flight guard + health
    // map) so a new device syncs without waiting for the 8s catch-up tick.
    let pair_sync = tokio::spawn(drain_pair_completions(
        pair_done_rx,
        conns.clone(),
        workspace_root.clone(),
        workspace_id.clone(),
        actor,
        peer_ready_tx.clone(),
        append_lock.clone(),
        in_flight.clone(),
        progress.clone(),
    ));

    // Connect to known peers (never this device, issue #711) for an initial
    // delta sync, by full EndpointAddr (id + relay): more reliable than the id.
    let known_peers = (ctx.peers.lock().expect("peers mutex poisoned")).dial_targets(endpoint.id());
    for peer in &known_peers {
        let Ok(addr) = peer.iroh_endpoint_addr() else {
            continue;
        };
        let conns = conns.clone();
        let wr = workspace_root.clone();
        let wid = workspace_id.clone();
        let tx = peer_ready_tx.clone();
        let lock = append_lock.clone();
        let in_flight = in_flight.clone();
        let prog = progress.clone();
        let nid = addr.id;
        let has_direct = !addr.is_empty();
        let label = crate::peer_label::log_label(peer);
        tokio::spawn(async move {
            let Some(_in_flight) = try_acquire_in_flight(&in_flight, nid) else {
                debug!("boot: sync to {label} already in flight, skipping");
                return;
            };
            info!(
                peer = %label,
                has_direct_addrs = has_direct,
                "boot: connecting to peer for initial sync"
            );
            let wid_snapshot = wid.read().expect("workspace id rwlock poisoned").clone();
            match delta_sync(&conns, addr, &wr, &wid_snapshot, actor, tx, &lock, &prog).await {
                Ok(()) => info!("boot: initial sync to {label} ok"),
                // Reachability belongs to the connection pool now.
                Err(e) => warn!("boot: initial sync to {label} failed: {e}"),
            }
        });
    }

    // Gossip supervisor: real-time op-announce + mesh-membership over the topic
    // derived from the STABLE, SHARED workspace id (NOT the local path — that
    // differs per device and is what broke cross-device gossip). Two paired
    // devices share one id, so they land on the same topic.
    //
    // Unlike the old fire-and-forget subscribe, this is a supervisor task that
    // RE-SUBSCRIBES when the workspace id changes at runtime: a joiner that pairs
    // after boot adopts the host's id, and the supervisor swaps to `blake3(new
    // id)` so live gossip flows without a restart (item 1 of the resume-sync
    // fix). It also runs even with zero peers at boot, so a device that pairs
    // later still gets a live subscription via the id-change path. Reuses the
    // same `Gossip`/`Endpoint` — one endpoint per identity stays intact. See
    // `crate::engine_gossip`.
    let gossip_ctx = crate::engine_gossip::GossipCtx {
        gossip: gossip.clone(),
        endpoint: endpoint.clone(),
        conns: conns.clone(),
        workspace_root: workspace_root.clone(),
        workspace_id: workspace_id.clone(),
        actor,
        peer_ready_tx: peer_ready_tx.clone(),
        append_lock: append_lock.clone(),
        in_flight: in_flight.clone(),
        peers_path: peers_path.clone(),
        progress: progress.clone(),
    };
    let announce_rx = ctx.announce_rx.clone();
    let gossip_task = tokio::spawn(async move {
        let mut announce_rx = announce_rx.lock_owned().await;
        crate::engine_gossip::run_gossip(gossip_ctx, &mut *announce_rx, wid_changed_rx).await;
    });

    // Periodic catch-up loop: pick up peers paired AFTER boot and pull their
    // full history. The boot-time connect above only saw peers.json as it was
    // at start(); a device paired later writes to the same file but the running
    // transport never re-reads it, so its op-log history is never pulled (only
    // brand-new ops trickle in via gossip). This loop closes that gap.
    //
    // Its `wid_changed` is a second receiver on the same broadcast channel the
    // gossip supervisor uses: when the joiner adopts the host's id, the loop
    // clears its per-session `synced` dedup so it re-dials every peer under the
    // new id (item 2 of the resume-sync fix). Without this, the single
    // immediate post-pair sync marks the peer synced and the loop never
    // re-dials it again.
    let catchup = tokio::spawn(catch_up_loop(
        conns.clone(),
        peers_path.clone(),
        workspace_root.clone(),
        workspace_id.clone(),
        actor,
        peer_ready_tx.clone(),
        append_lock.clone(),
        in_flight.clone(),
        pairing_hub.subscribe_wid_changed(),
        progress.clone(),
    ));

    // Forced-sync drain: service GUI "sync now" / pull-to-refresh requests by
    // running an immediate delta_sync pass over every peer (reuses the append
    // lock + in-flight guard + health map). Without this the user's only way to
    // pull was to wait for the 8s catch-up tick. Each completed pass bumps
    // `sync_passes` so `completed_sync_passes()` observers (the iOS background
    // FFI) can return early instead of sleeping a worst-case window. See
    // `drain_sync_now`.
    let sync_now_rx = ctx.sync_now_rx.clone();
    let sync_passes = ctx.sync_passes.clone();
    let drain_conns = conns.clone();
    let drain_in_flight = in_flight.clone();
    let sync_now = tokio::spawn(async move {
        let mut sync_now_rx = sync_now_rx.lock_owned().await;
        drain_sync_now(
            &mut *sync_now_rx,
            drain_conns,
            peers_path,
            workspace_root,
            workspace_id,
            actor,
            peer_ready_tx,
            append_lock,
            drain_in_flight,
            sync_passes,
            progress,
        )
        .await;
    });

    Ok(Session {
        endpoint,
        router,
        conns,
        in_flight,
        tasks: [pair_sync, gossip_task, catchup, sync_now],
        pairing_hub: ctx.pairing_hub.clone(),
        live_conns: ctx.live_conns.clone(),
    })
}

/// Compute a deterministic gossip topic id from the STABLE, SHARED workspace id.
///
/// Keyed on [`WorkspaceId`], NOT the local path: two paired devices live at
/// different paths but share one id, so they must land on the same topic. This
/// is the load-bearing fix for the cross-device gossip bug — the old
/// `blake3(workspace_root)` produced a different topic per device, so gossip
/// never connected between real devices. `pub(crate)` so the integration test
/// can assert "same id, different paths → same topic".
pub(crate) fn workspace_topic_id(workspace_id: &WorkspaceId) -> TopicId {
    let hash = blake3::hash(workspace_id.as_str().as_bytes());
    TopicId::from_bytes(*hash.as_bytes())
}

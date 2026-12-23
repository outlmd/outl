//! `resume_network` on two running transports that meet through a loopback
//! relay: the connection that survived a suspension is never reused, and an
//! endpoint that died underneath is rebuilt on the same identity and lease.

#[allow(dead_code)]
mod common;

use std::collections::BTreeSet;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use outl_actions::SyncTransport;
use outl_core::id::ActorId;
use outl_sync_iroh::{
    test_support, workspace_peers_path, EndpointLease, IrohIdentity, IrohSyncTransport, PeerEntry,
    PeersStore,
};

use common::{disk_has_all_nodes, seed_ops, shared_wid, spawn_loopback_relay, STEP_TIMEOUT};

struct Device {
    ws: tempfile::TempDir,
    actor: ActorId,
    id: iroh::EndpointId,
    transport: IrohSyncTransport,
    _ready: mpsc::Receiver<()>,
}

impl Device {
    fn identity_path(ws: &tempfile::TempDir) -> PathBuf {
        ws.path().join("identity.key")
    }

    /// A device paired with nobody yet, on `relay`, sharing the workspace id.
    fn new(relay: &str) -> Self {
        let ws = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir_all(ws.path().join(".outl")).expect("dot dir");
        std::fs::write(ws.path().join(".outl/workspace-id"), shared_wid().as_str())
            .expect("workspace id");
        let identity = IrohIdentity::load_or_generate(&Self::identity_path(&ws)).expect("identity");
        let id = identity.node_id();
        let peers = PeersStore::load_or_default(&workspace_peers_path(ws.path())).expect("peers");
        let transport = IrohSyncTransport::new(identity, peers, Some(relay.to_string()));
        Self {
            ws,
            actor: ActorId::new(),
            id,
            transport,
            _ready: mpsc::channel().1,
        }
    }

    fn pair_with(&self, other: &Device, relay: &str) {
        PeersStore::load_or_default(&workspace_peers_path(self.ws.path()))
            .expect("load peers")
            .add(PeerEntry {
                node_id: other.id.to_string(),
                alias: None,
                relay_url: Some(relay.to_string()),
                endpoint_addr: None,
                added_at: "2026-01-01T00:00:00Z".to_string(),
            })
            .expect("pair");
    }

    fn start(&mut self) {
        let (tx, rx) = mpsc::channel();
        self._ready = rx;
        self.transport
            .start(self.ws.path().to_path_buf(), self.actor, tx);
    }

    /// New ops authored here, as node ids.
    fn write_ops(&self) -> BTreeSet<String> {
        seed_ops(self.ws.path(), self.actor, 3)
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    fn has(&self, nodes: &BTreeSet<String>) -> bool {
        disk_has_all_nodes(self.ws.path(), self.actor, nodes)
    }

    fn pooled_id(&self, peer: &Device) -> Option<usize> {
        let pool = test_support::live_pool(&self.transport)?;
        test_support::pooled_connection(&pool, peer.id).map(|conn| conn.stable_id())
    }
}

async fn eventually(what: &str, mut cond: impl FnMut() -> bool) {
    tokio::time::timeout(STEP_TIMEOUT, async {
        while !cond() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("timed out waiting for {what}"));
}

fn relay_url(addr: SocketAddr) -> String {
    format!("http://{addr}")
}

/// Two paired, running devices that have exchanged ops once.
async fn synced_pair(relay: &str) -> (Device, Device) {
    let mut a = Device::new(relay);
    let mut b = Device::new(relay);
    a.pair_with(&b, relay);
    b.pair_with(&a, relay);
    let from_a = a.write_ops();
    a.start();
    b.start();
    eventually("the first sync", || b.has(&from_a)).await;
    eventually("a pooled connection", || a.pooled_id(&b).is_some()).await;
    (a, b)
}

/// The relay goes away and comes back while the pool still holds a connection
/// QUIC calls usable. Resume drops it and the next exchange dials afresh.
#[tokio::test(flavor = "multi_thread")]
async fn resume_replaces_the_cached_connection_after_a_relay_restart() {
    let relay = spawn_loopback_relay().await;
    let addr = relay.http_addr().expect("relay http addr");
    let url = relay_url(addr);
    let (a, b) = synced_pair(&url).await;
    let before = a.pooled_id(&b).expect("cached");

    relay.shutdown().await.expect("stop relay");
    let mut config: iroh_relay::server::ServerConfig = Default::default();
    config.relay = Some(iroh_relay::server::RelayConfig::new(addr));
    let _relay = iroh_relay::server::Server::spawn(config)
        .await
        .expect("restart relay on the same port");

    let from_a = a.write_ops();
    assert!(a.transport.resume_network());

    eventually("the exchange after resume", || b.has(&from_a)).await;
    eventually("a fresh connection", || {
        a.pooled_id(&b).is_some_and(|id| id != before)
    })
    .await;

    a.transport.shutdown();
    b.transport.shutdown();
}

/// An endpoint closed underneath stays dead until resume rebuilds it, with the
/// same node id, and the device's lease is held the whole time.
#[tokio::test(flavor = "multi_thread")]
async fn resume_rebuilds_a_closed_endpoint_without_releasing_the_lease() {
    let relay = spawn_loopback_relay().await;
    let url = relay_url(relay.http_addr().expect("relay http addr"));
    let mut a = Device::new(&url);
    let mut b = Device::new(&url);
    a.pair_with(&b, &url);
    b.pair_with(&a, &url);
    let identity = Device::identity_path(&a.ws);
    let lease = EndpointLease::try_acquire(&identity).expect("lease");
    a.transport = test_support::with_endpoint_lease(a.transport.clone(), lease);
    let held = || EndpointLease::try_acquire(&identity).is_err();
    let first = a.write_ops();
    a.start();
    b.start();
    eventually("the first sync", || b.has(&first)).await;
    assert!(held(), "before the rebuild");

    assert!(test_support::close_live_endpoint(&a.transport).await);
    let from_a = a.write_ops();
    let from_b = b.write_ops();
    let seq = a.transport.sync_now_seq();
    b.transport.sync_now();
    eventually("the control pass", || {
        a.transport.completed_sync_passes() >= seq
    })
    .await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(!b.has(&from_a), "a closed endpoint cannot push");
    assert!(!a.has(&from_b), "nor be reached");

    assert!(a.transport.resume_network());
    eventually("both directions after the rebuild", || {
        assert!(held(), "during the rebuild");
        b.has(&from_a) && a.has(&from_b)
    })
    .await;

    assert!(a.transport.is_running());
    let pool = test_support::live_pool(&a.transport).expect("a live session");
    assert!(held(), "after the rebuild");
    drop(pool);

    a.transport.shutdown();
    b.transport.shutdown();
    eventually("the lease to be released", || !held()).await;
}

/// Shutdown wins over a recovery that is still debouncing or rebuilding.
#[tokio::test(flavor = "multi_thread")]
async fn shutdown_ends_the_thread_in_the_middle_of_a_resume() {
    let relay = spawn_loopback_relay().await;
    let url = relay_url(relay.http_addr().expect("relay http addr"));

    // Debouncing, then past the debounce and rebuilding.
    for wait in [Duration::ZERO, Duration::from_millis(520)] {
        let mut a = Device::new(&url);
        let identity = Device::identity_path(&a.ws);
        let lease = EndpointLease::try_acquire(&identity).expect("lease");
        a.transport = test_support::with_endpoint_lease(a.transport.clone(), lease);
        a.start();
        eventually("the transport", || a.transport.is_running()).await;
        assert!(test_support::close_live_endpoint(&a.transport).await);

        assert!(a.transport.resume_network());
        tokio::time::sleep(wait).await;
        a.transport.shutdown();

        assert!(!a.transport.resume_network());
        eventually("the lease to be released", || {
            EndpointLease::try_acquire(&identity).is_ok()
        })
        .await;
    }
}

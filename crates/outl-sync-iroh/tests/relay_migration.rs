//! Every device learns a peer's current home relay from that peer's own sync
//! exchange, so a relay stored at pairing time stops being forever.
//!
//! The case that bought it: every `peers.json` written before `relay.outl.app`
//! stores n0's old relay, and nothing rewrote it, so an upgraded mesh kept
//! dialing the old relay for each other indefinitely. Now each side of a
//! `SYNC_ALPN` exchange states the relay it is connected to (`home_relay` on
//! `SyncRequest` / `SyncResponse`) and the other stores it as the way back.
//!
//! Both sides are tested on purpose. A phone behind carrier NAT is never
//! dialed, so it learns the desktop's relay only from the *response*; the
//! desktop learns the phone's only from the *request*.

#[allow(dead_code)]
mod common;

use std::sync::mpsc;
use std::time::Duration;

use outl_core::id::ActorId;
use outl_sync_iroh::{test_support, workspace_peers_path, PeerEntry, PeersStore};

use common::{fresh_identity, shared_wid, spawn_loopback_relay, STEP_TIMEOUT};

/// The relay an older build stored for every peer, FQDN spelling included.
const LEGACY: &str = "https://use1-1.relay.avelino.outl.iroh.link./";

/// One device: its workspace, actor and endpoint.
struct Device {
    ws: tempfile::TempDir,
    actor: ActorId,
    endpoint: iroh::Endpoint,
}

impl Device {
    async fn bind(relay_url: &str) -> Self {
        let ws = tempfile::tempdir().expect("tempdir");
        let identity = fresh_identity(ws.path(), "device");
        let endpoint = test_support::bind_sync_endpoint_on(&identity, Some(relay_url))
            .await
            .expect("bind on the given relay");
        Self {
            ws,
            actor: ActorId::new(),
            endpoint,
        }
    }

    fn peers_path(&self) -> std::path::PathBuf {
        workspace_peers_path(self.ws.path())
    }

    /// The device's loopback address, with no relay: dialing it proves nothing
    /// about which relay the dialer has stored. Built from the bound socket,
    /// because `addr()` lists direct addresses only once a net report ran.
    fn loopback(&self) -> iroh::EndpointAddr {
        let port = self
            .endpoint
            .bound_sockets()
            .iter()
            .find(|s| s.is_ipv4())
            .expect("an IPv4 socket")
            .port();
        iroh::EndpointAddr::new(self.endpoint.id())
            .with_ip_addr(std::net::SocketAddr::from(([127, 0, 0, 1], port)))
    }

    /// Store `other` as a paired peer on the legacy relay, with its loopback
    /// address: what an old build's pairing left on disk.
    fn pair_on_legacy(&self, other: &Device) {
        let addr = other
            .loopback()
            .with_relay_url(LEGACY.parse().expect("legacy"));
        let entry = PeerEntry::from_endpoint_addr(&addr, None).expect("entry");
        PeersStore::load_or_default(&self.peers_path())
            .expect("load")
            .add(entry)
            .expect("seed peer");
    }

    fn stored_relay_of(&self, other: &Device) -> Option<String> {
        test_support::stored_peer(&self.peers_path(), other.endpoint.id()).relay_url
    }

    fn serve(&self) -> iroh::protocol::Router {
        let (tx, _rx) = mpsc::channel::<()>();
        // No `authorized_peers`: that would overwrite the seeded entries with
        // relay-less ones. The `pair_on_legacy` entries authorize the dialer.
        test_support::spawn_responder(
            self.endpoint.clone(),
            self.ws.path().to_path_buf(),
            shared_wid(),
            self.actor,
            tx,
            &[],
        )
    }

    async fn sync_to(&self, addr: iroh::EndpointAddr) {
        let (tx, _rx) = mpsc::channel::<()>();
        tokio::time::timeout(
            STEP_TIMEOUT,
            test_support::run_delta_sync(
                &self.endpoint,
                addr,
                self.ws.path(),
                &shared_wid(),
                self.actor,
                tx,
            ),
        )
        .await
        .expect("sync did not time out")
        .expect("sync succeeds");
    }
}

/// A and B bound on `relay_url`, each storing the other on the legacy relay,
/// with B answering.
async fn legacy_pair(relay_url: &str) -> (Device, Device, iroh::protocol::Router) {
    let a = Device::bind(relay_url).await;
    let b = Device::bind(relay_url).await;
    a.pair_on_legacy(&b);
    b.pair_on_legacy(&a);
    let router = b.serve();
    (a, b, router)
}

/// Wait until `endpoint` is registered with its home relay, and return the
/// URL it will announce.
async fn registered(endpoint: &iroh::Endpoint) -> String {
    let deadline = tokio::time::Instant::now() + STEP_TIMEOUT;
    loop {
        if let Some(relay) = test_support::home_relay(endpoint) {
            return relay;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "the endpoint never registered with the loopback relay",
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Poll `read` until it returns `want` (the serve side writes after its ack,
/// on a blocking task, so the initiator can return first).
async fn eventually(want: Option<String>, mut read: impl FnMut() -> Option<String>) {
    let deadline = tokio::time::Instant::now() + STEP_TIMEOUT;
    while read() != want && tokio::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(read(), want);
}

/// Two devices that stored each other on the legacy relay, now both homed on
/// a new one, learn it in a single exchange: the initiator from the response,
/// the responder from the request.
#[tokio::test(flavor = "multi_thread")]
async fn both_sides_learn_each_others_home_relay_in_one_exchange() {
    let relay = spawn_loopback_relay().await;
    let relay_url = format!("http://{}", relay.http_addr().expect("http addr"));
    let (a, b, _router) = legacy_pair(&relay_url).await;
    let a_home = registered(&a.endpoint).await;
    let b_home = registered(&b.endpoint).await;

    a.sync_to(b.loopback()).await;

    assert_eq!(
        a.stored_relay_of(&b),
        Some(b_home),
        "A learns B's relay from B's response",
    );
    eventually(Some(a_home), || b.stored_relay_of(&a)).await;

    relay.shutdown().await.expect("relay shutdown");
}

/// A device not connected to any relay (offline, still registering, or an old
/// build that never sends the field) announces nothing, and nothing stored is
/// cleared or replaced.
#[tokio::test(flavor = "multi_thread")]
async fn a_peer_not_registered_on_any_relay_announces_nothing() {
    // Nothing listens on the discard port, so neither endpoint ever connects.
    let (a, b, _router) = legacy_pair("http://127.0.0.1:9").await;
    assert_eq!(test_support::home_relay(&b.endpoint), None);

    a.sync_to(b.loopback()).await;
    tokio::time::sleep(Duration::from_millis(300)).await;

    assert_eq!(a.stored_relay_of(&b).as_deref(), Some(LEGACY));
    assert_eq!(b.stored_relay_of(&a).as_deref(), Some(LEGACY));
}

/// Once learned, an exchange that dials the stored entry (the catch-up shape)
/// writes nothing for the relay.
///
/// This pins the absence of a **write** only: `adopt_announced_relay` has its
/// own pre-check, so this test would pass even if the in-memory gate in front
/// of it were gone. The **read** is what the gate saves, and it is pinned
/// structurally instead: `adopt_announced_relay` takes a `LearnedRelay`, whose
/// only constructor is the gate, and `a_claim_already_stored_never_reaches_peers_json`
/// (`src/peers/relay_tests.rs`) asserts the gate stops a stored claim for the
/// catch-up dial, the gossip bare-id dial and the serve side alike.
///
/// The initiator's file is pinned byte for byte and by mtime. The responder's
/// is pinned on the relay only, because its direct-address refresh may still
/// legitimately record a new inbound path.
#[tokio::test(flavor = "multi_thread")]
async fn the_steady_state_exchange_does_not_write_peers_json() {
    let relay = spawn_loopback_relay().await;
    let relay_url = format!("http://{}", relay.http_addr().expect("http addr"));
    let (a, b, _router) = legacy_pair(&relay_url).await;
    let a_home = registered(&a.endpoint).await;
    let b_home = registered(&b.endpoint).await;
    a.sync_to(b.loopback()).await;
    eventually(Some(a_home.clone()), || b.stored_relay_of(&a)).await;
    assert_eq!(a.stored_relay_of(&b), Some(b_home.clone()));

    let a_path = a.peers_path();
    let before = std::fs::read(&a_path).expect("read");
    let mtime = std::fs::metadata(&a_path)
        .and_then(|m| m.modified())
        .expect("mtime");

    let dial = test_support::stored_peer(&a_path, b.endpoint.id())
        .iroh_endpoint_addr()
        .expect("resolve the stored entry");
    a.sync_to(dial).await;
    tokio::time::sleep(Duration::from_millis(300)).await;

    assert_eq!(std::fs::read(&a_path).expect("reread"), before);
    assert_eq!(
        std::fs::metadata(&a_path)
            .and_then(|m| m.modified())
            .expect("mtime"),
        mtime,
        "the initiator rewrote peers.json in the steady state",
    );
    assert_eq!(b.stored_relay_of(&a), Some(a_home));

    relay.shutdown().await.expect("relay shutdown");
}

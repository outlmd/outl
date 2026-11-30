//! Which relay `outl peer pair` goes through when `[sync] relay_url` names one.
//!
//! The bug this guards ([issue #418](https://github.com/outlmd/outl/issues/418)):
//! the sync endpoint honoured `relay_url`, but the CLI's one-shot pairing
//! endpoint was bound with `None`, which resolves to outl's own relay. The
//! ticket carries the relay the host's endpoint registered with, and the joiner
//! stores it in `peers.json` as the way back to the host. So a device set up
//! for a self-hosted relay paired through outl's, and kept outl's as its
//! fallback route. On a network that reaches only the self-hosted relay, the
//! joiner then could not find the host again until `peers.json` was edited by
//! hand.
//!
//! The relay here is spawned in-process over plain HTTP on loopback, so the
//! test proves the configured relay is used without contacting anything on the
//! internet, and fails the same way with or without internet access: the old
//! code put either outl's relay or no relay at all in the ticket.
//!
//! Single test file, single test: it sets `XDG_CONFIG_HOME` so
//! `outl_config::load()` reads a scratch config instead of the developer's, and
//! an env var is process-wide (same reason as `tests/endpoint_lease.rs`).

use std::sync::Arc;

use iroh::RelayUrl;
use iroh_relay::server::{RelayConfig, Server, ServerConfig};
use outl_sync_iroh::{
    decode_ticket, host_pairing, join_pairing, workspace_peers_path, IrohIdentity, PeerEntry,
};

#[tokio::test(flavor = "multi_thread")]
async fn cli_pairing_goes_through_the_configured_relay_on_both_sides() {
    let relay = spawn_loopback_relay().await;
    let relay_addr = relay
        .http_addr()
        .expect("a plain-HTTP relay listens on http");
    let relay_url: RelayUrl = format!("http://{relay_addr}").parse().expect("relay url");

    let home = tempfile::tempdir().expect("tempdir");
    let config_dir = home.path().join("outl");
    std::fs::create_dir_all(&config_dir).expect("config dir");
    std::fs::write(
        config_dir.join("config.toml"),
        format!("[sync]\nrelay_url = \"{relay_url}\"\n"),
    )
    .expect("write scratch config");
    std::env::set_var("XDG_CONFIG_HOME", home.path());

    let host_ws = tempfile::tempdir().expect("tempdir");
    let joiner_ws = tempfile::tempdir().expect("tempdir");
    let host_id = identity(home.path(), "host.key");
    let joiner_id = identity(home.path(), "joiner.key");

    let (ticket_tx, ticket_rx) = tokio::sync::oneshot::channel::<String>();
    let host = {
        let peers_path = workspace_peers_path(host_ws.path());
        let root = host_ws.path().to_path_buf();
        tokio::spawn(async move {
            host_pairing(host_id, &peers_path, &root, Some("host".into()), |t| {
                let _ = ticket_tx.send(t.to_string());
            })
            .await
        })
    };
    let ticket = ticket_rx.await.expect("the host hands out a ticket");

    // What the user copies to the other device: it must point at the
    // configured relay, and at nothing else.
    let (host_addr, _secret) = decode_ticket(&ticket).expect("decode ticket");
    assert_eq!(
        relays(&host_addr),
        vec![relay_url.clone()],
        "the pairing ticket must carry the configured relay, not outl's",
    );

    let (host_as_seen_by_joiner, _adopted) = join_pairing(
        joiner_id,
        &ticket,
        &workspace_peers_path(joiner_ws.path()),
        joiner_ws.path(),
        Some("joiner".into()),
    )
    .await
    .expect("join");
    let joiner_as_seen_by_host = host
        .await
        .expect("host task")
        .expect("host completes the handshake");

    // What each side keeps in `peers.json` as the way back to the other.
    for (side, entry) in [
        ("the joiner's entry for the host", &host_as_seen_by_joiner),
        ("the host's entry for the joiner", &joiner_as_seen_by_host),
    ] {
        assert_eq!(
            stored_relays(entry),
            vec![relay_url.clone()],
            "{side} must name the configured relay",
        );
    }

    relay.shutdown().await.expect("relay shutdown");
}

async fn spawn_loopback_relay() -> Server {
    let mut config: ServerConfig = ServerConfig::default();
    config.relay = Some(RelayConfig::new(([127, 0, 0, 1], 0)));
    Server::spawn(config).await.expect("spawn loopback relay")
}

fn identity(dir: &std::path::Path, name: &str) -> Arc<IrohIdentity> {
    Arc::new(IrohIdentity::load_or_generate(&dir.join(name)).expect("identity"))
}

fn relays(addr: &iroh::EndpointAddr) -> Vec<RelayUrl> {
    addr.relay_urls().cloned().collect()
}

fn stored_relays(entry: &PeerEntry) -> Vec<RelayUrl> {
    relays(&entry.iroh_endpoint_addr().expect("stored addr resolves"))
}

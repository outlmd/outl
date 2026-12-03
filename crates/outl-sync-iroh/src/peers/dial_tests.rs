//! How a stored peer is dialed: which direct addrs survive the reachability
//! filter, and which relays `dial_relays` adds.
//!
//! A sibling of `peers.rs`'s own tests rather than more of them, because that
//! file sits under the size ratchet.

use super::tests::{iface, lan_192_168_7};
use super::PeerEntry;

/// Issue #3 (stale VPN/tunnel IPs in `peers.json`): a peer paired while on a
/// VPN captured its tunnel IPs alongside the real LAN address. On resolution
/// the dial must keep ONLY the same-LAN direct addr (`192.168.1.83`) and the
/// relay, dropping every unreachable tunnel/CGNAT/WAN IPv4 — otherwise iroh's
/// multipath stalls on the dead paths (`MultipathNotNegotiated`).
#[test]
fn iroh_endpoint_addr_drops_stale_vpn_ipv4_keeps_lan() {
    let id = iroh::SecretKey::generate().public();
    let relay: iroh::RelayUrl = "https://use1-1.relay.avelino.outl.iroh.link./"
        .parse()
        .expect("relay url");
    // The exact `endpoint_addr` payload from the issue: one real LAN addr
    // buried among five stale tunnel/CGNAT/WAN addrs.
    let full = iroh::EndpointAddr::new(id)
        .with_relay_url(relay.clone())
        .with_ip_addr("10.71.22.9:62858".parse().unwrap())
        .with_ip_addr("100.78.230.122:62858".parse().unwrap())
        .with_ip_addr("100.85.18.51:62858".parse().unwrap())
        .with_ip_addr("188.37.137.132:62858".parse().unwrap())
        .with_ip_addr("192.0.0.6:62858".parse().unwrap())
        .with_ip_addr("192.168.1.83:62858".parse().unwrap());
    let entry = PeerEntry::from_endpoint_addr(&full, None).expect("build entry");

    // This machine is on the same home WiFi as the peer.
    let ifaces = vec![
        iface("192.168.1.50", "255.255.255.0"),
        iface("127.0.0.1", "255.0.0.0"),
    ];
    let resolved = entry
        .iroh_endpoint_addr_with_ifaces(&ifaces)
        .expect("resolve");

    let ips: Vec<_> = resolved.ip_addrs().copied().collect();
    assert_eq!(
        ips.len(),
        1,
        "only the same-LAN direct addr survives, got {ips:?}"
    );
    assert_eq!(
        ips[0],
        "192.168.1.83:62858".parse().unwrap(),
        "the survivor is the reachable LAN addr"
    );
    // The stored relay is the legacy default, so the current default rides
    // along (see the relay-migration test below); what matters here is that
    // the stored one survives the direct-addr filter.
    assert!(
        resolved.relay_urls().any(|u| *u == relay),
        "the relay stays as the cross-network fallback"
    );
}

/// The relay URLs a resolved addr will dial, as strings, for set comparison.
fn relay_strings(addr: &iroh::EndpointAddr) -> Vec<String> {
    addr.relay_urls().map(ToString::to_string).collect()
}

/// Relay migration: every `peers.json` written before the switch carries the
/// old default relay, and it stays until that peer reports its new home in a
/// sync exchange (`relay_tests.rs`). A peer that upgraded is homed on
/// [`crate::bind::DEFAULT_RELAY_URL`] now, so dialing only the stored relay
/// would miss it. The resolved addr must carry both: the stored one for a
/// peer still on an old build, the current default for one that upgraded.
/// Both the plain and the trailing-dot (FQDN) spellings iroh writes count.
#[test]
fn iroh_endpoint_addr_adds_the_current_default_to_a_peer_stored_on_the_legacy_relay() {
    let current: iroh::RelayUrl = crate::bind::DEFAULT_RELAY_URL.parse().expect("default");
    for legacy in [
        "https://use1-1.relay.avelino.outl.iroh.link/",
        "https://use1-1.relay.avelino.outl.iroh.link./",
    ] {
        let legacy: iroh::RelayUrl = legacy.parse().expect("legacy relay");
        let id = iroh::SecretKey::generate().public();
        let full = iroh::EndpointAddr::new(id)
            .with_relay_url(legacy.clone())
            .with_ip_addr("192.168.7.7:4242".parse().expect("ipv4"));
        let entry = PeerEntry::from_endpoint_addr(&full, None).expect("build entry");

        // Full stored addr branch.
        let resolved = entry
            .iroh_endpoint_addr_with_ifaces(&lan_192_168_7())
            .expect("resolve");
        let relays = relay_strings(&resolved);
        assert_eq!(relays.len(), 2, "stored + current default, got {relays:?}");
        assert!(relays.contains(&legacy.to_string()), "{relays:?}");
        assert!(relays.contains(&current.to_string()), "{relays:?}");
        assert_eq!(resolved.ip_addrs().count(), 1, "direct addr untouched");

        // Legacy entry with only `relay_url` (no full addr) gets it too.
        let relay_only = PeerEntry {
            endpoint_addr: None,
            ..entry
        };
        let resolved = relay_only
            .iroh_endpoint_addr_with_ifaces(&lan_192_168_7())
            .expect("resolve relay-only");
        let relays = relay_strings(&resolved);
        assert_eq!(relays.len(), 2, "stored + current default, got {relays:?}");
        assert!(relays.contains(&current.to_string()), "{relays:?}");
    }
}

/// The hint is a migration for outl's own old default, not a second relay
/// on every dial. A peer stored on a self-hosted relay (or already on the
/// current default) resolves to exactly that relay: adding outl's would
/// route a self-hoster's connection metadata through a relay they opted
/// out of.
#[test]
fn iroh_endpoint_addr_leaves_a_non_legacy_relay_alone() {
    for stored in [
        "https://relay.example/",
        crate::bind::DEFAULT_RELAY_URL,
        "https://relay.outl.app./",
    ] {
        let stored: iroh::RelayUrl = stored.parse().expect("relay");
        let id = iroh::SecretKey::generate().public();
        let full = iroh::EndpointAddr::new(id).with_relay_url(stored.clone());
        let entry = PeerEntry::from_endpoint_addr(&full, None).expect("build entry");
        let resolved = entry
            .iroh_endpoint_addr_with_ifaces(&lan_192_168_7())
            .expect("resolve");
        assert_eq!(relay_strings(&resolved), vec![stored.to_string()]);
    }
}

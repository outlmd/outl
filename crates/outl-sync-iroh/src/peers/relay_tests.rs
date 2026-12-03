//! Which relay a stored peer is reached on, and who may change it.
//!
//! A sibling of `peers.rs`'s own tests, like `dial_tests.rs`, because that file
//! sits under the size ratchet. The end-to-end half (both sides of one real
//! exchange learn each other's relay) is `tests/relay_migration.rs`.

use std::net::SocketAddr;

use super::relay::announced_relay;
use super::tests::{iface, lan_192_168_7};
use super::{
    adopt_announced_relay, decode_endpoint_addr, known_relays,
    refresh_peer_direct_addr_with_ifaces, relay_to_learn, workspace_peers_path, LearnedRelay,
    PeerEntry, PeersStore,
};
use crate::engine_sync::SyncPeer;
use crate::test_support::stored_peer;

const LEGACY: &str = "https://use1-1.relay.avelino.outl.iroh.link./";
const NEW: &str = "https://relay.outl.app/";

fn url(s: &str) -> iroh::RelayUrl {
    s.parse().expect("relay url")
}

/// A claim as an exchange with no stored entry in hand would let through.
fn learned(s: &str) -> LearnedRelay {
    relay_to_learn(&[], Some(s)).expect("a valid claim passes an empty gate")
}

/// Seed `peers_path` with one peer on `relay`, carrying `direct` as its LAN addr.
fn seed(peers_path: &std::path::Path, relay: &str, direct: &str) -> iroh::EndpointId {
    let id = iroh::SecretKey::generate().public();
    let addr = iroh::EndpointAddr::new(id)
        .with_relay_url(url(relay))
        .with_ip_addr(direct.parse().expect("direct addr"));
    let entry = PeerEntry::from_endpoint_addr(&addr, Some("phone".into())).expect("entry");
    PeersStore::load_or_default(peers_path)
        .expect("load")
        .add(entry)
        .expect("seed peer");
    id
}

/// The user-visible half of the migration: once a peer reports its new home,
/// the old relay is gone from the set this device dials it on.
#[test]
fn a_peer_announcing_its_new_home_replaces_the_stored_relay() {
    for (from, to) in [
        (LEGACY, NEW),
        // The policy is general, not a legacy-host special case: a self-hoster
        // who moves relays heals the same way (#418's aftermath included).
        ("https://relay-one.example/", "https://relay-two.example/"),
    ] {
        let tmp = tempfile::tempdir().expect("tempdir");
        let path = tmp.path().join("peers.json");
        let id = seed(&path, from, "192.168.7.7:4242");

        assert!(adopt_announced_relay(&path, id, &learned(to)).expect("adopt"));

        let entry = stored_peer(&path, id);
        assert_eq!(entry.relay_url.as_deref(), Some(to), "what dialing reads");
        let mirror = decode_endpoint_addr(entry.endpoint_addr.as_deref().expect("addr"))
            .expect("decode stored addr");
        assert_eq!(
            mirror.relay_urls().cloned().collect::<Vec<_>>(),
            vec![url(to)]
        );
        assert_eq!(
            mirror.ip_addrs().copied().collect::<Vec<_>>(),
            vec!["192.168.7.7:4242".parse::<SocketAddr>().expect("sock")],
            "the LAN addr survives the rewrite",
        );
        let dialed = entry
            .iroh_endpoint_addr_with_ifaces(&lan_192_168_7())
            .expect("resolve");
        assert_eq!(
            dialed.relay_urls().cloned().collect::<Vec<_>>(),
            vec![url(to)],
            "{from} must drop out of the dial set",
        );
    }
}

/// Steady state costs no write, whichever spelling the stored URL has.
#[test]
fn adopting_the_stored_relay_writes_nothing() {
    for spelling in [
        "https://relay.outl.app",
        "https://relay.outl.app/",
        "https://relay.outl.app./",
    ] {
        let tmp = tempfile::tempdir().expect("tempdir");
        let path = tmp.path().join("peers.json");
        let id = seed(&path, NEW, "192.168.7.7:4242");
        let mut store = PeersStore::load_or_default(&path).expect("load");
        let mut entry = stored_peer(&path, id);
        entry.relay_url = Some(spelling.to_string());
        store.update_existing(entry).expect("respell");
        let before = std::fs::read(&path).expect("read");

        assert!(
            !adopt_announced_relay(&path, id, &learned(NEW)).expect("adopt"),
            "{spelling} already names the announced relay",
        );
        assert_eq!(std::fs::read(&path).expect("reread"), before, "{spelling}");
    }
}

#[test]
fn an_unknown_peer_is_never_added_by_its_announcement() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let path = tmp.path().join("peers.json");
    let stranger = iroh::SecretKey::generate().public();

    assert!(!adopt_announced_relay(&path, stranger, &learned(NEW)).expect("adopt"));
    assert!(!path.exists(), "nothing may be written for a stranger");

    seed(&path, LEGACY, "192.168.7.7:4242");
    let before = std::fs::read(&path).expect("read");
    assert!(!adopt_announced_relay(&path, stranger, &learned(NEW)).expect("adopt"));
    assert_eq!(std::fs::read(&path).expect("reread"), before);
}

/// Same reasoning as `update_existing`: a background refresh never undoes a
/// `peer remove`.
#[test]
fn a_revoked_peer_is_not_resurrected_by_its_announcement() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let path = tmp.path().join("peers.json");
    let id = seed(&path, LEGACY, "192.168.7.7:4242");
    let mut store = PeersStore::load_or_default(&path).expect("load");
    assert!(store.remove(&id.to_string()).expect("remove"));

    assert!(!adopt_announced_relay(&path, id, &learned(NEW)).expect("adopt"));

    let store = PeersStore::load_or_default(&path).expect("reload");
    assert!(store.list().is_empty(), "the removed device stayed removed");
    assert!(store.is_revoked(&id.to_string()), "the tombstone survived");
}

/// A missing or broken claim means "keep what is stored", never "clear it".
#[test]
fn an_absent_empty_or_unparseable_announcement_is_ignored() {
    for raw in [
        None,
        Some(""),
        Some("   "),
        Some("not a url"),
        Some("relay.outl.app"),
        Some("ftp://relay.outl.app/"),
        Some("file:///etc/passwd"),
        Some("http://"),
        Some("https://"),
        Some("http://:80/"),
        Some("https://?a"),
        Some("http://@/"),
    ] {
        assert_eq!(announced_relay(raw), None, "{raw:?}");
    }
    assert_eq!(
        announced_relay(Some(" https://relay.outl.app ")),
        Some(url(NEW))
    );
    assert_eq!(
        announced_relay(Some("http://127.0.0.1:3340")),
        Some(url("http://127.0.0.1:3340/")),
    );
}

/// `relay_url` is the owner and `endpoint_addr`'s relay its mirror, so a LAN
/// refresh after a rewrite must not copy the old relay back.
#[test]
fn the_direct_addr_refresh_keeps_the_learned_relay() {
    let ifaces = vec![iface("192.168.18.50", "255.255.255.0")];
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path();
    let path = workspace_peers_path(root);
    let id = seed(&path, LEGACY, "192.168.18.72:50009");
    let mut entry = stored_peer(&path, id);
    entry.relay_url = Some(NEW.to_string());
    PeersStore::load_or_default(&path)
        .expect("load")
        .update_existing(entry)
        .expect("relay learned, mirror still legacy");

    let fresh: SocketAddr = "192.168.18.99:50009".parse().expect("sock");
    assert!(refresh_peer_direct_addr_with_ifaces(root, id, fresh, &ifaces).expect("refresh"));

    let entry = stored_peer(&path, id);
    assert_eq!(entry.relay_url.as_deref(), Some(NEW));
    let mirror =
        decode_endpoint_addr(entry.endpoint_addr.as_deref().expect("addr")).expect("decode");
    assert_eq!(
        mirror.relay_urls().cloned().collect::<Vec<_>>(),
        vec![url(NEW)]
    );
    assert_eq!(mirror.ip_addrs().copied().collect::<Vec<_>>(), vec![fresh]);
}

/// The serve side skips the LAN refresh in memory when the entry `authz`
/// handed over already holds exactly the inbound socket, so the steady state on
/// a LAN spawns nothing. That is only sound if it agrees with the refresh's own
/// "nothing to write" verdict, both ways.
#[test]
fn direct_addr_is_agrees_with_what_the_refresh_skips() {
    let ifaces = vec![iface("192.168.18.50", "255.255.255.0")];
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path();
    let path = workspace_peers_path(root);
    let id = seed(&path, NEW, "192.168.18.72:50009");
    let current: SocketAddr = "192.168.18.72:50009".parse().expect("sock");
    let moved: SocketAddr = "192.168.18.99:50009".parse().expect("sock");

    let entry = stored_peer(&path, id);
    assert!(entry.direct_addr_is(current));
    let before = std::fs::read(&path).expect("read");
    assert!(!refresh_peer_direct_addr_with_ifaces(root, id, current, &ifaces).expect("refresh"));
    assert_eq!(std::fs::read(&path).expect("reread"), before);

    assert!(!entry.direct_addr_is(moved));
    assert!(refresh_peer_direct_addr_with_ifaces(root, id, moved, &ifaces).expect("refresh"));
    assert!(stored_peer(&path, id).direct_addr_is(moved));

    // A second stored addr, or none at all, is work for the refresh too.
    let two = iroh::EndpointAddr::new(id)
        .with_ip_addr(current)
        .with_ip_addr(moved);
    let two = PeerEntry::from_endpoint_addr(&two, None).expect("entry");
    assert!(!two.direct_addr_is(current));
    let none = PeerEntry {
        endpoint_addr: None,
        ..two
    };
    assert!(!none.direct_addr_is(current));
}

/// What each shape of the gate answers for a peer stored on `stored_on` that
/// claims `claim`, each built exactly as its call site builds it.
fn gates(stored_on: &str, claim: &str) -> [(&'static str, Option<LearnedRelay>); 3] {
    let id = iroh::SecretKey::generate().public();
    let addr = iroh::EndpointAddr::new(id)
        .with_relay_url(url(stored_on))
        .with_ip_addr("192.168.7.7:4242".parse().expect("sock"));
    let entry = PeerEntry::from_endpoint_addr(&addr, None).expect("entry");
    let dialed = entry
        .iroh_endpoint_addr_with_ifaces(&lan_192_168_7())
        .expect("resolve");
    [
        (
            "catch-up dial",
            SyncPeer::from(dialed).relay_to_learn(Some(claim)),
        ),
        (
            "gossip bare id",
            SyncPeer::bare(&entry, id).relay_to_learn(Some(claim)),
        ),
        (
            "serve entry",
            relay_to_learn(&known_relays(&entry), Some(claim)),
        ),
    ]
}

/// The gate every exchange runs in memory, for each shape a caller builds it
/// in: the dial from the stored entry (catch-up, force-sync, boot, post-pair),
/// the bare-id dial with the `authz` entry (gossip), and the `authz` entry on
/// the serve side. A claim that is already stored never gets past it, so the
/// steady state never reaches `adopt_announced_relay`'s `peers.json` read: the
/// read takes a `LearnedRelay`, and this gate is its only constructor.
#[test]
fn a_claim_already_stored_never_reaches_peers_json() {
    let cases: [(&str, &str, bool, &str); 8] = [
        (
            LEGACY,
            LEGACY,
            false,
            "an old build reports the legacy relay",
        ),
        (
            LEGACY,
            "https://use1-1.relay.avelino.outl.iroh.link/",
            false,
            "the FQDN spelling is the same relay",
        ),
        (LEGACY, NEW, true, "an upgraded peer is learned"),
        (
            LEGACY,
            "not a url",
            false,
            "a broken claim keeps what is stored",
        ),
        (
            "https://relay.example/",
            "https://relay.example",
            false,
            "a self-hosted relay, respelled",
        ),
        (
            "https://relay.example/",
            NEW,
            true,
            "a self-hoster who moved",
        ),
        (NEW, NEW, false, "the steady state after learning"),
        (
            NEW,
            "https://relay.outl.app./",
            false,
            "the FQDN spelling of it",
        ),
    ];
    for (stored_on, claim, learns, why) in cases {
        for (shape, answer) in gates(stored_on, claim) {
            let expected = learns.then(|| learned(claim));
            assert_eq!(answer, expected, "{shape}, stored on {stored_on}: {why}");
        }
    }

    // Without a stored entry in hand there is nothing to compare against, and
    // only then may a valid claim go to disk.
    let stranger = iroh::SecretKey::generate().public();
    let bare_unknown = SyncPeer::from(iroh::EndpointAddr::new(stranger));
    assert_eq!(bare_unknown.relay_to_learn(Some(NEW)), Some(learned(NEW)));
}

/// Only the peer itself, over its own authenticated exchange, may move its
/// relay. Gossip about a third party never does (see `tests/membership_trust.rs`
/// for the behaviour), so the call sites are pinned by reading them.
///
/// The wrappers are pinned too, and by name rather than by call: a second
/// caller of `learn_peer_relay` or `self_heal`, or a call through an alias or
/// a function pointer, would otherwise slip past a scan for one literal call.
#[test]
fn only_authenticated_exchanges_adopt_a_peer_relay() {
    let both = vec!["engine_serve.rs".to_string(), "engine_sync.rs".to_string()];
    let why = "a peer's relay may be rewritten only from that peer's own SYNC_ALPN \
               exchange, after authz; never from gossip, membership or pairing";
    assert_eq!(files_naming("adopt_announced_relay"), both, "{why}");
    assert_eq!(files_naming("LearnedRelay"), both, "{why}");
    assert_eq!(
        files_naming("learn_peer_relay"),
        vec!["engine_sync.rs".to_string()],
        "{why}"
    );
    assert_eq!(
        files_naming("self_heal"),
        vec!["engine_serve.rs".to_string()],
        "{why}"
    );
}

/// The source files, outside `peers::relay` itself, whose code names `name`.
fn files_naming(name: &str) -> Vec<String> {
    let mut sites: Vec<String> = crate::bind::tests::rust_sources()
        .into_iter()
        .filter(|(rel, _)| rel != "peers/relay.rs" && rel != "peers/relay_tests.rs")
        .filter(|(_, text)| names_ident(&code_only(text), name))
        .map(|(rel, _)| rel)
        .collect();
    sites.sort();
    sites
}

/// `text` without comments (a doc comment naming the function is not a call)
/// and without `peers.rs`'s re-export of the read and its key for the two
/// callers (not a call site; anything else in that file would be).
fn code_only(text: &str) -> String {
    let mut code: String = text
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    if let Some(start) = code.find("pub(crate) use relay::{") {
        let end = start + code[start..].find("};").expect("re-export closes");
        code.replace_range(start..end, "");
    }
    code
}

/// Whether `text` holds `name` as a whole identifier, not inside a longer one.
fn names_ident(text: &str, name: &str) -> bool {
    let ident = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    text.match_indices(name).any(|(at, _)| {
        !ident(text[..at].chars().next_back()) && !ident(text[at + name.len()..].chars().next())
    })
}

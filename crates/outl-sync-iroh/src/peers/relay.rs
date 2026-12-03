//! The single owner of "which relay is a peer reached on".
//!
//! A peer's relay is set at pairing, and used to be set *only* there. Every
//! `peers.json` written before `relay.outl.app` therefore stored n0's old relay
//! forever, and dialing had to carry a hint for it ([`dial_relays`]).
//!
//! Now each side of a `SYNC_ALPN` exchange states the relay it is connected to
//! (`home_relay` on `SyncRequest` / `SyncResponse`), and the other side stores
//! it ([`adopt_announced_relay`]). Two rules make that safe:
//!
//! - **Only the peer's own claim, over its own authenticated exchange.** TLS
//!   pins the connection to the peer's node id, and the serve side acts on the
//!   claim only after `authz` (the request, claim included, is decoded before
//!   it; nothing reads the field until `authz` approved the dialer). Membership
//!   gossip never moves a relay: it is unauthenticated per entry, so it would
//!   let any member steer how every other member is dialed. A peer steering
//!   how *it* is dialed is the power pairing already gave it.
//! - **A missing claim keeps what is stored.** An old build, or an endpoint
//!   not registered with a relay yet, sends nothing, and nothing is cleared.
//!
//! This is per-device reachability, not state that converges between devices,
//! so it stays in `peers.json` and out of the op log: every device learns it
//! independently, from the peer itself.
//!
//! Every exchange carries a claim, and nearly every claim is what is already
//! stored, so the decision is made in memory first ([`relay_to_learn`]), and
//! only the [`LearnedRelay`] it hands out may spend a `peers.json` read.

use std::fmt;
use std::path::Path;

use anyhow::Result;

use super::{decode_endpoint_addr, encode_endpoint_addr, PeerEntry, PeersStore};

/// The relays to dial a peer through: the one it stored, plus outl's current
/// default when the stored one is the default an older build shipped.
///
/// Until the peer reports its home ([`adopt_announced_relay`]), a legacy
/// entry gets the hint: a peer that upgraded is homed on the new relay, so the
/// stored one alone would miss it, while a peer still on an old build is only
/// on the old one. Dialing both reaches either; iroh treats each relay as one
/// more path. Once the peer reports, its entry is no longer legacy and the
/// hint stops applying.
///
/// Only the legacy default gets the hint. A self-hosted relay stays the only
/// one, or a self-hoster's connections would touch outl's relay anyway.
///
/// The hint stays while n0's relay is up: an entry never rewritten, with no
/// direct address and stored on a dead relay, fails outright. Once n0's relay
/// is off, the end state is a load-time rewrite of the legacy host to
/// `DEFAULT_RELAY_URL` and the hint goes.
pub(crate) fn dial_relays(stored: Option<iroh::RelayUrl>) -> Vec<iroh::RelayUrl> {
    let Some(stored) = stored else {
        return Vec::new();
    };
    let is_legacy = stored
        .host_str()
        .is_some_and(|h| h.trim_end_matches('.') == crate::bind::LEGACY_DEFAULT_RELAY_HOST);
    let hint = is_legacy
        .then(|| crate::bind::DEFAULT_RELAY_URL.parse().ok())
        .flatten();
    std::iter::once(stored).chain(hint).collect()
}

/// What this device reports as its home relay: one it is actually connected
/// to, never one still connecting (right after bind, or mid home-switch).
pub(crate) fn own_home_relay(endpoint: &iroh::Endpoint) -> Option<String> {
    use iroh::Watcher as _;
    endpoint
        .home_relay_status()
        .get()
        .into_iter()
        .find(|s| s.is_connected())
        .map(|s| s.url().to_string())
}

/// A peer's claim worth storing. Absent, blank, unparseable or not an
/// `http(s)` URL is `None`, which means "keep what is stored". The URL parser
/// already refuses an `http(s)` URL with an empty host.
pub(crate) fn announced_relay(raw: Option<&str>) -> Option<iroh::RelayUrl> {
    let raw = raw.map(str::trim).filter(|s| !s.is_empty())?;
    let url: iroh::RelayUrl = raw.parse().ok()?;
    matches!(url.scheme(), "http" | "https").then_some(url)
}

/// Whether two relay URLs name the same relay. `RelayUrl` already normalises
/// the trailing slash; this also treats the FQDN spelling (`host.`) as the
/// host, which is how iroh writes some of them.
fn same_relay(a: &iroh::RelayUrl, b: &iroh::RelayUrl) -> bool {
    let key = |u: &iroh::RelayUrl| {
        (
            u.scheme().to_string(),
            u.host_str().map(|h| h.trim_end_matches('.').to_string()),
            u.port_or_known_default(),
            u.path().to_string(),
        )
    };
    key(a) == key(b)
}

/// The relays a dial built from `entry` carries: [`dial_relays`] of its stored
/// relay. The one answer both the dial ([`PeerEntry::iroh_endpoint_addr`]) and
/// the gate ([`relay_to_learn`]) read, so the two cannot disagree about what
/// "already stored" means.
pub(crate) fn known_relays(entry: &PeerEntry) -> Vec<iroh::RelayUrl> {
    dial_relays(entry.relay_url.as_deref().and_then(|s| s.parse().ok()))
}

/// Do the relays `known` for a peer already say what the peer announced?
///
/// [`dial_relays`] is one-to-one, so this holds exactly when the stored relay
/// is the announced one. An empty `known` (no stored entry in hand) never
/// matches.
fn dials_as(known: &[iroh::RelayUrl], announced: &iroh::RelayUrl) -> bool {
    let expected = dial_relays(Some(announced.clone()));
    expected.len() == known.len()
        && expected
            .iter()
            .all(|e| known.iter().any(|d| same_relay(d, e)))
}

/// A peer's relay claim that passed [`relay_to_learn`], its only constructor,
/// so [`adopt_announced_relay`]'s read sits behind the in-memory gate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LearnedRelay(iroh::RelayUrl);

impl fmt::Display for LearnedRelay {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// The gate every exchange runs, in memory, before a claim may cost a read.
///
/// `known` is what the stored entry dials the peer on ([`known_relays`]): the
/// relays of a dial built from the entry, or the entry `authz` handed over.
/// `None` when the claim is absent or broken ([`announced_relay`]), or when
/// `known` already says it, which is the steady state of every exchange.
pub(crate) fn relay_to_learn(
    known: &[iroh::RelayUrl],
    claim: Option<&str>,
) -> Option<LearnedRelay> {
    announced_relay(claim)
        .filter(|announced| !dials_as(known, announced))
        .map(LearnedRelay)
}

/// Store `announced` as the relay of `node_id`. Returns whether it wrote.
///
/// Only an existing entry: it never adds a peer and never touches `revoked`
/// (same reasoning as `PeersStore::update_existing`, so a claim arriving just
/// after `peer remove` cannot undo it). Rewrites `relay_url`, which dialing
/// reads, and the relay inside `endpoint_addr`, which mirrors it, keeping the
/// direct addresses. No write when the stored relay already matches.
///
/// The cheap check runs lock-free first, like `refresh_peer_direct_addr`, and
/// is repeated under the flock against the freshly read file.
pub(crate) fn adopt_announced_relay(
    peers_path: &Path,
    node_id: iroh::EndpointId,
    learned: &LearnedRelay,
) -> Result<bool> {
    let announced = &learned.0;
    let nid = node_id.to_string();
    let mut store = PeersStore::load_or_default(peers_path)?;
    match store.list().iter().find(|p| p.node_id == nid) {
        Some(entry) if !dials_as(&known_relays(entry), announced) => {}
        _ => return Ok(false),
    }
    let mut changed = false;
    store.mutate_full(|file| {
        let Some(slot) = file.peers.iter_mut().find(|p| p.node_id == nid) else {
            return false;
        };
        if dials_as(&known_relays(slot), announced) {
            return false;
        }
        slot.relay_url = Some(announced.to_string());
        slot.endpoint_addr = slot
            .endpoint_addr
            .take()
            .map(|encoded| mirror_relay(encoded, announced));
        changed = true;
        true
    })?;
    Ok(changed)
}

/// `encoded` with its relay replaced by `relay`, direct addresses kept. An
/// address that will not decode or re-encode is left as it was: dialing reads
/// `relay_url`, so a stale mirror costs nothing but consistency.
fn mirror_relay(encoded: String, relay: &iroh::RelayUrl) -> String {
    let Ok(addr) = decode_endpoint_addr(&encoded) else {
        return encoded;
    };
    let fresh = addr.ip_addrs().fold(
        iroh::EndpointAddr::new(addr.id).with_relay_url(relay.clone()),
        |a, sock| a.with_ip_addr(*sock),
    );
    encode_endpoint_addr(&fresh).unwrap_or(encoded)
}

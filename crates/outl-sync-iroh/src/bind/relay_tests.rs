//! Which relay an endpoint registers with ([issue #418](https://github.com/outlmd/outl/issues/418)).
//!
//! A sibling of `bind.rs`'s own tests rather than more of them, because that
//! file sits under the size ratchet. The behaviour itself, a pairing ticket and
//! both `peers.json` entries naming the configured relay, is pinned end to end
//! by `tests/pairing_relay.rs`; this guard covers the endpoints that test does
//! not reach (the `outl peer status` probe, and any endpoint added later).

use super::tests::rust_sources;

/// No production endpoint passes `None` for the relay (issue #418).
///
/// `None` means "outl's relay", whatever `[sync] relay_url` says. The CLI's
/// pairing and status endpoints passed it, on the reasoning that only the
/// long-lived sync endpoint matters, and a device configured for its own
/// relay paired through outl's and stored outl's as the way back to its
/// peer. A new endpoint written the same way would compile and work on
/// every default install, which is every install a test runs on, so this
/// reads the call sites instead. Only `test_support/` (loopback, no config)
/// and the tests next to `bind.rs` may pass `None`.
#[test]
fn production_endpoints_use_the_configured_relay() {
    const CALL: &str = "bind_ipv4_only(";
    let mut calls = 0usize;
    let mut offenders = Vec::new();
    for (rel, text) in rust_sources() {
        if rel == "bind.rs" || rel.starts_with("bind/") || rel.starts_with("test_support/") {
            continue;
        }
        for (at, _) in text.match_indices(CALL) {
            calls += 1;
            if text[at + CALL.len()..].trim_start().starts_with("None") {
                offenders.push(rel.clone());
            }
        }
    }
    assert!(
        calls >= 3,
        "expected the sync, pairing and status endpoints, found {calls} call(s); \
         the scan would pass vacuously",
    );
    assert!(
        offenders.is_empty(),
        "these files bind an endpoint on outl's relay whatever `[sync] relay_url` says; \
         pass `crate::device::configured_relay_url()`: {offenders:?}",
    );
}

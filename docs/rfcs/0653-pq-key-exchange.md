# RFC 0653: Peer sync requires a post-quantum key exchange, enforced by a hook

| | |
|---|---|
| **Status** | Accepted |
| **Issue** | [#653](https://github.com/outlmd/outl/issues/653) |
| **PR** | none yet |
| **Date** | 2026-12-05 |
| **Reference doc** | [`sync.md`](../sync.md), `crates/outl-sync-iroh/CLAUDE.md` → `pq`, [RFC 0038](0038-sync-transport-and-workspace-identity.md), [RFC 0155](0155-peer-trust.md) |
| **Invariant** | root `CLAUDE.md` invariant 10 (who was standing on the old decision), invariant 11 (attribute the cost) |
| **Guarded by** | `pq.rs` tests: `the_provider_offers_the_hybrid_group_first_and_keeps_x25519`, `only_the_hybrid_group_is_post_quantum`, `two_endpoints_negotiate_the_hybrid_group`, `a_legacy_dialer_is_closed_with_the_pq_code_and_never_served`, `dialing_a_legacy_peer_is_a_pq_refusal`, `a_sync_against_a_legacy_peer_tells_the_user_to_update` (`PEER_NEEDS_UPDATE` reaches `SyncProgress::Failed` and the returned error), `no_endpoint_uses_zero_rtt`; `every_endpoint_in_this_crate_binds_through_the_one_owner` in `bind.rs`; `close_classification_covers_every_variant` and `every_refusal_code_has_a_user_sentence` in `protocol/close.rs` |

## Why

A recording of today's sync traffic can be decrypted once someone has a quantum computer.
The X25519 key exchange iroh used protects the session key against attackers of today, not that one.
Notes are the kind of content that stays sensitive for years.

## What we chose

Every peer connection (sync, pairing, snapshot, asset, gossip) has to negotiate the hybrid group X25519MLKEM768, and anything else is refused.
`crates/outl-sync-iroh/src/pq.rs` owns it: `provider()` is aws-lc-rs with the hybrid group first, and `RequirePostQuantum` is an `after_handshake` hook that closes the connection with `CLOSE_PQ_REQUIRED` unless that group was negotiated.
It is installed in `n0_builder_ipv4_only`, so every endpoint gets it.
It fails closed: a connection whose group cannot be read is refused.

There is no ALPN bump.
A group mismatch fails at connect time, before any outl byte, on every ALPN at once, which is what the v3 bump was for.

## Why a hook and not a post-quantum-only provider

iroh gives one `CryptoProvider` to peer TLS, relay HTTPS, relay address discovery, pkarr and DoH, and has no knob to split them.
`relay.outl.app` runs the stock `iroh-relay` image, which is ring and has no ML-KEM, so a provider that offers only the hybrid group would cut every user off from the relay, hole punching and pkarr.
The hook runs for peer connections only, so the provider stays on a normal group list (hybrid first, classical after) and the hook holds peers to the hybrid group.
The cost is that a classical peer completes a TLS handshake before it is refused, and never gets a `Connection`.

A hand-written RustCrypto key-exchange group would drop aws-lc, and is about 375 lines of crypto we would own.
Rejected for now.

## The opposite direction

Who was standing on "any peer that speaks the ALPN connects":

- **A device on an older build.**
  Old dials new: the hook closes with code 5 and a readable reason, and the old build shows its generic "read sync response" error.
  New dials old: the dial fails with `LocallyRejected`, and `delta_sync` reports `PEER_NEEDS_UPDATE`.
  The updated device is the one that names the old peer: the GUI shows "Sync failed" with the detail "peer runs an outl build without post-quantum sync; update outl on that device".
  The CLI, the TUI and `outl serve` print the same sentence, because `delta_sync` returns it as the error context.
  Either way every device has to be updated together, like the v3 ALPN bump.
- **Pairing.**
  Same split.
  `connect_to_host` stops retrying and says `PEER_NEEDS_UPDATE` instead of "the other device did not answer".
- **The sync dot.**
  A refused dial still completed a handshake, so it records the peer as reached, not offline.
  Recording a failure would tell the user to open outl on a device that is already open.
- **Invariant 12.**
  This is not an `Action` or a capability, so there is no per-client verdict to record: every client binds through `bind.rs`, and the sentence comes from one Rust constant.
- **Relay, address discovery, pkarr, DoH.**
  Exempt on purpose.
  They negotiate the hybrid group when the server offers it and a classical one otherwise.
  What crosses them is metadata (endpoint ids, who talks to whom), because relayed peer traffic is opaque QUIC protected by the peer-to-peer keys.
- **`outl peer status`.**
  Still shows an old peer as offline, with the reason only at debug level.
  Accepted.

## Cost

aws-lc-rs is already compiled into every shipped binary, through reqwest in `outl-import` and `outl-plugins` and through rustls' default features in desktop and mobile.
This RFC adds a dependency edge, not a new native build, on iOS, Android, macOS, Linux and Windows alike (invariant 11).
The handshake grows by about 1.2 KB each way, and the check is one downcast per pooled connection.

## Scope

Not covered here, and no config knob to turn any of it off:

- Post-quantum device identities (ed25519 to ML-DSA) and op signing.
  The identity stays classical, so this protects confidentiality against recording, not authentication.
- A separate encryption layer above TLS.
- Post-quantum for the device-to-relay link, which needs a relay built with aws-lc.
- Compatibility shims for old builds.

Related: [RFC 0038](0038-sync-transport-and-workspace-identity.md) (the transport) and [RFC 0155](0155-peer-trust.md) (who a peer is allowed to be).

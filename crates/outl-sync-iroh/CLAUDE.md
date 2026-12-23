# CLAUDE.md — outl-sync-iroh

iroh-based P2P transport for outl.
Implements `outl_actions::SyncTransport` using iroh QUIC + iroh-gossip.

## What this crate owns

- `IrohIdentity` — ed25519 keypair, stored at `~/.outl/identity.key` (per **device**, one node id per machine)
- `PeersStore` — known paired peers, stored at `<workspace>/.outl/peers.json` (per **graph**, the pair belongs to the workspace, not the OS).
  `workspace_peers_path(root)` builds the path; `migrate_global_peers_if_absent(root)` does a one-time best-effort copy of any legacy global `~/.outl/peers.json` into the workspace on first open (never deletes the global).
  Every client calls `migrate_*` then `PeersStore::load_or_default(workspace_peers_path(root))`.
- `build_transport(identity_path, workspace_root) -> TransportOutcome` (`device.rs`) — the **single owner** of "may this process bind an endpoint, and with what".
  It reads `[sync] transport` + `[sync] relay_url`, takes the endpoint lease, loads the identity + peer store, and returns `Ready` / `EndpointBusy` / `Disabled`.
  The relay half is `configured_relay_url`, which the CLI's one-shot endpoints (`host_pairing` / `join_pairing`, `probe_peers`) read too: they bound on outl's relay whatever the config said, and the pairing ticket carried that relay into the joiner's `peers.json` (issue #418).
  No production `bind_ipv4_only` call passes `None`; `production_endpoints_use_the_configured_relay` fails if one does.
  Every client calls it; the identity + peers + relay recipe used to be written out in the TUI, the shared Tauri backend and `outl sync` separately, and the MCP server skipped it entirely (issue #220).
  `build_default_transport(workspace_root)` is the form every client but mobile calls — it fills in `~/.outl/identity.key`; mobile passes its sandbox path to `build_transport` instead.
  `default_device_dir()` resolves that path and **logs one `WARN` per process when `$OUTL_DEVICE_DIR` redirects it** — a `cargo run` build is a *separate device*, and deleting its store voids every pairing.
  See [`docs/development.md` → Testing P2P sync from a source build](../../docs/development.md#testing-p2p-sync-from-a-source-build).
- `EndpointLease` (`lease.rs`) — the device-wide election backing it (see "One endpoint per identity, elected not assigned")
- `bind::bind_ipv4_only(relay_url, secret_key, alpns, advertise)` — the **single owner** of *how* an endpoint reaches the network, once `build_transport` has decided it may.
  Three things must hold for every endpoint and neither is optional per call site: the IPv4-only STOPGAP (dial and accept must agree or the iroh 1.0.0 multipath stall returns), mDNS LAN discovery (issue #149) and the post-quantum key exchange.
  The third is `pq::provider()` (X25519MLKEM768 first, aws-lc-rs) plus the `RequirePostQuantum` hook, set on the same shared builder, and it has no per-call-site opt-out and no config knob.
  The STOPGAP is expressible on a shared builder; the mDNS attach is **not**, because iroh runs a registered `AddressLookupBuilder` inside `bind()` and a service that cannot start fails the whole bind — so it is attached *after* the bind and swallows its own error.
  A new endpoint calling `n0_builder_ipv4_only` + `.bind()` directly would compile and silently have no LAN discovery, which nothing would surface (sync still works over the relay).
  `every_endpoint_in_this_crate_binds_through_the_one_owner` (`bind.rs`) fails instead — **do not relax it**.
  On iOS `attach_mdns` routes to `lan::PlatformAddressLookup` instead: a socket-level multicast join needs an Apple entitlement, so discovery is driven by the platform's own mDNS daemon through a bridge in `outl-mobile` (`ios_bonjour.rs`). This crate is `#![forbid(unsafe_code)]` and stays that way — `lan` is a plain-Rust seam (`register_advertiser` out, `peer_discovered` in), and the FFI lives in the client.
  `lan::SERVICE_TYPE`, `lan::RELAY_TXT_KEY` and `lan::instance_label` are the **entire** agreement with the other clients, since `swarm-discovery` publishes plain DNS-SD. Drift there breaks discovery with no error on either side, so `the_lan_wire_constants_match_the_platform_bridge` reads the Swift and the `Info.plist` off disk, and two label tests pin the encoding.
  The label is **not** `EndpointId`'s `Display`: that is 64 hex chars, one over RFC 6763's 63-byte cap on a DNS label, so publishing it fails outright — and `from_str` accepts both encodings, so the breakage is one-directional and silent.
  `Advertise::No` is for a **transient** endpoint (the `outl peer status` probe): all endpoints share the device node id, so a short-lived one that publishes leaves a dead address for this device on every LAN peer, and multipath stalls on it — a diagnostic that degrades everyone's next dial.
  iOS never needs `com.apple.developer.networking.multicast` and **must not declare it** (a profile without it fails code signing); a fixed, declared Bonjour service type is exempt. What a user can hit there is declining the local-network prompt, which iOS reports to nobody; [`docs/sync.md`](../../docs/sync.md) says where to look.
- `pq`, the **single owner** of "did this peer connection negotiate X25519MLKEM768" (issue #653, [RFC 0653](../../docs/rfcs/0653-pq-key-exchange.md)).
  The provider cannot be post-quantum-only, because iroh shares it with relay HTTPS, address discovery, pkarr and DoH, and the stock relay speaks ring.
  So the rule is a hook: `RequirePostQuantum` (`after_handshake`) closes any peer connection that negotiated another group with `CLOSE_PQ_REQUIRED` (5), and fails closed when the group cannot be read.
  A dialer that was refused reaches `pq::is_refusal`, which turns the failure into `PEER_NEEDS_UPDATE` (returned as the error context, so the CLI and `outl serve` print it too) and records the peer as reached, not offline: the handshake completed, so "open outl on the other device" would send the user the wrong way.
  **Never call `into_0rtt`** (a 0-RTT connection is handed out before the hook runs), and never add a classical fallback or a knob to turn this off.
- `peer_label` — the **single owner** of *how a log line names a peer*.
  `log_label(&PeerEntry)` where the entry is in hand, `peer_log_label(path, id)` where only a path is — both render `macbook-pro (b75b908373)`: the alias pairing stored, plus the same `fmt_short()` hex the line carried before, so an old grep still matches.
  The log-line forms are crate-internal; the public surface is `sanitize_alias` (also applied where an alias enters `peers.json`: pairing and the membership merge) and the `display_label*` family, which `outl sync`'s summary uses.
  Three groups of sites keep printing bare hex and the module header records which and why (issue #337): this device's own id, a dialer `authz` just refused, and `SyncProgress.peer`.
  Those are verdicts, not omissions — a new log line that names a peer resolves it through this module, and a new one that deliberately does not gets a row in that list.
  That rule is **structural**, like `bind.rs`'s: `every_fmt_short_in_this_crate_is_an_accounted_for_exemption` counts `fmt_short` per file against a table of reasons, so a new hex-named peer fails the build instead of quietly undoing issue #337.
  It counts rather than just listing file names because every remaining file is already on the list for a reason that covers only the sites it has today — `engine_assets.rs` reused its wire-field `peer_short` in three log lines and nothing failed.
- `authz` — the **single owner** of "is this dialer an approved device for this workspace?".
  One fail-closed `peers.json` read, called by every protocol that touches workspace content: `SYNC_ALPN`, `SNAPSHOT_ALPN`, `ASSET_ALPN`, and the gossip supervisor before it *dials* an announcer.
  It used to be inline in `SYNC_ALPN`'s handler.
  That is precisely why the other two shipped the whole materialized graph and every uploaded file to anyone who spoke the ALPN.
  It is also why an announce from a revoked device still got ops *in*: the authorization existed, and two of three protocols plus the outbound direction never called it.
  **Never write a second one.**
  A new protocol on this endpoint calls `authorize_or_close` before its first disk read; the module header says why, and `tests/revocation.rs` fails if one stops.
  An approval hands back the dialer's `PeerEntry`, so a caller that needs the entry (the sync responder's self-heal checks, the gossip trigger's relay gate) does not read `peers.json` again.
- `peers::relay` — the **single owner** of *which relay a peer is reached on*.
  `dial_relays` (the legacy-host hint), `known_relays` (the relays a dial from a stored entry carries), `own_home_relay` (what this device announces: a relay it is connected to, never one still connecting), `announced_relay` (a claim worth storing; absent, blank, unparseable or non-`http(s)` keeps the stored value), `relay_to_learn` (the in-memory gate) and `adopt_announced_relay` (the only writer of a peer's relay after pairing).
  `adopt_announced_relay` takes a `LearnedRelay`, and `relay_to_learn` is its only constructor, so the `peers.json` read cannot be reached without the gate in front of it.
  The claim travels as `home_relay` in the peer's own `SYNC_ALPN` exchange, and only there: TLS pins the node id, and the responder decodes the request before `authz` but acts on the claim only after it.
  **Never feed it from gossip, membership or pairing** — `only_authenticated_exchanges_adopt_a_peer_relay` reads the code and allows `adopt_announced_relay` and `LearnedRelay` exactly in `engine_serve.rs` and `engine_sync.rs`, and their wrappers (`self_heal`, `learn_peer_relay`) each in its own file.
  It is per-device reachability, not converging state, so it lives in `peers.json` and not in the op log (root `CLAUDE.md` invariant 7 does not apply: every device learns it from the peer itself).
- `IrohSyncTransport` — implements `SyncTransport` trait, including the
  gossip-backed `announce_local_ops` hook (sync side → tokio task via an
  `mpsc` channel set up in `start()`) and the `peer_health()` reachability
  snapshot (see "One endpoint per identity, elected not assigned" below)
- Wire protocol — ALPN `b"outl-sync/3"`, then the TLS key-exchange group as the second connect-time gate (see `pq`), vector-clock delta sync with per-actor `ActorClock { max, count }` gap detection (see "Sync invariants").
  v3 put the durable-ingest ack on the stream so a connection survives the exchange and can be pooled; a bump fails an old↔new dial cleanly at connect, no compat shim
- Pairing (`pairing` module, ALPN `b"outl-sync/pair/1"`) — the two-sided handshake.
  The "ticket" is a base64 `EndpointAddr` (id + relay + direct addrs).
  Both sides exchange one pairing payload (carrying their **full** `EndpointAddr`) over a single bi stream and persist the remote to `peers.json`.
  **Two drivers, one handshake:**
  - **CLI** (`outl peer pair`, no running transport) → `host_pairing` / `join_pairing` bind a one-shot endpoint.
    No relay route to steal.
  - **GUI** (mobile / desktop, transport already running) → `IrohSyncTransport::pair_host` / `pair_join` reuse the **live sync endpoint** (see "One endpoint per identity, elected not assigned").
    They never call `host_pairing` / `join_pairing`.
  The endpoint-agnostic handshake halves (`accept_host_handshake` / `run_join_handshake` in `pairing`) are shared by both paths.
  The GUI side is wired through `engine_pairing` (the `PairingHub` + `PairingProtocolHandler` mounted on the sync router).
  **The ticket carries a secret** (`mint_ticket` → `PairingSecret`); the joiner proves possession with `blake3::keyed_hash(secret, its own node id)`, checked before the host discloses its workspace id.
  Keyed to the node id on purpose — a bare hash would be a replayable bearer token — and interlocked with `verify_declared_identity`, which pins that node id to the authenticated TLS identity. Neither check stands alone.
  **A refused attempt must re-arm.** The CLI loops until the window closes; the GUI takes `arm_snapshot` and only `complete_arm`s on success. Consuming the arm on any inbound dial turns the proof into a one-packet denial of the pairing flow (issue #159).

## Workspace identity is a stable shared id, NOT the path (load-bearing)

**Two paired devices are "the same workspace" because they share one `outl_core::WorkspaceId`, never because their local paths match.**
Devices live at different paths (desktop `~/outl-p2p`, mobile `…/app.outl.mobile-app/outl`); deriving identity from the path made every device compute a different gossip topic, so cross-device gossip never connected and membership never propagated.

- **Home.**
  The id is a ULID persisted at `<root>/.outl/workspace-id` (plaintext, one line), read-or-generated on first transport `start()` via `WorkspaceId::read_or_create` (an existing workspace gets one on first open, stable thereafter).
  It lives in `.outl/` (never pollutes the clean markdown) as its **own** file, not a `config.toml` field.
  `config.toml` holds the **per-device** `actor_id` while the workspace id must be **identical** across devices; keeping them separate lets pairing-adoption rewrite the id without touching the actor.
- **Gossip topic.**
  `workspace_topic_id` = `blake3(workspace_id)`, so two devices on the same workspace land on the same topic regardless of path.
- **Sync request.**
  `SyncRequest.workspace_id` carries the id; `SyncProtocolHandler::serve` **validates it against the local id** (`workspace-mismatch` close) **and calls `authz::authorize_or_close`** (`peers.json` read fresh per connection; `unknown-peer` close).
The gossip supervisor applies the same verdict to the peer it is about to **dial**, since a sync is bidirectional and the initiator ingests the responder's ops.
  Issue #158: the id only proves the peer *thinks* it belongs; a removed device still knows it.
  **The check alone was not a revocation** — the add-only membership merge re-added the peer within one 5s tick and the check then passed honestly.
  `PeersStore::remove` leaves a tombstone (`peers.json` → `revoked`) and `merge_membership` honours it, so removal holds **on this device**; it is never gossiped, so other devices keep syncing with the peer until they remove it too.
  Never give the tombstone a TTL (a revocation that undoes itself on a timer) and never drop the `PeersStore::add` clear (re-pairing must work).
  **For a device the user no longer holds, the answer is `rotate_workspace_identity` (`revoke.rs`), not a propagated tombstone.**
  Gossiping a removal would let any paired device evict any other, and the stolen-laptop attacker *holds* a paired device — so they move first. Rotation has no race: the new id never leaves the devices being re-paired, and every mechanism enforcing it (topic = `blake3(id)`, the `workspace-mismatch` close, pairing adoption) already existed. [RFC 0155](../../docs/rfcs/0155-peer-trust.md).
- **Pairing makes the joiner adopt the host's id.**
  The handshake `PairingPayload` carries each side's id; the **host keeps** its id and the **joiner adopts** it *before* the immediate post-pair `delta_sync` fires.
  Adoption is **persist-first**: `adopt_workspace_id` writes the host's id to `.outl/workspace-id`, then flips the in-memory handle; a failed write does NOT adopt (retry-safe).
  Both sides then compute the same topic, validate as one workspace, and their op logs CRDT-merge (content from both converges — expected).
  **CLI `outl peer pair` adopts too** (issue #197): `join_pairing` writes the host's id to `<root>/.outl/workspace-id` and returns a `WorkspaceAdoption`.
  Without it the paired machine keeps a fresh id and every sync is refused `workspace-mismatch` (guard `pairing_roundtrip`).
- **Live handle.**
  The id lives behind a shared `RwLock` (`SharedWorkspaceId`) read at call time by `delta_sync` + serve, so an adopted id takes effect immediately for direct sync (boot connect, 8s catch-up, immediate post-pair dial — all carry the live id).
- **Gossip re-subscribes on id change (no restart).**
  Adoption fires a `tokio::sync::broadcast::Sender<WorkspaceId>` held in the `PairingHub` (`adopt_workspace_id` sends after persisting the file + updating the `RwLock`).
  The gossip supervisor (`engine_gossip::run_gossip`) holds one receiver and, on the signal, **drops its old-topic subscription and re-subscribes to `blake3(new id)`** — same `Gossip`/`Endpoint`, no second endpoint, no `start()` restart.
  Before this, the boot-time subscription stayed on the *pre-adoption* topic, so the two devices sat on different gossip topics and no real-time announce ever crossed (the "post-pair, nothing syncs again" bug).
- **Catch-up re-dials on id change.**
  A second receiver on the **same** broadcast channel (`PairingHub::subscribe_wid_changed`) makes the catch-up loop **clear its per-session `synced` dedup** and re-dial every peer under the adopted id.
  Without it, the post-pair `delta_sync` marked the peer synced forever and later host edits never pulled (gossip was the only live path, dead per the point above).
  A dropped signal is safe — the `RwLock` is the source of truth; the signal only fixes the *real-time* + *re-dial* gaps.

## One endpoint per identity, elected not assigned (load-bearing invariant)

A device binds **one** iroh endpoint, and which process gets it is decided by a **lease**, not by being the GUI.

"Only the GUI binds" was the old policy. It fixed a real collision and assumed a GUI exists, so a headless `outl mcp serve` box synced with nobody, silently ([issue #220](https://github.com/outlmd/outl/issues/220)).
Replacing it with a lease was right; what the change nearly missed was everyone leaning on "the GUI always wins" — desktop pairing read the transport out of app state, and `outl peer status` was documented as exempt on the grounds that the CLI has no running transport to conflict with, which stopped being true the moment the MCP server could hold the endpoint.
That is root `CLAUDE.md` invariant 10 in one paragraph: when you change who decides, enumerate who was standing on the old decision.

The lease lives on the **endpoint thread**, not on the transport. Too late strands the endpoint forever, too early admits a second owner, and both fail silently.

**Full mechanism, every failure mode, and what the lease refuses: [`docs/iroh-internals.md`](../../docs/iroh-internals.md#one-endpoint-per-identity-elected-not-assigned).**

## Status from the transport (`peer_health`)

`IrohSyncTransport` tracks per-peer reachability in an `Arc<Mutex<HashMap<EndpointId, PeerHealth>>>` (the `health` module).
**Contact is what it records, and exactly two places decide it.**
`PeerConnections` (the connection pool) owns the outbound verdict, because connecting is the only step that answers "can this device be reached"; `SyncProtocolHandler::serve_exchange` owns the inbound one. Nothing else writes the map.

| what happened | recorded |
|---|---|
| the dial never connected | `record_failure(nid)` — the only thing that means offline |
| the connection opened, or a pooled one was reused | `record_reached(nid)` |
| an approved device dialed **us** | `record_inbound(remote)` (contact plus `confirmed_at`), right after `authorize_or_close` |
| the exchange completed | `record_success(nid, started)`, adding the measured rtt (`delta_sync`) |
| the exchange broke after connecting | **nothing** — the peer was reached, a half-sent push does not unmake that |

No extra endpoint and no extra dials in any of them.
The inbound position is pinned from both sides: earlier would let a refused dialer mark itself reachable on this device's dot, and later ties the record to the rest of the exchange surviving — the first version recorded after the durable-ingest ack, where a `send.finish()` that errors on an initiator which already hung up skips it entirely.

**Both halves were bugs, and they are the same bug.**
Reachability is asymmetric and outl is built on that asymmetry: a phone behind carrier NAT is the side that dials, which is why mobile forces a pass every 3s rather than waiting to be reached.
Recording only outbound dials meant a desktop logged nothing but failures against that phone while ingesting its ops, so the dot read "no peer reachable" one line above "Last synced just now".
Recording only *completed* exchanges meant the same dot flickered: a real log carries an inbound serve from a peer at 19:38:30 and that same peer's outbound dial failing on `send our ops blob` at 19:38:34, and a first sync or a 500k-op gap resend takes minutes to finish.
[#575](https://github.com/outlmd/outl/issues/575).

**The map is not threaded through the call graph.**
It used to be a parameter on `run_catch_up`, `force_sync_all`, `GossipCtx`, the pairing drain and the boot connect — five places that knew whether the *pass* worked and nothing about whether the device answered. Putting it on the pool deleted all five.
Regression net: `tests/health.rs` — an inbound serve marks the dialer, a dialer `authz` refuses is never marked, an exchange that breaks after connecting stays reachable, and a dial that never connects reads offline.

`SyncTransport::peer_health()` (a trait method in `outl-actions`, default `Vec::new()`) returns the snapshot as `Vec<outl_actions::PeerHealthSnapshot>` (`node_id`, `reachable`, `last_rtt_ms`).
`FileSyncTransport` uses the default (no peers).

The GUI status commands read it from the transport stored in Tauri state and merge it onto the full `peers.json` list, so a peer the transport hasn't dialed yet (or the file-transport case) shows offline.
The transport lives in desktop `state.iroh_transport` (`Arc<dyn SyncTransport>`, reached via the trait method) and mobile `state.iroh` (concrete `IrohSyncTransport`).
Desktop also keeps a **concrete** clone in `state.iroh_pairing` for `pair_host` / `pair_join` (not `SyncTransport` methods — the trait can't return `PeerEntry` without a dep cycle).
Both desktop slots are wired/cleared together in `wire_iroh_transport`; mobile reuses `state.iroh` for both status and pairing.
**Never** add a GUI status path that binds an endpoint with the device identity.

## Append-serialization invariant (load-bearing)

**Every op-log append the transport performs goes through one process-wide async append lock (`AppendLock`), held across open+`write_all`+`flush`+`sync_data` of each batch.**

`ingest_received_ops` is the single writer; it opens `ops-<actor>.jsonl` in append mode and writes the received batch.
Three concurrent paths reach it for the **same** file — the boot connect, the 8s catch-up loop, and gossip-triggered sync (all via `delta_sync`) — plus the inbound `serve` side.
Without serialization, two `write_all`s interleave at the syscall layer and glue two ops together with no separating newline (`…}}}{"ts":…`), corrupting the log.
That corruption is real: it was found on disk in an iCloud workspace (45 glued lines among 5261 valid ops).

Rules:

- `delta_sync` (initiator) and `SyncProtocolHandler::serve` (responder) both take/carry the **same** `AppendLock` clone and pass it to `ingest_received_ops`.
  Never add a new writer that appends to `ops-*.jsonl` without taking this lock.
- **A peer may not write OUR actor's file.**
  `write_deduped_batch` buckets on the untrusted `op.actor`, and had no guard.
  `outl_core`'s appender refuses a batch carrying a *foreign* actor's op.
  The ingest needs the mirror rule (anything but our own) and has to state it itself: that guard is `pub(super)`, reachable only through `Storage::append_ops`, which writes solely to `own_ops_path()`.
  Two things ride on it.
  `ops-<local>.jsonl` is serialized by `outl-core`'s `ops/.lock-<actor>`, a **different** lock from the one this path holds.
  And the dedup key is the HLC and content-blind, so a forged op pre-claims an HLC slot and the user's real op is then dropped as a duplicate, silently.
  Refused per-op, echo or not: the rest of the batch still lands.
  What gets *said* about the refusal is `oplog_own`'s, and it distinguishes two things that arrive under our actor.
  An **echo** is an op whose HLC our log already holds (a peer on a build older than the `origin` fix resends our gap window every exchange); it is counted in `IngestOutcome::echoed_own` and logged at `debug`.
  A **claim** is an HLC we do not hold, after the self-heal (`heal_own_index`, which returns how many unlisted HLCs the log has; those count as echoes) had its look: a forged op or our own history being short.
  It is `refused_own`, and a heal that did not run (cooldown, error) counts as refused, never as an echo.
  Claims log one `WARN` that names the peer, rate limited per (ops dir, peer) to one per `OWN_CLAIM_WARN_INTERVAL` (300 s, the same as the heal cooldown); the next one carries the totals since the last.
  `ingest_received_ops` takes the lazy peer label for it, rendered only when something was refused.
  Counts are distinct HLCs per batch.
  The receiver cannot stop an old peer from sending; only a desktop on a build with the `origin` fix does.
- **Torn-tail heal.**
  A kill mid-`write_all` leaves a fragment with no terminator, and appending straight after glues the next op onto it — the glued-line recovery cannot split a torn prefix from a good op, so BOTH are lost.
  `outl-core`'s appender heals this; the ingest, a second writer to the same files, did not until `needs_tail_separator`.
- **Cross-process flock (`ops/.append.lock`).**
  The tokio mutex is per-process, but a device runs several transports at once (GUI + MCP server + `outl sync`), and their interleaved batches produced the timestamp retrocessions behind the watermark-gap bug.
  `write_deduped_batch` therefore also takes a blocking advisory flock on `ops/.append.lock` (same mechanism as `outl-core`'s `ops/.lock-<actor>`), acquired AFTER the in-process lock and held across the whole batch, on a `spawn_blocking` thread.
  The lockfile is ephemeral and recreated on demand, so a file transport dropping the dotfile is harmless (flock state is kernel-local and never syncs).
- Write the whole per-actor batch in one `write_all`, then `flush()` + `sync_data()` **before releasing the lock**, so a concurrent reader (or `outl-core`'s `reload`) can never observe a partial line.
- **In-flight guard (defense in depth).**
  A shared `InFlightPeers` map (`try_acquire_in_flight` → RAII `InFlightGuard`) stops boot + catch-up + gossip + pairing from launching a second `delta_sync` for a peer that already has one running.
  This cuts redundant relay traffic and the pile-up of writers behind the lock.
  Each entry carries a `tokio::sync::watch` receiver whose sender lives in the guard, so a caller that must not skip can *join* the running dial: `acquire_or_join_in_flight` returns `InFlight::Running(DialDone)`, and `DialDone::finished()` resolves when that one guard drops.
  Only the forced pass joins; every other caller still skips, because the dial holding the slot lands the same result for them.
  The catch-up loop's per-session `synced` `HashSet` is a separate, complementary dedup (it skips peers already fully reconciled this session).
- Coverage: `tests/oplog_guards.rs` owns all three (the flock had **none** before — deleting its `acquire` failed nothing).
- Read-side safety net: `outl-core`'s `JsonlStorage::reload` recovers glued lines that already exist on disk (see `docs/storage.md`).
  That recovers historic corruption; the lock prevents new corruption.
  Both are needed.

## Force-sync trigger (`sync_now`)

`SyncTransport::sync_now()` (a trait method in `outl-actions`, default no-op so `FileSyncTransport` is unaffected) lets the GUI force an **immediate** delta-sync pass against every known peer instead of waiting for the 8s catch-up tick.
It backs the mobile pull-to-refresh / sync dot tap, the desktop sync dot click and the desktop Sync panel's Refresh.

Wiring mirrors the `announce_tx` / pairing-hub pattern exactly:

- `IrohSyncTransport` holds `sync_now_tx: Arc<Mutex<Option<UnboundedSender<()>>>>`, populated in `start()` (`None` before start / after shutdown = the "runtime down" guard).
- `sync_now()` sends a unit; a send error means the runtime is down, ignored (no-op), same contract as `announce_local_ops`.
- Each session in `engine_run` lends the receiver to a `drain_sync_now` task (`engine_catchup`); each signal runs `force_sync_all`, dialing **every** peer in `peers.json` (reusing the append lock + in-flight guard + health recording).

**`force_sync_all` deliberately does NOT respect the catch-up loop's per-session `synced` `HashSet`** — the whole point of a manual sync is to re-dial even healthy peers the catch-up loop leaves to gossip.
`delta_sync` is a cheap no-op on matching vector clocks, so a forced re-dial of an already-synced peer just confirms convergence.
It still honors the in-flight guard, but by **joining** the dial already running to a peer, not by skipping it (see below), and the `AppendLock`.

The GUI commands are `outl_sync_now` in each client's `commands/peers.rs` (mobile reads `state.iroh`, desktop reads `state.iroh_transport` `Arc<dyn SyncTransport>`).
The shared wrapper is `syncNow()` in `@outl/shared/api/commands`.

**Observing completion — wait for YOUR pass, not for A pass.**
`completed_sync_passes()` is a monotonic counter bumped once per drained request (every peer dialed, succeeded *or* failed — no reachability promise).
`sync_now_seq()` returns the **sequence number** of the request it enqueued (`0` = runtime down, nothing to wait for), and the drain is FIFO with a 1:1 bump, so request *n* is done exactly when `completed_sync_passes() >= n`.

Polling "did the counter move" instead is a defect, not a style nit.
Mobile fires `sync_now()` on a 3s foreground timer, so the iOS background flush read that *foreground* pass as its own ~250ms in, dropped its `beginBackgroundTask` assertion, and let iOS suspend with its own request still queued.
Pinned by `every_queued_request_advances_the_counter_by_exactly_one` (`engine_catchup.rs`).

**A completed pass means every peer was dialed or its running dial ended, and the two counters answer different questions.**
`force_sync_all` used to *skip* a peer that already had a dial running, so a pass completed in milliseconds having dialed nobody.
On a cold iOS launch that was every peer: `run_iroh` publishes `is_running()` and then spawns one boot dial per peer, so the first pass found every slot taken, a window read "synced" and the OS suspended the app mid-dial.
The pass now **joins** the dial that holds the slot (`acquire_or_join_in_flight`) and returns when it ends, so the result is in `traffic()` / `peers_reached_since` by the time `completed_sync_passes() >= seq`.
It waits for the one dial running at that moment, never for a dial that starts after it (each dial owns its own channel), so an offline peer costs one dial timeout and the outbound set not emptying cannot hold the pass.
Pinned by `a_forced_pass_waits_for_the_dial_already_in_flight` (`tests/force_sync.rs`) and `a_cold_start_pass_counts_only_after_the_boot_dial_landed` (`tests/transport_observe.rs`), which asserts at the first instant the counter says the pass is done.
Invariant 10, who stood on the old skip: boot, catch-up, gossip and pairing never relied on it (they skip for themselves and still do); the 3s foreground timer is unchanged because the drain coalesces queued requests and a join never queues another; a pass hung behind a slow first sync ends as `timed_out` in a background window, which is the honest answer.

`inbound_serves()` is the only in-flight count a background window may wait on: responder-side exchanges (`coordination::begin_inbound_serve`, RAII across the whole `serve`), which is someone else's ops seconds from the durable-ingest confirmation that stops them being re-sent.

**Never wait on the outbound dials to call the device settled.**
A version that summed both was unreachable exactly when the device was worst off: an unreachable peer costs 15s per dial (5s direct + 10s relay) while the catch-up loop starts another every 8s, so the outbound set never empties.
On device that read as `window elapsed before pass #107 settled` — the whole cap burned on a condition that could not become true, which iOS repays with fewer windows.
The in-flight map therefore stays inside `run_iroh`, unreachable from outside.

**One narrow exception: `outbound_dials_begun_by(mark)` may postpone "nobody was reached", never decide "settled".**
A pass can settle with no peer reached while a dial is still on the wire (a catch-up or gossip dial that was already running when the pass settled).
A caller deciding that verdict takes `outbound_dial_mark()` when it sees the pass settle, then reads `outbound_dials_begun_by(mark)` (`SyncTraffic::begin_outbound`, one RAII guard in `delta_sync`, so every dial path counts) and keeps waiting while it is above zero, but only until `peers_reached_since` turns positive or its own deadline, whichever is first.
Dials begun after the mark are never waited for: they are redials to a peer the pass just failed, and counting them burns the cap on a condition that never becomes true.
It is a ledger of dial ids, separate from the in-flight map for that reason: it cannot be joined and it cannot gate a dial.

**Is the runtime up, and what did a window achieve?**
`is_running()` reads the `pairing_hub` slot: true once the endpoint is bound and the router accepts, false before `start()`, after a failed bind and from the moment shutdown begins.
While it reads true `sync_now_seq()` never returns `0` (`start()` installs the channel before the thread exists, and teardown clears the slot before it aborts the drain), so a caller may wait for readiness and then treat `0` as failure.
`traffic()` and `peers_reached_since(since)` (accessors in `engine_observe.rs`, counters in `traffic.rs`) are cumulative since the transport was built.
They count ops landed on ingest, ops sent only after the peer's durable-ingest ack (a finished ack on the serve side), and distinct peers that completed an exchange in either role.
`delta_sync` and `SyncProtocolHandler` are the only writers, so a new exchange path records there or is not counted; `tests/traffic.rs` pins the counts per direction and that an unconfirmed push counts nothing.

## Resume after suspension (`resume_network`)

The one entry point a client calls when the host comes back or the network changes (`engine_resume.rs`).
It never reuses a pooled connection, rebuilds the endpoint only when it is closed, and never binds before the old endpoint finished closing.
Mechanism: [`docs/iroh-internals.md`](../../docs/iroh-internals.md#resume-after-suspension).

## Module layout (delta-sync wire vs. orchestration)

Which file owns what, and why each split happened: [`docs/iroh-internals.md` → Module layout](../../docs/iroh-internals.md#module-layout).

**`oplog_census.rs` and `oplog_select.rs` are two questions, not one file split for size.**
The census answers *what do we hold* — per-actor distinct HLCs, read off the op log's offset index with no op parsed.
The selection answers *what do we send*, and every bound in it exists because an unbounded answer killed something.
The per-exchange budget (an Android phone, 253 MB first sync), the rotating gap window (a 164 MB frame the reading side refused, stalling a workspace for eleven hours), and the byte guard that makes a built frame always a readable one.
A caller that wants a clock reaches for the first; a caller deciding what crosses the wire reaches for the second.
`oplog_select/tests.rs` is a sibling for the same reason `outl-md`'s `parse/tests.rs` is.

**One `Census` per exchange, and it carries the byte offsets.**
`Census::read` is one pass over `JsonlStorage::actor_offset_indexes`, and the three questions an exchange asks all come out of it: the clock (`vector_clock`), the selection (`ops_missing_for` ranges over the same indexes) and the op bodies (the offsets, spent by `JsonlStorage::read_ops_at_offsets`).

Each of those used to re-read the census from scratch, and the third additionally called `JsonlStorage::open`.
Counted on a real 748,684-op / 23-actor workspace: **six censuses and two full opens per exchange**, ~710 ms of CPU per peer, every 8 s, to move zero ops on a converged device — 160 MB of resident index per open, several concurrent, which is what took the desktop to 131 % of a core at peak and stopped the window taking keystrokes.
Reducing the read's constant was the *previous* round of this fix (342 ms → 100 ms, the iOS watchdog); what was left was the shape.

Three rules follow, and each is load-bearing:

- **The responder shares one census between its clock and its selection.**
  Nothing mutates the op log between those steps (the initiator's ops are ingested afterwards), so a second read re-derives the same answer at `O(total ops)`.
- **The initiator deliberately does not.**
  Its `ingest_received_ops` runs in between, so the step-1 census describes a log that no longer exists; the selection has to range over what we hold *now*, or an op that arrived from a third peer via this one waits for the next exchange.
- **`ops_missing_for` never opens storage, on any branch.**
  The guard that existed covered only `picks.is_empty()`, so the fast path was the idle device and a busy one paid the full index load.
  `a_selection_with_ops_to_send_still_costs_no_open` and `a_gap_resend_also_costs_no_open` delete the sidecars and fail if either comes back; the pre-existing `a_peer_that_is_current_costs_no_op_read` passed throughout the incident, because it only ever reached the early return.

The ingest's census (`oplog.rs`'s `write_deduped_batch`) is read **under** the append flock and must stay there: taken before the lock, it could miss a concurrent writer's op and let the batch append it twice.
That makes its cost every other op-log writer's problem on the device, which is a reason to keep it cheap rather than a reason to move it.

Root [`CLAUDE.md`](../../CLAUDE.md#critical-invariants-never-violate) invariant 15 is the rule; [`docs/performance.md`](../../docs/performance.md) has the measurements, the rejected cache design and the per-client checklist.

The **gossip supervisor** lives in `engine_gossip.rs` (`run_gossip` + `GossipCtx`).
It is one task that `select!`s over the op-announce drain, the periodic membership broadcast, the inbound gossip stream, AND the `wid_changed` signal — re-subscribing to the new topic on an id change (see "Gossip re-subscribes on id change").
It runs even with zero peers at boot, so a device that pairs later still gets a live subscription via the id-change path (the old inline block only subscribed when boot-time peers existed).

## Mesh membership auto-discovery (gossip)

Without it, a full mesh needs **every pair** of devices hand-paired; ops only reach a non-adjacent device through **transitive propagation** (A↔B↔C reconciles).
Membership gossip closes that: when A pairs with B and B already knows C, A **auto-discovers** C's reachability and then syncs C **directly**.

It lives in `engine_membership.rs` (build / parse / merge) plus the send + receive glue in `engine_gossip.rs`.

**Message kind (tagged, back-compat with op-announce).**
The op-announce is the untagged `"workspace_id\nactor\nhlc"` format.
A membership message carries a distinct first line — `MEMBERSHIP_TAG` (`"outl-membership/1"`, versioned) — followed by a JSON array of `PeerEntry` (the same node_id + relay/`endpoint_addr` reachability `peers.json` stores).
The receive side checks `parse_membership` **first**; a non-membership message falls through to the existing announce parser, so the announce path is untouched.

**Broadcast.**
A periodic task (`MEMBERSHIP_INTERVAL`, 5s) reloads `peers.json` and broadcasts the peer list (never an empty one) over the **same** gossip topic.
It reuses the **same** `Arc`-wrapped `GossipSender` as the announce drain — no second topic handle or endpoint.
It lives in the same `if !bootstrap_ids.is_empty()` block as the announce drain, so a zero-peer device neither subscribes nor gossips.

**Merge / persist flow.**
On receipt, `merge_membership` merges **unknown** peers into `peers.json` through `PeersStore::merge_unknown` (dedup by node_id, ADD-only — an existing entry's locally-captured addr, e.g. from direct pairing, is never clobbered).
It never refreshes a known peer's relay either, even when the gossiped entry carries a newer one: only the peer's own exchange does (`peers::relay`, pinned by `membership_gossip_never_rewrites_a_known_peers_relay`).
The catch-up loop reloads `peers.json` each tick and dials the freshly-merged peer — **no new dialing machinery**; the append lock / in-flight guard / health map are reused as-is.

**Trust model — the assumption is FALSE, and the hole is open.**
The argument was: every device on the workspace gossip topic is already inside the trust domain, because the topic id is `blake3(workspace_id)` (`workspace_topic_id`), so only devices paired in by *someone* ever subscribe.
The workspace id is not a secret.
It is disclosed to every device that ever paired and sits in plaintext at `.outl/workspace-id`, so a **revoked** device still knows it, can still subscribe, and a gossip message carries no proof of authorship anyone checks.

That makes this merge a way to **manufacture** authorization, not just to discover reachability.
The tombstone stops a revoked device re-adding *itself*.
It does nothing about that device generating a fresh key pair and gossiping *that* node id, which has no tombstone, is merged, and is then honestly approved by `authz` for `SYNC_ALPN`, `SNAPSHOT_ALPN` and `ASSET_ALPN` alike.
Revocation is defeated by one `SecretKey::generate`.

**Pinned, not closed**, by `gossip_can_manufacture_an_authorized_peer` (`tests/membership_trust.rs`, `#[ignore]`d).
Every candidate fix is a protocol decision, not a local one.
Filtering on `Message::delivered_from` is partial (gossip relays, so that is the neighbour, not the author) and can starve discovery.
Signing membership entries needs a wire version and a key-distribution story.
Splitting "discovered, dialable" from "approved, authorized" changes the `peers.json` schema, `outl peer list` and revocation semantics.
The module header in `engine_membership.rs` is the long form.
**Do not close it by guessing** — and do not quietly delete the ignored test.

Conservative guards that ARE in place on the merge:

- **Never add self** (drop our own node_id from any incoming list).
- **Never add an unreachable peer** (skip an entry whose `PeerEntry::iroh_endpoint_addr` won't resolve — we don't store a peer we can't dial).
- **ADD-only dedup** (a known node_id keeps its current entry).
- **Never re-add a peer this device revoked** (the tombstone).
- **Refuse an oversized list whole** (`MAX_MEMBERSHIP_ENTRIES`, 256).
  This bounds what one unauthenticated message re-broadcast every 5s can write; it does not decide who may be merged.

## Phase-2 blob transfer (snapshot + asset)

Snapshot and asset bytes move over their own ALPNs, separate from the op-log exchange, and both are **authorized per request** — not per connection, which is what let a revoked peer keep draining `assets/` until it chose to hang up.

Protocol shape, framing, and the authorization boundary: [`docs/iroh-internals.md`](../../docs/iroh-internals.md#phase-2-blob-transfer-snapshot--asset).

## Test catalog (regression + chaos)

Every bug hand-found during the sync saga has a NAMED, permanent test — the name IS the bug, so a failure is self-explanatory.
Both catalogs (named guards + the chaos battery) live in [`docs/iroh-internals.md`](../../docs/iroh-internals.md#regression-suite-pilar-2).
**Do NOT delete a named guard without deleting the bug it guards**, and add the row when you add the test.

Three suites are organised by question rather than by bug:

- `tests/revocation.rs` — *may this dialer be served?*
  Every protocol on the endpoint, in both directions, and — for `ASSET_ALPN`, the one that serves many payloads over a single connection — mid-stream as well as at connect time.
- `tests/membership_trust.rs` — *how does a node id get INTO the `peers.json` those checks read?*
  The bounded merge, and the one `#[ignore]`d test pinning the open gossip hole (`gossip_can_manufacture_an_authorized_peer`).
- `tests/oplog_guards.rs` — *what may an already-authorized peer's bytes do to our `ops/` dir?*
  Bucketing, torn-tail heal, and the cross-process flock.

In all three, **deny cases outnumber allow cases on purpose**, and the allows are load-bearing: a check that refuses everything passes every deny test ever written.
`test_support::ingest_ops` exists so a test can hand the ingest what no honest peer would send, without writing a malicious responder.

## Sync invariants

- The op log (`ops-<actor>.jsonl`) IS the offline buffer.
- On reconnect: bidirectional vector-clock delta sync.
  Both sides exchange a per-actor `ActorClock { max: Hlc, count: u64 }` — max + DISTINCT-op count — and stream missing ops.
  `oplog_census` owns every answer to "which ops do we hold" (clock, delta, ingest dedup) off `outl_core`'s offset index — **never route one back through `open` + `all_ops`**, see [Module layout](../../docs/iroh-internals.md#module-layout).
- **One exchange carries a bounded delta, and the bound cuts oldest-first.**
  `ops_missing_for` caps its selection at `MAX_OPS_PER_EXCHANGE` (20,000 ops, ~7 MB on the reference workspace) and reads only those ops through `JsonlStorage::read_ops_at`, off the offset index.
  It used to ship the whole missing set as one frame and `all_ops` its way to the selection, so a first sync cost the entire log in memory on **both** ends.
  On a real 723k-op workspace that is 719,785 ops / 253 MB against a (then) 256 MB frame ceiling: it cleared the guard by 1.2% and killed an Android phone instead of being refused, on every launch, because the ingest lands on disk before the process dies.
  The cut is oldest-first for a reason that is not aesthetic: sorting the selection by HLC leaves every actor with a **contiguous prefix** of what it owed, so the receiver's `count` stays equal to what it holds below its own `max` and the next exchange reads as a fast path rather than provoking the very gap check below.
  Regressions: `a_first_sync_is_capped_so_one_exchange_cannot_exhaust_memory`, `a_capped_first_sync_still_converges_over_repeated_exchanges`.

- **A gap resend obeys the budget too, through a window that rotates.**
  It used to cross whole, on reasoning that was right up to its last step.
  A budget cuts the oldest ops, and a gap resend exists because we cannot tell which ops below the peer's watermark are missing, so a blind cut can send a slice the peer already holds and make no progress.
  All true. What does not follow is "therefore send everything", because an oversized resend is **refused by `MAX_FRAME_BODY` on the reading side** — the same non-convergence, minus the repair, and it takes the whole exchange with it.

  Measured on the maintainer's workspace: an actor holding 508,421 ops / 164 MB against the 64 MB cap.
  Every exchange ingested the peer's ops (step 3 of `delta_sync`), built that frame (step 4), had it refused, and never reached the durable-ingest ack (step 5).
  So `pending::pushed` never ran, **no** actor's ops crossed outward, and the device went eleven hours with a green sync dot and a phone a day behind.
  One actor with a gap took the entire workspace down, in one direction, silently.

  `gap_resend_window` is the fix.
  It opens at `count - 1`, where a peer holding a prefix plus the watermark is first missing something — the shape an interrupted ingest leaves.
  When a window comes back having taught the peer nothing, **the next one starts where that one ended and wraps**.
  An unchanged `(max, count)` is exactly the signal that the window missed, so rotation is driven by the peer's own clock; a full rotation covers every op we hold, so progress is guaranteed for any subset, prefix-shaped or not.
  The cursor is per process, in memory, keyed by the clock it answered — a restart costs one extra rotation, and persisting it would be sync state about a peer living outside the op log (root `CLAUDE.md` invariant 9) to save exactly that.

  **A non-prefix subset is not hypothetical**, which is what the first version of this window got wrong.
  `full_actor_resend_converges_and_dedups` holds the *newest* ops and none of the oldest, and a window opening near `count` handed it ops it already had.
  That integration test caught it; the unit tests, written around the old "send everything", could not.

  `fit_in_frame` is the other half, and it is what makes "the frame we build is always one the peer can read" true regardless of the selection.
  The count budget bounds how **many** ops cross and nothing bounds how **big** one is (a pasted document is a single `Op::Edit`), so the encoded selection is trimmed from the end to `MAX_FRAME_BODY` before it is returned.

  **"The peer has never heard of this actor" is still NOT the same case**: a peer holding zero ops cannot already have the slice we cut, so an oldest-first prefix always lands and no rotation is needed.
  The two stay in separate piles in `ops_missing_for_capped`.
  Regressions: `a_gap_resend_obeys_the_budget_so_the_frame_is_always_sendable`, `the_window_opens_on_the_ops_the_peer_is_actually_missing`,
  `a_budgeted_gap_resend_converges_over_repeated_exchanges`, `a_window_that_teaches_the_peer_nothing_moves_on`,
  `an_oversized_selection_is_cut_to_what_a_frame_can_carry`, `the_byte_guard_never_returns_an_empty_selection`.

- **Gap detection (v2).**
  A bare max-HLC watermark assumes gapless delivery; an op landing ahead of a pending backlog made everything below the watermark permanently invisible (the Mac↔iPhone non-convergence).
  If the sender holds more distinct ops `<= max_r` than the receiver's `count`, that actor is resent from below its watermark — a rotating window, see above; it used to be the full log.
  The receiver's ingest dedup (present-set read under the append locks) absorbs the overlap and never appends an op twice.
  Accepted limit: equal counts over different subsets are indistinguishable — convergence still lands via each op's origin device, which normally holds its own actor's complete log.
  **A device that lost part of its own log is the exception, and sync cannot repair it.**
  The receiver refuses every op claiming its own actor (`write_deduped_batch`, anti-spoof), so a sender that kept resending that actor's gap window looped forever: 70 refusals in 12 minutes on a restored headless node.
  `SyncRequest.origin` / `SyncResponse.origin` (`Option<ActorId>`, absent from an old peer, which keeps the old selection) carry the sender's own actor, and `ops_missing_for` / `ops_missing_for_capped` take it as `peer_origin` and select **nothing** for that actor, gap and fast path alike.
  The skipped gap is named once per actor per process by `warn_peer_short_of_own_log`; the state is in memory only, like the gap cursor.
  `SyncRequest.home_relay` / `SyncResponse.home_relay` (`Option<String>`, same additive shape) carry the sender's own connected home relay; the receiver stores it as the way back (`peers::relay`).
  It is a `String`, not a `RelayUrl`, read by `lenient_relay`, so a malformed claim of any JSON type (a garbage string, a number, a later build's list) costs the claim and never the decode; `None` keeps the stored relay, never clears it.
  The receiving side of the same loop (a peer on a build without the field): `a_batch_of_our_own_ops_we_already_hold_is_an_echo_not_a_warning`, `an_old_peers_resend_of_our_own_log_is_split_and_warned_once` (`oplog_own/tests.rs`), `a_resend_of_our_own_ops_we_hold_counts_as_echo` and `a_forged_own_actor_batch_is_refused_counted_and_leaves_our_log_byte_identical` (`tests/oplog_guards.rs`).
  Regressions: `the_peers_own_actor_is_not_gap_resent_but_other_gaps_still_are`, `without_an_origin_the_same_gap_is_still_resent`, `the_peers_own_actor_is_not_sent_on_the_fast_path_either`, `skipping_the_peers_own_actor_still_costs_no_open` (`oplog_select/own_actor_tests.rs`), the serde pins in `protocol/delta.rs`, and `tests/own_actor_skip.rs` over a real exchange.
- Ops from actor C received via peer B are stored as `ops-<C>.jsonl` locally.
  A can get C's ops via A↔B sync even if A never connects to C directly.
- HLC sanity gate: ops with timestamps more than 24h in the future are
  logged as warnings and skipped (not applied).

## Catch-up loop (initial full sync on pairing)

Each session in `engine_run` spawns a periodic **catch-up loop** (`catch_up_loop` → `run_catch_up`)
in addition to the boot-time connect, the gossip subscribe, and the announce
drain.
It exists for one bug: a device paired AFTER `start()` writes its `PeerEntry` to `peers.json`, but the boot connect read that list once and never re-reads it, so the new peer's history is never pulled.

- **Tick**: `CATCH_UP_INTERVAL` (8s), first tick immediate, so a freshly paired peer syncs right away.
- **Each tick**: reload `PeersStore` from the same `peers.json` path the transport started with, so peers paired after boot are picked up.
- **Dial**: `PeerEntry::iroh_endpoint_addr` — stored full `endpoint_addr` (id + relay + **direct addrs**) first, then id + `relay_url`, then the bare id.
  The direct addrs are what make same-LAN connect immediate instead of waiting on n0 discovery; the boot connect and `probe_peers` use the same builder.
- **Maintenance re-sync (the convergence safety net)**: each peer's last clean sync is timestamped, and a peer is re-dialed when new this session, when its last attempt failed and its backoff elapsed, or when its last success is older than `MAINTENANCE_RESYNC` (10s).
  `delta_sync` no-ops on matching vector clocks and the in-flight guard collapses a slow re-dial into the previous one, so the short interval doesn't thunder.
- **Backoff on failure (`catchup_backoff`, issue #711)**: a failed peer is retried on the next tick, then after 2, 4, 8… ticks up to `BACKOFF_CAP` (5 min); a refusal (`not paired`, `different workspace`, `PEER_NEEDS_UPDATE`, matched exactly against the `protocol` / `pq` constants) waits the cap at once, because no retry fixes it.
  Before it, a phone off for a week cost a dial and a `WARN` every 8s for that week.
  The backoff is forgotten on a clean sync, on **a confirmation since the failure** (`PeerHealthMap::last_confirmed`: an approved inbound dial, or a forced pass or gossip dial that *completed*; a bare connect does not count, because a refusal arrives after the connection opens and mobile's 3s forced pass would otherwise undo a refusing peer's backoff every 3s), on a different address in `peers.json`, and on a workspace id change.
  Only the first failure of a run (or a change of kind) is a `WARN`; repeats are `DEBUG`.
  It is per-session reachability, in memory, never an `Op`.
  **The forced pass never consults it**: "sync now" and mobile's 3s timer still dial every peer.
- **Never dial self**: every reader that dials (boot, catch-up, forced pass, gossip bootstrap, the `outl peer status` probe) takes its list from `PeersStore::dial_targets(own_id)`.
  A workspace can list the device reading it, because two identities can share one workspace on one machine (a `cargo run` build under `$OUTL_DEVICE_DIR` is a separate device), so an entry that is a real peer for one is self for the other.

**Those two numbers set the floor on how long a device stays busy.**
An unreachable peer costs 15s per dial against an 8s tick (the catch-up backoff spaces those dials out, the forced pass does not), which is why a background window must never wait on the outbound set (see "Force-sync trigger").
  **Load-bearing**: convergence must not depend on the real-time gossip path, since the announce may never cross (flaky cross-network iroh) or never be sent at all (the ephemeral CLI, see "Who ends up with the endpoint").
  The loop re-pulls every known peer within `MAINTENANCE_RESYNC` regardless.
  The earlier "synced once, never re-dial" design broke exactly there ("paired, first sync worked, then nothing propagates"); regression: `catch_up_resyncs_peer_after_interval`.
  **The map is cleared when the workspace id changes** (`run_catch_up` `select!`s on the `wid_changed` broadcast), forcing an immediate re-dial of every peer under the adopted id.
- `PeerEntry` carries the peer's **full** `EndpointAddr` in `endpoint_addr`
  (base64 JSON), captured at pairing time after the endpoint came online —
  see "Reachability: full `EndpointAddr`" below.

`run_catch_up` is parameterized over `period`, `resync_after`, and a `resolve_peers` closure so `test_support::run_catch_up_loop` drives it over loopback (regressions `catch_up_syncs_peer_paired_after_boot`, `catch_up_resyncs_peer_after_interval`).

## What breaks when this process has no endpoint

**Read this list before changing anything about who wins the lease.**
Five things need a live local endpoint, and every one of them fails *quietly* — a `None` slot, an empty `Vec`, a `let _ = tx.send(...)`.
Root `CLAUDE.md` invariant 10 exists because a change to the election shipped without checking them, and the desktop lost the ability to pair.

| Needs a live endpoint | Without one | Who covers it |
|---|---|---|
| `IrohSyncTransport::pair_host` / `pair_join` | GUI pairing has nothing to pair *through* | the client falls back to the one-shot `host_pairing` / `join_pairing`, the CLI's path |
| `sync_now()` | force-refresh is a no-op | nothing — the desktop reports it instead of returning `Ok(())` |
| `peer_health()` | empty, so every peer reads offline | nothing yet; the status dot cannot tell this from "all peers down" |
| `announce_local_ops` | peers wake on their next catch-up tick | `MAINTENANCE_RESYNC`, at a latency cost |
| inbound `serve` | this device answers no dials | the holder serves the same `ops-*.jsonl` from the same disk |

Only the last two degrade on their own.
The top three need a decision written down, because "the GUI always has a transport" stopped being true.

## Who ends up with the endpoint

Which process typically wins, and what each loser does instead, is one fact with one home: [`docs/sync.md` → Which process holds the endpoint](../../docs/sync.md#which-process-holds-the-endpoint).
It is a *consequence* of the lease (see "One endpoint per identity, elected not assigned"), never a policy anyone hard-codes — the table above ("What breaks when this process has no endpoint") is the part you must read before changing the election.

Correctness never depends on the announce: the `MAINTENANCE_RESYNC` catch-up is the safety net that converges any writer's ops, announced or not.
Holding the endpoint is a **latency** win (real-time vs next catch-up tick); losing it costs latency, never convergence.

## Reachability: full `EndpointAddr` in `PeerEntry` (load-bearing)

`PeerEntry` persists the peer's **full** `iroh::EndpointAddr` — node id + relay
URL + **direct socket addrs** — base64-JSON-encoded in the `endpoint_addr`
field, not just the bare node id.

**Why:** a bare node id makes every connect depend on n0 discovery resolving a route, unreliable between real devices (offline dot, first sync never pulled history).
Same-WiFi devices connect instantly via direct addrs — but only if captured; the old `PeerEntry` stored `relay_url: null` and no addrs.

**Capture (`pairing::ready_addr`):** `endpoint.addr()` right after `bind()` is typically empty, so both sides call `ready_addr` before minting the ticket / sending the payload.
It awaits `endpoint.online()` under a mandatory 5s timeout, after which the addr carries relay + LAN direct addrs; on timeout we proceed anyway (the local net report usually filled them).

**Exchange:** host mints the ticket from its ready addr (joiner stores a reachable host); joiner sends its ready `EndpointAddr` in the payload (host stores a reachable joiner).

**Resolution order** (`PeerEntry::iroh_endpoint_addr`): node id, plus the stored `endpoint_addr`'s **on-LAN IPv4** direct addrs (**drop IPv6**, **drop off-LAN IPv4**; none when it is absent or will not decode), plus the relays.
The relays come from `relay_url` alone, through `peers::relay::dial_relays`: the stored relay, plus `relay.outl.app` when the stored one is the legacy n0 host (a peer that has not reported its new home yet).
`relay_url` is the owner and the relay inside `endpoint_addr` mirrors it; with neither a relay nor a direct addr, the dial is the bare id.
A corrupt `endpoint_addr` logs a warning and falls through, never failing the dial.
Not relay-only (flaky relay breaks same-WiFi sync), not all-addrs (a dead IPv6/off-LAN direct stalls multipath) — on-LAN IPv4 + relay is the balance.

**Off-LAN IPv4 drop (issue #133):** a VPN-paired peer stores tunnel IPs (`10.x`, `100.x`, WAN) beside its LAN addr, stalling iroh's multipath on the dead ones.
`iroh_endpoint_addr` keeps only IPv4 on a **local** subnet (`is_reachable_lan_ipv4` + `if-addrs`; injectable `iroh_endpoint_addr_with_ifaces`), fail-open on error.

**Back-compat:** `endpoint_addr` is `#[serde(default)]`, so old `peers.json` entries (id + `relay_url` only) still deserialize + dial via the fallback.

Ticket codec == `endpoint_addr` codec (`encode_ticket` / `decode_ticket` delegate to `peers::{encode,decode}_endpoint_addr`) — a pairing ticket IS a `PeerEntry.endpoint_addr`.

**Self-heal on inbound connect (`peers::refresh_peer_direct_addr`):** a stored addr goes stale when a peer's DHCP lease moves (stalling multipath like an off-LAN one).
On an **accepted** inbound connection `serve()` reads the live remote socket off `Connection::paths()` and rewrites the stored `endpoint_addr` to *only* that socket + the known relay, so the next catch-up dial uses the fresh route without a re-pair.
Conservative: only an **already-paired** peer (unknown id → no-op), no write when unchanged.
Regression: `refresh_peer_direct_addr_replaces_stale_keeps_relay_and_is_idempotent`.

**The relay half (`peers::adopt_announced_relay`)** runs on **both** sides of every exchange: the responder learns the initiator's relay from the request, the initiator learns the responder's from the response.
Both are needed: a phone behind carrier NAT is never dialed, so it learns the desktop's relay only from the response.
Every side decides in memory first (`relay_to_learn`), against what the stored entry dials: the responder against the entry `authz` handed back, the initiator against the relays of a dial built from the entry, or, for the gossip trigger's bare-id dial, against the entry its own `authz` handed back (`SyncPeer::bare`).
The claim is acted on only after `authz`, though the request carrying it is decoded before.
The steady state (claim already stored) reads no `peers.json` on either side; `a_claim_already_stored_never_reaches_peers_json` pins the gate for all three shapes.
The responder also skips the address refresh in memory when the `authz` entry already holds exactly the inbound socket (`PeerEntry::direct_addr_is`), so on a LAN the steady state spawns no blocking task at all.
Both write after the ack, best-effort, through the flock, never adding a peer or touching a tombstone.
The responder runs the relay half before the address refresh, and the refresh keeps `relay_url` over the relay decoded from `endpoint_addr`, so it never copies back a relay the peer stopped announcing.
The refresh still writes the whole entry from a lock-free snapshot, so a concurrent relay rewrite can be reverted; the next exchange sees the difference and rewrites it again.
iroh keeps relay paths in its in-memory remote state, so a running process can still reach a peer through the old relay until that remote goes idle or the process restarts; the persisted entry is what matters.
Regressions: `tests/relay_migration.rs` (`both_sides_learn_each_others_home_relay_in_one_exchange`, `a_peer_not_registered_on_any_relay_announces_nothing`, `the_steady_state_exchange_does_not_write_peers_json`) and `src/peers/relay_tests.rs`.

## STOPGAP: IPv4-only bind (iroh 1.0.0 multipath workaround)

Why `bind_pairing_endpoint` and the sync endpoint bind IPv4 only, and what has to be true before it is removed:
[`docs/iroh-internals.md`](../../docs/iroh-internals.md) → STOPGAP.
It is a workaround for an upstream bug, not a design decision — do not "clean it up" without reading that section.


## iroh 1.0.0 API notes (load-bearing)

The 1.0.0 surface differs from every older tutorial you will find.
The pinned list is in [`docs/iroh-internals.md`](../../docs/iroh-internals.md#iroh-100-api-notes-load-bearing) — check it before writing a call from memory, and update it when the pin moves.

## What this crate does NOT own

- CRDT logic — lives in `outl-core`
- Workspace reload / md projection — lives in `outl-actions::SyncEngine`
- iCloud / filesystem transport — lives in `outl-actions::FileSyncTransport`

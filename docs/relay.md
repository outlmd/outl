# Relay & NAT traversal

This page explains the one piece of the [iroh P2P transport](sync.md) that *isn't* peer-to-peer: the relay.
It's the part people get nervous about — "wait, my notes go through a server?" — so it's worth being precise about what a relay does, what it can see, what it can't, and which relay outl uses by default.

If you just want the short version:

> The relay helps two devices behind NAT find each other and, when they can't connect directly, forwards their **already-encrypted** bytes.
> It never sees your notes.
> outl defaults to its own relay at `relay.outl.app`, a stock `iroh-relay` the project runs on its own server.
> The public relays operated by [n0][n0] (iroh's authors) are only a fallback for a malformed `relay_url`, and the config lets you point anywhere.

---

## Why a relay exists at all

> **Why iroh (and therefore a relay) is the default transport at all:** [RFC 0038](rfcs/0038-sync-transport-and-workspace-identity.md).

Two devices on the open internet with public IPs could just open a QUIC connection and sync.
That's never the real world.

Real devices sit behind NAT — your laptop on home wifi, your phone on LTE, a machine in an office behind a corporate firewall.
None of them has a stable, dialable address.
Two peers behind two different NATs can't simply "connect to each other" because neither knows a reachable address for the other, and the NAT won't accept an unsolicited inbound packet.

This is the problem every P2P system hits, and the solution is decades old (STUN/TURN, WebRTC's ICE, Tailscale's DERP).
iroh's flavor:

1. **A rendezvous point both peers *can* reach** — the relay.
   Every endpoint, on startup, registers its "home relay" with the relay server.
   You saw this in your own log:

   ```
   INFO endpoint{id=35c8fc38bf}:relay-actor: home is now relay https://relay.outl.app./, was None
   ```

   That endpoint just told the relay — outl's own by default — "I'm reachable here."

2. **Hole punching** — using the relay to exchange addresses and timing, the two peers fire packets at each other's NATs simultaneously, punching a path open.
   When it works (it usually does), they get a **direct** QUIC connection and the relay drops out of the data path entirely.

3. **Fallback relaying** — when hole punching fails (symmetric NAT, strict firewall), the relay forwards packets between the two peers so sync still works.
   Slower, uses the relay's bandwidth, but never fails closed.

For outl this matters because the whole pitch is *no server*.
The relay is the asterisk on that claim, so the rest of this page is about shrinking that asterisk to exactly its true size — and no bigger.

---

## What the relay can see (and what it can't)

This is the part that decides whether a relay is a privacy problem.

**The relay cannot read your notes.**
Every iroh connection is end-to-end encrypted with QUIC + TLS 1.3, keyed to the peers' identities.
The relay forwards opaque ciphertext.
It has no key, so a relay — outl's, n0's, or yours — sees encrypted bytes and nothing else.
This is true on any relay, with no extra work.
The peer-to-peer key exchange is post-quantum (X25519MLKEM768), so the ciphertext a relay forwards cannot be recorded now and opened later.

**The relay can see metadata.**
Specifically, when traffic is relayed it observes:

| Visible to the relay | Not visible to the relay |
|----------------------|--------------------------|
| The two endpoint IDs (public keys) talking through it | The content of any op, block, or page |
| Connection timing — when devices sync, how often | Which pages/blocks changed |
| Packet sizes and traffic volume | Page titles, tags, backlinks, anything semantic |
| The IP each endpoint connects *from* | The op log, the CRDT state, the `.md` |

So the honest threat model is: a relay operator can learn **that** two specific devices sync, **when**, and roughly **how much** — never **what**.

And after a successful hole punch, even that shrinks: the data goes peer-to-peer and the relay only ever saw the coordination handshake, not the sync traffic.

---

## The default: `relay.outl.app`

Out of the box, with `[sync] transport = "iroh"`, outl registers against `https://relay.outl.app`.
It is the official `iroh-relay` server (the same open-source code n0 runs, from the `n0computer/iroh-relay` image), on one small server the project operates.
Zero setup, works immediately.

**Whoever runs the relay can observe sync metadata**: not content, metadata (see the table above).
For the default, that is now the outl project.
What it can see and what it cannot is spelled out in [Privacy](privacy.md#sync-relay).

What the server is today:

- **One region** (US East), one box, no SLA.
  If it is down, devices on the same LAN still sync directly (mDNS + direct addresses), and devices that already hole-punched keep their direct path; a new cross-network connection waits until it is back.
- **TLS from Let's Encrypt**, issued by the relay itself (TLS-ALPN-01), so `relay.outl.app` presents its own cert.
- **QUIC address discovery** on UDP `7842`, so devices learn their public address for hole punching.
- **IPv4 and IPv6.**
- **No per-user access control.**
  Any iroh endpoint can register; the relay only forwards ciphertext between endpoints that already know each other's id.

## Before `relay.outl.app`: the hosted relay

Builds before the switch defaulted to `use1-1.relay.avelino.outl.iroh.link`, a dedicated relay hosted by n0 for outl.
It worked well.
outl moved off it for cost: a dedicated hosted relay is billed per hour, a few hundred dollars a month, and the project makes no money per user while not controlling how many people run outl.
A fixed-price server keeps the relay bill flat whatever the usage.

**Old builds keep working during the migration.**
They have the old host compiled in, so the n0 relay stays up until the new release reaches nearly every install.
Every `peers.json` written before the switch also stores the old host as the peer's relay.
Each device rewrites its own `peers.json` entry for a peer, from that peer's claim: on every sync exchange both sides state the relay they are connected to (`home_relay` on the request and the response), and the other side stores it as the way back (`adopt_announced_relay` in `crates/outl-sync-iroh/src/peers/relay.rs`).
So once a peer runs a build that sends it and syncs, every device that syncs with it directly drops the old relay for that peer.
The claim is taken only from the peer's own exchange and acted on only after the connection proved its node id and `authz` approved it, never from membership gossip, which is not authenticated per entry.
Gossip never rewrites a known peer's relay.
A peer still on an old build sends nothing, so its entry keeps the old relay, and dialing it adds `relay.outl.app` next to it (`dial_relays`, same file): a peer still on an old build is reached on the old relay, one that upgraded but has not synced yet on the new one.
A peer stored on any other relay (yours) is dialed on that relay only.
The hint stays while n0's relay is up, because an entry that was never rewritten and has no direct address would otherwise be unreachable.
Once n0's relay is off, the hint is replaced by a load-time rewrite of the old host to `relay.outl.app`, and the old host goes from the code.

**What it does *not* change**

- **Not content privacy.**
  Content is E2E encrypted on *any* relay (ours, n0's, or yours).
  Running the box changes *who sees metadata*, not *whether content is private*.
- **Not the device-to-relay link.**
  Peer traffic is post-quantum end to end, but the HTTPS session between a device and the relay, the relay's address-discovery probe and pkarr are separate TLS sessions.
  They negotiate a post-quantum group when the server offers one and a classical group otherwise, and outl's stock relay image is classical.
  What crosses them is metadata (endpoint ids, who talks to whom), never note content.
- **Not address lookup.**
  iroh has *two* services: the **relay** (NAT traversal + fallback) and **address lookup** (endpoint ID → current home relay and addresses).
  outl still uses n0's free public address lookup (`dns.iroh.link`, pkarr): each device publishes a signed record mapping its node id to its home relay there.
  Self-hosting that is a separate, later step.

---

## Relay config

The relay URL is a config value; the iroh transport reads it and binds the long-lived sync endpoint against it:

```toml
[sync]
transport = "iroh"
relay_url = "https://relay.outl.app"   # this is the default; empty / omitted uses it too
```

Leave `relay_url` empty (or omit it) and you get outl's relay — that's the built-in default.
Point it at any other `iroh-relay` URL to override, and that endpoint uses your relay for home registration, hole-punch coordination, and fallback.

How it threads through: `crates/outl-sync-iroh/src/device.rs` is the single reader of `[sync] relay_url`.
Every client (TUI, the shared Tauri backend, `outl sync`, the MCP server) calls `build_transport` there instead of reading the config itself.
`build_transport` passes the value to `IrohSyncTransport::new`, which hands it to the endpoint builder (`bind::n0_builder_ipv4_only`).
An empty / `None` value resolves to the built-in `DEFAULT_RELAY_URL` (`https://relay.outl.app`); a non-empty value swaps in that `RelayMode::Custom` relay.
A malformed URL logs a warning and falls back to iroh's `presets::N0` (n0) relay rather than failing the bind, so a typo degrades gracefully instead of taking sync down.
Pairing follows the same rule, and there a typo leaves a trace.
With a malformed `relay_url`, `outl peer pair` logs `invalid relay_url … using n0 default relay` and pairs through an n0 relay, which is neither yours nor outl's.
The ticket carries that relay into the joiner's `peers.json`, so fix the URL and pair again.

Every endpoint the device binds uses the configured relay: the long-lived **sync** endpoint, and the short-lived endpoints of `outl peer pair` and `outl peer status`, which read the same value through `configured_relay_url`.
The desktop app is covered as well: when another outl process holds the endpoint, it pairs through the same one-shot path as `outl peer pair`.
This matters most for pairing.
The ticket carries the relay the host registered with, and the joiner stores it in `peers.json` as its way back to the host.
Until [#418](https://github.com/outlmd/outl/issues/418) the CLI paired through outl's relay whatever `relay_url` said, so a device set up for its own relay stored outl's, and on a network that reaches only your relay it could not find the host again.
If you paired that way, the entry heals itself after any successful sync with that device, which reports the relay it is really on.
Re-pair only if the two devices cannot reach each other at all.
Only the loopback test harness still binds on the default.

iroh also supports **mixing**: an endpoint can register a relay *and* keep another as a fallback.
outl's current wiring sets a single relay (`RelayMode::Custom` with one URL, `relay.outl.app` by default).
Broadening that to a relay-plus-n0 list is a one-line change in `bind::n0_builder_ipv4_only` if we want it, so the default relay doesn't have to be a single point of failure.

---

## Self-hosting your own relay

The default is outl's relay, but nothing stops you from running your own: point `[sync] relay_url` at it and that device coordinates through your box instead.
`relay.outl.app` itself is built this way, so the steps below are the ones the project followed.
The shape of standing one up:

1. **Run `iroh-relay`** on a small always-on VPS.
   It's the relay server binary from the iroh project; the official `n0computer/iroh-relay` image under docker compose is the easy path.
   Pin the tag to the iroh version outl ships (`v1.5.0` today).
   Resources are modest for op-log-sized traffic: `relay.outl.app` runs on 1 vCPU and 1 GiB of RAM, and the relay idles at about 1 MiB RSS.
   Watch the outbound transfer allowance of the plan; relayed bytes are the cost that grows.
2. **DNS.**
   Point your relay hostname (A / AAAA) at the box.
3. **TLS.**
   The relay terminates HTTPS and can issue its own Let's Encrypt cert (TLS-ALPN-01 on port 443), so the relay URL is `https://<your-host>`.
   Open UDP `7842` too if you enable QUIC address discovery.
   (Confirm the exact `iroh-relay` config against the iroh release you pin; the relay server's config surface moves faster than this doc.)
4. **Config.**
   Set `relay_url = "https://<your-host>"` in `[sync]` on every device that should use it.
   The value is per device: it lives in that device's own config, not in the workspace.
5. **(Later) Address lookup.**
   Stand up address lookup (pkarr publisher / DNS) for full independence from n0's `dns.iroh.link`, not just its relays.

---

## Troubleshooting: restrictive networks (VPN, TLS-inspection proxy)

Corporate / deep-inspection networks and VPNs break relay connectivity in three distinct ways.
The first is fixed in code; the other two are environmental and need a config or pairing change.

**TLS handshake fails with `UnknownIssuer` (fixed).**
A network with a custom root CA in the OS keychain (a TLS-inspection proxy) used to have every relay handshake rejected.
iroh trusted only Mozilla's bundled roots, not your OS trust store, even though macOS / `curl` / Safari accepted the same cert.
outl now delegates relay-TLS trust to the OS keychain (`rustls-platform-verifier`, wired in `bind::n0_builder_ipv4_only`), so a keychain-trusted proxy cert is accepted.
No action needed.

**Relay WebSocket upgrade returns `502` (self-host the workaround).**
Some proxies allow plain HTTPS but block or rewrite the HTTP `Upgrade: websocket` the relay needs, so the connection fails with `expected HTTP 101 Switching Protocols, got status code 502`.
iroh 1.0.0 has no non-WebSocket relay transport to fall back to, so there is no code fix.
Point `[sync] relay_url` at a relay on a domain/port the proxy doesn't intercept (see "Relay config" above) — a self-hosted `iroh-relay` on your own domain sidesteps the interception.

**Direct LAN sync stalls after pairing on a VPN (`MultipathNotNegotiated`).**
If you pair two devices while one is on a VPN, the captured peer address in `peers.json` picks up the VPN's tunnel IPs (`10.x`, `100.x` CGNAT, a public WAN addr) alongside the real `192.168.x` LAN address.
outl now drops direct addresses that aren't on any local subnet before dialing, so stale tunnel IPs no longer stall the connect.
If you still hit it on an old `peers.json`, **re-pair with the VPN off** for the cleanest capture, or manually strip the non-LAN `"Ip"` entries (keep only `192.168.x` and the `Relay` entry).

---

## See also

- [Sync, done right](sync.md) — the transport layer, the op log, the CRDT, and how the iroh transport plugs into `outl-actions::SyncTransport`.
- [Privacy](privacy.md) — what leaves your device and what never does.
- [Configuration](config.md) — the full `[sync]` config surface.

[n0]: https://n0.computer
[iroh]: https://www.iroh.computer

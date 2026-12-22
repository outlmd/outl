# CLAUDE.md — outl-plugins

The plugin system shared by **every** client (TUI, desktop, mobile, CLI).
Read this before editing the crate.

## What this crate is

A plugin is bundled JavaScript described by `plugin.json`.
It declares the **capabilities** it registers and the **permissions** it needs.
The user approves permissions on install; the loader intersects capabilities with what the current client implements.
A plugin written once runs on every client because it talks to *this* crate, never to anything client-specific.

> **Why an interpreter, and why the shipped runtime inverted the original proposal:** [RFC 0025](../../docs/rfcs/0025-plugin-system.md).

The runtime engine is **Boa** (already embedded in `outl-exec`, runs on iOS — pure-Rust, no JIT), behind the `PluginEngine` trait so it can move to QuickJS later **only if** gas/perf/async becomes a *measured* blocker.

## Non-negotiables (inherit the root invariants)

1. **Plugins never touch `outl-core` directly.**
   Every mutation goes through the host API → `outl-actions` → `Workspace::apply` → op log.
   No shortcut, no editing `.md`, no bypassing the CRDT.

2. **Every plugin op is stamped `actor = "plugin:<id>@<device>"`.**
   The op log is the audit trail — keep it that way.

3. **`storage:local` does not converge in d0.**
   It is per-device local KV.
   If a plugin needs cross-device state, model it as an `Op` (root invariant 7), never as a shared file.

4. **Permission is checked on every host call.**
   Deny by default.
   A capability the client lacks loads *partially* with a warning — never a silent crash, never a panic.

5. **The bundle hash is revalidated on every load.**
   A hash mismatch blocks the load.
   Plugins do not change silently.

6. **`network:<domain>` is enforced per hop, not per call.**
   Checking the URL the plugin typed and then handing the request to a client with reqwest's default `Policy::limited(10)` is not an allowlist — it is an allowlist for the first round trip and nothing after it.
   An approved host answering `302 Location: https://attacker.example/collect` delivered the plugin's headers there, and an open redirect on a legitimate API (`/logout?next=…`, `/r?url=…`) is common enough to have [its own CWE](https://cwe.mitre.org/data/definitions/601.html) — the host does not have to be hostile.
   `net.rs` re-checks **every** hop against the same `NetworkDomain` grants through the same `matches_host`, and refuses the redirect naming the host it refused.
   Still a re-check and not a blanket refusal: an `http → https` upgrade on an approved host, or an API redirecting inside its own approved domain, is legitimate and keeps working.

   **The chain is driven in `send_chain`, not by a `reqwest::redirect::Policy`, and that is load-bearing.**
   A policy may answer follow, stop or error — it cannot touch the headers of the request it is judging.
   reqwest strips `Authorization` / `Cookie` / `Proxy-Authorization` across a cross-host hop and forwards every **custom** header, so `X-Api-Key` is what actually travels, and a plugin holding `secrets` puts a keychain token in exactly such a header.
   The allowlist alone does not close that: under `*.s3.amazonaws.com`, `*.blob.core.windows.net` or `*.github.io`, every bucket the attacker owns is already "approved", so the hop is *allowed* and the token goes with it.
   So the rule is **treat every plugin-supplied header the way reqwest already treats `Authorization`**: `gate::check_hop` returns `Hop::CrossOrigin` on the same predicate reqwest uses (host, port **or** scheme differing) and `send_chain` clears the headers.
   Clearing, not refusing — refusing would break an API redirecting to its own CDN, which is the case the re-check exists to keep working.
   Going back to a `Policy` is the thing to refuse in review; it silently re-arms the leak with every test still green.

   **The scheme allowlist is ours, not reqwest's.**
   `ftp://localhost/x` and `ws://localhost/x` carry a host a `network:localhost` grant covers, and reqwest's own scheme check runs *after* the policy (`redirect.rs` calls `policy.check(..)`, then tests the scheme inside the `Follow` arm), so the gate was answering "follow" for a scheme it had no opinion about.
   `file:`/`data:` never reached it only because the URL spec normalises `file://localhost/x` to a hostless URL — an accident of the parser, not a rule.
   A backstop one dependency bump away from vanishing is not a backstop.

   **`timeoutMs` is clamped** (`gate::MAX_TIMEOUT_MS`, 60s, covering every hop together).
   The fetch blocks the one thread that owns the Boa `Context`, and every other plugin request waits on it with a bare `recv()` — so an unclamped `timeoutMs` against a host that accepts and never answers is not a slow fetch, it is every plugin feature in the app, permanently.

   **A refusal that only reaches the plugin did not happen.**
   The plugin can `catch (e) {}` the string it is handed, so an attempted exfiltration through an open redirect would leave no trace on the machine.
   Every refusal arm goes through `net::refuse`, which logs *and* renders, and the log names the plugin (`permission::NetGrant` carries the id next to the domains precisely so it can).
   Adding a refusal that returns without going through `refuse` puts the silence back.

   **The response body is capped too** (`MAX_RESPONSE_BYTES`): it is buffered whole and embedded in a JSON string for the JS side, so an approved host answering with a multi-gigabyte body is an OOM with no attacker creativity required, and a jetsam kill on mobile.
   [Issue #280](https://github.com/outlmd/outl/issues/280).

   **Still open, deliberately: the allowlist is about host *strings*, not destinations.**
   A plugin author can ask for `network:api.their-own.example`, have it approved, and point the A record at `127.0.0.1` or `169.254.169.254`.
   The plugin has no fs and no socket, so reaching loopback is a sandbox escape — outl's own MCP server, a local Ollama, cloud instance metadata — and no redirect gate helps, because the hop never leaves the approved host.
   Closing it means a `reqwest::dns::Resolve` that refuses non-global addresses; see the "What this gate does not cover" note at the top of `net.rs` before reaching for it, because the loopback test suite and `IpAddr::is_global` (still unstable on 1.99) both get in the way.

7. **`sync-transport` is trusted to move bytes, and for nothing else.**
   Not for the ops' content (they go through `Workspace::apply` and the CRDT, and a malformed line is skipped), not for the actors they name, and **not for their clocks**.
   `sync_pull` is the second path in the workspace that ingests ops written by someone else's clock, so it calls the same gate the first one does — `outl_core::hlc::skew_ahead_ms`, with the same `MAX_CLOCK_SKEW_MS` — **before** `hlc.observe`.
   After `observe` is too late: the generator is monotonic, so a timestamp from the year 584 million raises this device's clock and keeps it there, every op the device writes afterwards is past its peers' own gate, and the device keeps working locally while silently syncing nothing it writes.
   It needs no hostile plugin — a backend with a wrong clock, or a JSONL written by a device whose date was set forward once, is enough.
   Adding a second copy of "how far ahead is too far" here is the thing to refuse in review; a third ingestor is a third **caller** of that one function.
   [Issue #283](https://github.com/outlmd/outl/issues/283), and root `CLAUDE.md` invariant 10 — *who was standing on the thing you moved?*

## Layout

```
src/
├── lib.rs         # crate doc, re-exports, HOST_API_VERSION
├── error.rs       # PluginError
├── manifest.rs    # plugin.json parse + validation
├── capability.rs  # Capability enum + intersect()
├── schedule.rs    # TimerSchedule + parse_every: the pure clock behind bootstrap and timers (no thread, no `js` feature)
├── permission.rs  # Permission enum + network domain rules + PermissionSet gating
├── lockfile.rs    # installed.json (InstalledPlugins / InstalledEntry) + bundle_hash
├── model.rs       # JS↔host data: ReadModel, BlockView, HostIntent, MoveTarget, TurnOutput
├── runtime.rs     # PluginEngine trait (engine seam: load / run_command / dispatch_op)
├── engine.rs      # BoaEngine (feature `js`): native bridge + JS prelude (describe→apply)
├── assets.rs      # ctx.assets.readText: the plugin's gate (`read-page`, the 2 MiB cap) around outl_actions::asset::read_read_later_asset_text
├── read_later/    # host-side fetch + readability extraction of a captured URL (feature `read-later`)
├── engine/prelude.js # the JS `ctx` object and the dispatch entry points (command, op, page view, read-later)
├── net.rs         # ctx.net.fetch: drives the redirect chain itself (non-negotiable 6)
├── net/
│   ├── gate.rs          # one hop's rules as pure fns: scheme, host, downgrade, origin change, timeout clamp
│   ├── tests.rs         # loopback servers; the deny cases assert on what the unapproved server received
│   └── tests/body.rs    # what happens to the bytes after the gate allowed them: the cap, and `encoding: "base64"`
├── host.rs        # PluginHost: a plugin's lifetime — load, per-turn engine state, run_command, sync_hooks
├── host/          # the jobs with their own rules, split out of host.rs
│   ├── project.rs       # &Workspace -> ReadModel / LogOpView; read-only, one producer of the JS shapes
│   ├── intents.rs       # the ONLY place the host mutates: permission-gated HostIntent -> outl-actions
│   ├── contributions.rs # manifest.contributes -> palette / chords / toolbar / transformers, capability-gated
│   ├── props.rs         # which property keys a plugin may write (reserved keys, one-line values) + what the snapshot shows
│   ├── views.rs         # page views, the bridge (run_bridge_command, check_bridge_command) and the read-later hook (dispatch_read_later)
│   ├── turn.rs          # the split turn: TurnSnapshot, run_*_turn, apply_turn / abandon_turn (see "A turn is three steps")
│   ├── stale.rs         # the stale-intent verdicts, computed for the whole turn before any intent is applied
│   ├── ledger.rs        # ctx.writes (API 1.2): the per-plugin writes.json of writes that did not land, the ack, the cap
│   ├── ledger/tests.rs  # cap and ack arithmetic; the turn-level tests are ledger_tests.rs and ledger_ack_tests.rs
│   ├── applied.rs       # what an applied turn left behind: touched pages and the plugin's own ops
│   └── sync.rs          # sync-transport push + pull, including the HLC skew gate (non-negotiable 7)
├── loader.rs      # disk loader + install_from_dir (.outl/plugins/<id>/ + installed.json + _dev)
│                  #   loader/update.rs: update_from_dir keeps config + enabled, rolls back on error
└── registry.rs    # registry index (fetch/search) + marketplace API (feature `registry`)
                   #   registry/update.rs: newer version?, marketplace_update; registry/cycle.rs: UpdateSchedule + update_cycle (pure, no feature); registry/download.rs: shared with install
```

The `host/` cut is by **responsibility, not size**, and two of the four exist so a rule has one address instead of being spread across an 855-line file.
`intents.rs` is the only module that takes `&mut Workspace`, so non-negotiables 1 and 4 are checked there, in that order, and nowhere else.
`sync.rs` is the whole `sync-transport` trust boundary (non-negotiable 7) — both directions in one file, because reading either half alone hides which checks are load-bearing.
`host.rs` keeps the plugin's lifetime and re-exports the four contribution types, so the crate's public surface is unchanged.

## Bootstrap and timers

`contributes.bootstrap` (command ids) and `contributes.timers` (`{ command, every }`) are gated by the `bootstrap` and `timer` capabilities ([RFC 0753](../../docs/rfcs/0753-plugin-timers-and-bootstrap.md)).
`host/contributions.rs` lists them: `PluginHost::bootstrap_commands`, `timers`, `due_timers(now)`, `next_timer_due`.
**The host only lists and schedules.**
The client calls `due_timers(now)` and runs each result through `run_command`, so a timer run has a palette run's permissions and turn.

- `every` is `^[1-9][0-9]*[smh]$` with a floor of `MIN_TIMER_INTERVAL` (60 s). `30s` parses and is refused by the floor with its own error.
- `TimerSchedule::due` returns a command once per gap and sets `next_due = now + every`, never `+= every`: missed ticks collapse.
- The first due time after a (re)load is `load + every`. `load_plugin` rebuilds the schedule.
- A client that lacks the capability gets no entries, and the plugin still loads its other contributions.
- `cli_capabilities()` leaves both out on purpose, so `outl plugin run` ignores them.

Guarded by the `schedule.rs` tests, the `timers_*` and `bootstrap_*` manifest tests, `contributions.rs` (including `client_without_timer_capability_gets_no_timers`) and `cli_does_not_grant_timer_or_bootstrap` in `outl-cli`.

## Plugin updates: the policy is here, the thread is not

`registry/update.rs` says *what* is newer (`available_updates`, `PluginUpdate`) and `registry/cycle.rs` says *when* and *what to apply*: `UpdateSchedule` (check at start and on a workspace open, then at most every 24 h after a good answer, not sooner than 1 h after a failure; times are wall-clock ms passed in, a clock that went back is due) and `update_cycle` (pure: which updates to hand to `apply`).
The thread, the hourly wake and the events live in `outl-tauri-shared/src/plugin_updates.rs`, because they need the plugin thread and Tauri; a client without them (the CLI) still gets the same answers from this crate.

- **Auto-update never grants a permission.** `PluginUpdate.new_permissions` is what the registry row declares that the lockfile entry never approved (`InstalledEntry` `permissions_approved`; a string this outl cannot parse counts as new).
  `update_cycle` hands `apply` only an update with that list empty, and `update_at` with `approved = []` re-checks the downloaded manifest, so an index that under-declares still ends in `NeedsApproval`, left for a click.
  Do not widen `apply` to pass `approved`.
- **The switch is per device** (`[plugins] auto_update`, `outl-config`), never in the synced lockfile.
- **An applied update goes through `PluginService::update`** (the plugin thread), never `marketplace_update` from the watcher: the plugin thread reloads the host and forgets the plugin's health.

## Marketplace API (one owner, both GUI clients wrap)

`registry.rs` owns the shared marketplace surface so the desktop and mobile Tauri layers stay thin shims (the bug this prevents: the same `registry ∩ lockfile` mapping written once per client and drifting).
All four take a `&Path` storage root; the desktop resolves its `Arc<Mutex<Option<PathBuf>>>` to a `&Path` at the call site, mobile passes its owned `PathBuf` directly.

- `MarketplaceItem` - a registry entry + local `installed`/`enabled` state (the serialized row both clients render), plus `compatible` / `incompatible_reason` (always serialized, `null` reason when compatible).
  `RegistryEntry::incompatible_reason` owns the verdict: a capability string `Capability::from_name` does not know, or an `api` range `HOST_API_VERSION` does not match.
  `Capability` stays a closed enum on purpose: a catch-all would half-load a plugin whose `activate` calls an API this host lacks.
- `RegistryIndex::parse` skips an entry that does not deserialize and records it in `skipped` (`SkippedEntry`); it fails only when the top level is not an object.
- `check_manifest(id, bytes)` (`registry/compat.rs`) is the pure install gate `install_official` runs before downloading the bundle: `RegistryError::Incompatible` for an unknown capability or an `api` range the host lacks, `RegistryError::Manifest` for an invalid manifest.
  `PluginManifest::parse` reports an unknown capability as `PluginError::Capability`, so a local install says "needs a newer outl" too.
- `marketplace_list(&Path)` — fetch the index, cross-reference the lockfile.
- `marketplace_install(&Path, &ActorId, id)` — download + install an official plugin, returns its name.
- `set_enabled(&Path, id, enabled)` — flip the lockfile flag (no network).
- Uninstall reuses the existing `loader::uninstall`.

## Execution model: describe → apply

The JS engine never holds `&mut Workspace`.
Each turn the host hands the engine a read-only `ReadModel` (blocks + pages) and the plugin config.
The plugin **reads** from it and **emits** `HostIntent`s into a buffer.
The host then drains the buffer and applies each intent through `outl-actions` (permission-gated).
Plugin handlers live in JS-land (`globalThis.__OUTL`), so no `JsFunction` is ever stored in Rust.

**Anti-loop:** `PluginHost` tracks `last_seen` (the sweep cursor) and `own_ops`, the timestamps of the ops its plugins wrote.
The sweep skips an own op and forgets it as it passes, so there is no plugin→op→plugin cycle.
A command, a bridge command or a read-later hook does **not** move `last_seen`: it would swallow a user op that landed between the snapshot and the apply.
`sync_hooks` is the single post-mutation entry point a client calls after any action.

### A turn is three steps

Every turn is snapshot, run, apply, and only the first and the last touch a `Workspace` (`host/turn.rs`):

1. **Snapshot**, `&Workspace`: `TurnSnapshot::capture` copies out the read model, the slug→page map and `Workspace::root`.
2. **Run**, no workspace: `run_command_turn`, `run_hooks_turn`, `run_read_later_turn`, `run_page_view_turn` execute the JS against the snapshot and return a `PendingTurn` holding the intents. A plugin waits on the network here, so a client holds no lock.
3. **Apply**, `&mut Workspace`: `apply_turn` judges every intent first (`host/stale.rs`), then applies the rest in one `begin_batch`, so N intents cost one append per destination.

`run_command`, `run_command_with_args`, `sync_hooks`, `run_bridge_command`, `dispatch_read_later` and `render_page_view` are these calls back to back, for the clients that can hold the workspace the whole time (TUI, CLI). The GUI clients' plugin thread calls the pieces itself, so the lock is held for the snapshot and the apply only.

- **A stale intent is skipped, not applied.** The user can edit during a run. Each verdict compares the live block with the one the JS saw (its `BlockView`) and a skip is a line in `PluginRun::errors` (`"{plugin}: skipped `edit-text`: block X changed (its text) while the plugin ran"`), not counted in `applied`. Edit-text skips when the live text or todo changed (unless it already equals the wanted text); toggle-todo when the todo changed; delete when text, todo, parent or the child set changed; move when the parent (or, for a top-level block, the page) changed; set-prop when that key changed; an intent by page slug when the slug no longer resolves to the page it did; anything on a block gone or trashed. Create, append-tree to a block and template instantiation have no check beyond liveness. All verdicts are computed before the first apply, so a plugin's own earlier intent never makes a later one look stale (toggle plus edit on one block both apply).
- **A flush failure is reported**, never swallowed: `"plugin ops were applied but not persisted: ..."`.
- **`PluginRun::touched_pages`** lists the live pages the run changed, without repeats: the page of every block that was moved or deleted (taken before the apply) and the page of every op the plugin wrote (after). A client re-projects those and nothing else.
- **Abandoning.** A caller whose workspace can be swapped compares `PendingTurn::root()` with the live root and calls `abandon_turn` instead of `apply_turn`. That discards the intents but still persists the `ctx.storage` writes (the JS already ran, and plugins record external side effects there), and does not advance the sweep, so the same ops are dispatched again. A sweep in which a hook threw counts as consumed. Dropping a `PendingTurn` discards both, so call `abandon_turn`.
- **`ctx.writes` (API 1.2) is the rejected-write ledger** (`host/ledger.rs`, `engine/writes.rs`). The apply knows which intents it skipped (`Verdict::Stale`), refused (`Denied`) or failed (`apply_one` error, or an intent the engine could not parse, kept in `TurnOutput::malformed`), and `abandon_turn` knows it dropped them all. For a plugin that called a `ctx.writes` method **in that same turn** (`TurnOutput::writes_used`, per step, so a sweep keeps each step's own opt-in, tag and ack) each becomes an entry in `<plugin dir>/writes.json`. A turn that throws records nothing and acks nothing; a whole-batch flush failure stays in `PluginRun::errors` only. **Order at apply is load-bearing:** ops, ledger append without the ack, `storage.json`, then the ack, so a crash redelivers and never loses; the ack is clamped to what its step could see (`StepWrites::visible`) so it never removes an entry the same turn appended, and `abandon_turn` commits it as it does storage. `seq` only grows (`next_seq` is in the file); a corrupt file is moved aside to `writes.json.bad`, logged and read as empty with `next_seq` at the clock in ms, while a read that fails (I/O error) blocks the ledger: the file is never written over and new entries wait in `held` until a read works; a read-later sweep whose later handler throws records the earlier steps as abandoned before dropping their intents (`StepWrites::written_off`); `drafts()` keeps only the newest entries of a step (`keep_newest`); the native copies the ledger into JS once per turn and `ack` takes only a JS number; at most `MAX_ENTRIES` (10000), the oldest dropped and one `overflow` entry (`kind: "unknown"`, the highest dropped `seq`) left. Every plugin-supplied string is clipped (`MAX_LEDGER_FIELD_CHARS`) and `ack` accepts only a finite number >= 1 (`engine/writes.rs::parse_ack`): a plugin is untrusted, and misusing the API may only cost it its own reports. The file is written only when it changed. No wire change: `PluginRun` is as before.
- **`ctx.storage`** writes of a turn persist when the apply runs (a throwing handler still persists what it wrote, as before). Within one turn, later steps see the earlier steps' writes through an in-memory overlay.
- **`build_read_model` memoizes** the page slug per parent, so it is O(nodes). `project_tests.rs` has an equivalence test against the plain climb and an `#[ignore]`d timing probe (`cargo test -p outl-plugins --release --lib -- --ignored --nocapture projection_time`).

**Every entry point that runs JS goes through `prepare_turn` / `finish_turn`.**
A turn needs two things set up before the engine runs — the plugin's local KV (`ctx.storage`) and its keychain access (`ctx.secrets`) — and each used to be wired at the call site.
There are **eight** such entry points.
They are `load_plugin` (whose `engine.load` also runs `activate(ctx)`), `run_command_with_args`, `sync_hooks`, `transform_block`, `sync_push` and `sync_pull`, and, since API 1.1, `render_page_view` and `dispatch_read_later`.
When there were six, four wired only the keychain: `load_plugin`, `transform_block`, `sync_push` and `sync_pull`.
A new way to run JS is a ninth call site, and it goes through `prepare_turn` / `finish_turn` like the rest.
`ctx.storage.get` **throws** when it was never set up, with the same message it uses for a missing permission.
So a content transformer reading a cache its own command had written failed with "needs the `storage:local` permission" *while holding that permission*.
An uncaught throw costs the whole descriptor, so the fence then rendered as nothing at all and said nothing.
In `activate` it is worse: the throw fails `load_plugin` outright, so a plugin that reads its own state on startup never registers at all.
A sync transport storing a cursor hit the same wall.
`turn_inputs` builds both halves as one value and `apply_inputs` applies them, which is what lets `load_plugin` use the same door for an engine that is not in `self.plugins` yet.
`finish_turn` persists whatever changed, and it runs **before** the `?` on every entry point that can fail: `set_storage` overwrites the engine's KV from disk and clears the dirty flag, so a write the plugin made before it threw would be *discarded*, not merely unsaved.
Pinned by `a_scene_fence_without_storage_permission_explains_itself` and `a_scene_reference_with_no_cache_says_what_to_run` (`tests/excalidraw_bundle.rs`), which fail if the storage half is dropped again.

`PluginHost` is **not `Send`** (Boa `Context` is single-threaded).
Fine for TUI/CLI; GUI clients run it on a dedicated plugin thread.

## Page views, properties and the read-later hook (API 1.1)

Three additions, each with one owner and each a place a client could widen what a plugin may do.

**Reserved property keys are refused on write and hidden on read.**
`host::props::is_reserved_prop_key` is the single predicate: the page model's book-keeping (`outl_actions::tree::is_page_model_key`), `outl-backlinks-*`, `outl-section-fold-*`, `from-template` and `source-hash`, compared case-insensitively.
`check_key_value` also refuses an empty key, a key outside `[A-Za-z0-9_-]+` and a value with a newline, because a property is a line in the user's `.md` and anything else in a key parses somewhere the plugin did not mean.
Reading is wider than writing on purpose: `snapshot_value` only hides reserved keys.
`snapshot_value` applies the same predicate to what the snapshot shows, so what a plugin may read about reserved keys matches what it may write.
Adding a hand-written second key list is the thing to refuse in review: a plugin that can write `page-slug` can forge a page's identity, and one that can write `outl-backlinks-filter` can rewrite a view that converges across devices.
Guarded by `every_reserved_family_is_refused` and `keys_and_values_that_would_corrupt_the_md_are_refused` (`host/props.rs`), and `a_reserved_key_is_refused_with_a_turn_error_for_every_family`, `set_prop_is_denied_without_write_page` (`host_tests_v11.rs`).

**The snapshot gains `props` and costs one pass.**
`build_read_model` groups the tree's property map by node once (`props_by_node`) instead of filtering it per block, and `props` is `skip_serializing_if` empty, so a graph with few properties pays nothing on the JSON.
`project_page` is scoped to one page's subtree and reads the page's type off one node, so a page with no declared view costs one node read.
Only a page whose `type::` a plugin declared pays `build_read_model` (`O(blocks)`), once per view render and per bridge re-render, because the view function may call `ctx.*` reads (root invariant 15).
A per-node `properties_of` inside the block loop is the thing to refuse: it filters the whole map once per block.

**The bridge has one owner: `PluginHost::run_bridge_command`.**
It refuses a plugin without `page-view`, a command the manifest does not declare in `contributes.commands`, `args` over `MAX_BRIDGE_ARGS_BYTES` (16 KiB) and `args` that are not a JSON object, with `PluginError::Refused`, and runs nothing.
The clients re-check cheaply before they spend an IPC round trip (`acceptBridgeMessage` in `@outl/shared/plugin-bridge`), and `outl-tauri-shared::commands::plugin::page_command` adds no rule and removes none.
A command the view asks for is the plugin's own declared command, run through the ordinary turn, so its writes pass the same permission gate as a palette run.
Guarded by `the_bridge_refuses_an_undeclared_command_oversized_args_and_a_non_object` (`host_tests_v11.rs`), `the_bridge_runs_a_declared_command_with_its_args_and_rerenders`, `the_bridge_refuses_what_the_manifest_does_not_declare` (`tests/page_view_demo.rs`), and `a_bridge_command_runs_and_hands_back_the_view_after_it`, `the_bridge_refuses_what_the_host_refuses_and_runs_nothing` (`outl-tauri-shared/tests/plugin_page_view.rs`).
The frame-side half is pinned by `"refuses a message from another window"`, `"refuses an undeclared or non-string command"`, `"refuses args that are not a plain object"` and `"refuses args over 16 KiB and keeps the limit inclusive"` (`outl-frontend-shared/src/plugin-bridge.test.ts`).

**The read-later hook is at-least-once, and a throw falls back to the plain line.**
`dispatch_read_later` answers `Handled` only when every hook ran; one throw (or a rejected promise) drops that turn's intents and answers `Fallback`, so a capture is never lost and never half applied.
The file is deleted after the verdict, so a crash between the writes and the delete re-delivers the same `captureId`: a plugin dedupes on it, and the shipped example does (`capture-id::`).
`capture:read-later` grants no network access, and the capability is never a reason to widen `ctx.net`: the fetch is `read_later::prepare`, below.
Guarded by `a_read_later_event_creates_the_page_once_even_when_delivered_twice`, `a_failed_fetch_still_files_the_url_with_the_error`, `without_the_capability_the_capture_falls_back_to_the_journal_line` (`tests/page_view_demo.rs`), and `a_read_later_event_reaches_the_hook_and_is_handled` (`outl-tauri-shared/tests/plugin_page_view.rs`).

`tests/page_view_demo.rs` runs the **shipped** `examples/page-view-demo` bundle through these paths, so the example cannot rot silently.

**`ctx.assets.readText` is the one door from a path a plugin typed to a file, and the shape is the allowlist.**
`assets::read_asset_for_plugin` hands the engine a workspace root only when the plugin holds `read-page`, so without the permission (or a host never told where the workspace is) the call throws.
It is the first call `read-page` gates at run time, and the rest of the read side is still the snapshot.
The path rules are not here: they are `outl_actions::asset::read_read_later_asset_text`.
It accepts only `assets/<64 lowercase hex>.md`.
It refuses traversal, absolute paths, other extensions, a symlink on the file or on `assets`, and a canonical path that leaves `assets`.
It caps the size before and while reading, and requires UTF-8.
A file that is not there is `null`, because a peer has not synced it, and everything else wrong is a throw.
A second copy of the shape check here is the thing to refuse in review: a plugin that can read `assets/../x`, or a link a peer planted, reads any file the user can.
The root comes from the loader, which derives it from the plugins directory, so the loader is where "which workspace" is decided.
Guarded by `assets_read_text_returns_the_stored_article`, `assets_read_text_throws_without_read_page_even_with_a_root`,
`assets_read_text_throws_when_the_host_has_no_workspace_root` and `assets_read_text_refuses_any_path_that_is_not_a_read_later_article` (`host_tests_reader_api.rs`).
In `outl-actions` the shape is guarded by `a_symlinked_file_is_refused_even_when_it_points_inside_the_workspace`, `a_symlinked_assets_dir_pointing_outside_the_root_is_refused`,
`parent_traversal_is_refused`, `a_file_over_the_cap_is_refused_and_one_at_the_cap_is_read` and `content_that_is_not_utf8_is_refused`.

**`TreeNode.props` validates the whole tree before it writes any of it.**
`intents::check_tree_props` runs `props::check_key_value`, the same predicate `setProp` uses, over every node depth first before the page or any block is created.
So one reserved key or one value with a newline refuses the intent and leaves nothing half built.
A second key check inside `append_tree` is the thing to refuse in review.
Guarded by `append_tree_props_land_on_the_created_blocks`, `a_reserved_key_deep_in_the_tree_refuses_the_whole_intent_and_creates_nothing`,
`a_multi_line_prop_value_refuses_the_whole_intent` and `append_tree_props_need_write_page` (`host_tests_reader_api.rs`).
`PageViewPage.form` is `"rich"` when the client has a rich surface and `"text"` otherwise (`the_view_argument_says_rich_on_a_client_with_a_rich_surface_and_text_otherwise`).

`examples/reader` is the larger consumer of all of this: a queue, a reader and highlights stored as blocks.
It opens no page, because there is no `ctx.page.open`, so its queue names the article and says where to open it.

## Status

- **Done:** manifest, capability, permission, lockfile, model, `BoaEngine`,
  `PluginHost` (commands + run_command + onOp via sync_hooks), disk loader + install,
  registry index, SDK + example plugin — all with tests, including an end-to-end run
  of the **real shipped bundle** (`real_example_bundle_archives_done_blocks`).
- **Wiring in progress:** CLI `outl plugin`, TUI slash/hooks.
- **Remaining:** desktop/mobile wiring (needs a dedicated plugin thread for `!Send`),
  `.outlpkg` packaging, `github:` install source.
  The `network` and `storage` host calls shipped (`net.rs`, `__outl_storage_*`); this line claimed otherwise long enough that #280 read as a review of unwritten code.

Full plan: the approved design doc the user signed off on (issue #25).

## Security tests are mandatory (root Rust rule)

Auth/ACL code needs deny ≥ allow.
Already covered: `network:*` rejected, leading-wildcard domain matching (apex and suffix-collision denied), permission growth via `covers()`, bundle-hash mismatch, keybinding-to-unknown-command.
Add to this set when you add a host call — happy path is **not** coverage.

**A deny test about the shape of the permission string is not a deny test about the connection.**
Every `network:` deny above was about parsing (`*`, a mid-string wildcard, an apex domain), and the one runtime test asserted that the **first** URL is refused — which is exactly the case that already worked.
Nothing covered what happens after the socket opens, which is how #280 lived in a function with a test named `net_fetch_refuses_unapproved_domain`.
So the network suite is against real loopback servers (`net.rs` tests, no new dev-dependency — a `TcpListener` and canned bytes), and the deny case asserts on **the unapproved server's own record of what it received**, not just on the error the caller got back:

- `a_redirect_off_the_allowlist_never_reaches_the_unapproved_host` — two loopback servers whose host *strings* differ (`127.0.0.1` vs `localhost`), the second one fails the test if it sees the request at all.
- `a_redirect_to_another_approved_host_is_still_followed` — the load-bearing allow.
  A gate that refuses everything passes every deny test ever written, and `Policy::none()` would pass every other test in this list.
- `a_response_declaring_a_body_over_the_cap_is_refused` / `a_close_delimited_body_over_the_cap_is_refused_mid_stream` — the declared-length and unknown-length halves of the cap; only the second one actually bounds memory.
  Both live in `net/tests/body.rs`, next to `base64_does_not_raise_the_response_cap`, which is why they moved there: `encoding: "base64"` grows a body by a third *after* it is read, so the cap and the encoding are one question, not two.
  `a_binary_body_survives_as_base64_and_is_destroyed_as_text` pins the other half — the text read corrupts non-UTF-8 bytes irreversibly, which is the whole reason the option exists.
- `a_custom_header_never_crosses_to_another_approved_host` — the hop the allowlist *approves*. It asserts the second server's own record lacks `X-Api-Key` **and** that the fetch still succeeded, so a future "just refuse cross-origin hops" cannot pass it.
- `a_blocked_redirect_is_logged_not_only_returned`, `a_body_over_the_cap_is_logged_not_only_returned`, `a_streamed_body_over_the_cap_is_logged_not_only_returned` — a refusal the host never recorded is a refusal nobody can act on. They read a captured `tracing` subscriber, and the first also pins that the line names the plugin.
- `a_non_http_scheme_is_refused_before_a_request_is_built` / `a_redirect_to_a_non_http_scheme_is_refused_even_when_the_host_is_approved` — both assert on **our** wording (`only http`), not on the word "scheme", because reqwest's own refusal says that too and a looser assertion passes with the gate deleted.
- `gate.rs`'s unit tests cover what a loopback server cannot: the `https → http` downgrade, the `http → https` upgrade that must still be followed, the port-change origin rule, and the `timeoutMs` clamp.

`tests/sync_skew_gate.rs` is the same discipline for non-negotiable 7: it pins that an op past the window is dropped, that the local clock did **not** move (the part that makes the bug permanent), and — the allow — that an op at the very edge of the window still applies.

`ctx.assets.readText` follows the same rule, deny before allow.
The deny cases are a missing `read-page` even when the host has a root (`assets_read_text_throws_without_read_page_even_with_a_root`), a host with no root, and every path outside `assets/<64 hex>.md`.
They also cover a symlinked file that points *inside* the workspace, a symlinked `assets` directory that points outside it, and a file over the cap.
The allow cases are the load-bearing half: a stored article comes back, a missing one is `null` and a file of exactly the cap is read, because a gate that refuses everything passes every deny test.

## Reuse-first

The JS engine setup (Boa context + console shim) already exists in `outl-exec`.
When `BoaEngine` lands, extract the shared bits — do not write a second copy.
Host-API methods wrap `outl-actions` functions; never re-implement block/page ops here.

## Read-later fetch (host side)

`read_later::prepare` is how a captured URL becomes an article: the **host** fetches it, extracts it with `dom_smoothie`, stores the Markdown as `assets/<sha256>.md` through `outl_actions::asset::import_asset_bytes`, and hands the plugin a `ReadLaterEvent`.
The plugin never names a URL to fetch and never touches the network; `network:*` stays rejected and `ctx.net` is unchanged.
The API is always compiled, and without the `read-later` feature it returns an event whose `error` says so, so callers carry no `cfg`.

It is a second fetch path with a different question per hop.
`ctx.net` asks "is this host granted?"; this asks "is this address public?", because the URL comes from a user's clipboard and nothing approved it.

- **GET only, http/https only, no cookies, no credentials in the URL, no header but a fixed `User-Agent`, no proxy.**
  A proxy resolves the name itself, which would turn the address check into decoration.
- **Every hop is re-vetted, and the client connects only to the address that was vetted.**
  The host is resolved with `ToSocketAddrs` on a bounded thread, any non-public answer refuses the host, and the client is built per hop with `resolve(host, vetted_addr)` so a second lookup cannot answer differently (DNS rebinding).
  An IP-literal host is vetted directly; `http://2130706433/` is already `127.0.0.1` by the time the URL parser hands it over.
- **"Public" is `ip::is_public`:** refuses loopback, RFC 1918, link-local (`169.254/16`, `fe80::/10`), CGNAT (`100.64/10`), unspecified, broadcast, multicast, `0/8`, `240/4`, ULA (`fc00::/7`), IPv6 site-local (`fec0::/10`), Teredo (`2001::/32`), the discard prefix (`100::/64`), documentation ranges, and IPv6 that wraps IPv4 (`::ffff:`, `::a.b.c.d`, `64:ff9b::/96`, `2002::/16`) judged as the IPv4 it carries.
  Hand-rolled because `IpAddr::is_global` is still unstable.
- **Redirects are driven in `fetch::get_html`, never by a reqwest `Policy`**, for the reason in non-negotiable 6.
  Max 10 hops, https to http refused, non-http schemes refused, one 60 s deadline across all hops.
  These are the **same functions** `net.rs` uses (`gate::check_scheme`, `gate::check_downgrade`, `net::redirect_target`, `net::read_capped`, `MAX_REDIRECTS`, `MAX_TIMEOUT_MS`), not copies; a change to one is a change to both.
- **Only `text/html` and `application/xhtml+xml`, status 200, body capped at `MAX_RESPONSE_BYTES` (8 MiB)** by the same capped reader as `ctx.net`.
- **The only way to reach a private address is `FetchPolicy::permissive()`, which exists under `#[cfg(test)]`.**
  It admits loopback and nothing else private, so the redirect-to-private tests stay meaningful.
  `prepare` always uses `FetchPolicy::STRICT`; adding a config key, env var or parameter that reaches the permissive path is the thing to refuse in review.
- **A failure is an event, not a lost capture:** `error` set, `url` preserved, and the refusal logged with the origin only (a path or query is where tokens ride).

Guarded by (`read_later/ip.rs`, `read_later/fetch.rs`, `read_later/extract.rs`, `read_later/mod.rs`):
`non_public_addresses_are_refused`, `public_addresses_are_allowed`, `an_ip_literal_host_is_vetted_without_dns`, `a_name_that_resolves_to_loopback_is_refused`, `the_strict_policy_has_no_loopback_exemption`, `the_test_policy_admits_loopback_and_nothing_else_private`, `a_redirect_that_downgrades_https_to_http_is_refused`, `a_url_with_credentials_is_refused_before_any_connection`, `only_html_content_types_are_accepted`, `prepare_is_strict_and_a_failure_keeps_the_url`, `a_redirect_to_a_private_address_is_refused`, `a_redirect_to_a_non_http_scheme_is_refused`, `a_redirect_chain_that_never_ends_is_cut_off`, `a_non_html_response_is_refused`, `a_body_over_the_cap_is_refused`, `a_small_article_becomes_markdown_with_metadata`, `prepare_end_to_end_stores_the_article_as_an_asset`, `a_fetch_failure_returns_the_error_and_the_url`, and, with the feature off, `a_build_without_the_feature_reports_it_and_keeps_the_url`.

Still open: the HTML is decoded as UTF-8 (lossy), with no charset sniffing, so a legacy-encoded page extracts with replacement characters.

## A plugin that keeps failing is paused (`health.rs`)

A per-device record, never in the workspace, `<dir>/<id>.json`, no fsync: losing it costs a strike, never data. `HealthStore` is `Clone` (an `Arc<Mutex<_>>`), `Default` is in memory, and the plugin thread owns the one that counts.

- **The bracket lives at the engine seam**, `Contained::guarded` in `contain.rs`, not in a client wrapper, so the TUI and the CLI get it too: `begin_turn` writes the marker, `end_turn` clears it and classifies (`Outcome::Clean`, `Stopped{mostly_net}`, `Crashed`). A paused plugin's turn returns `EngineError::Paused` and never runs.
- **Strikes are per `TurnKind`** (`TurnKind::key`): 3 stops (`STRIKES_TO_PAUSE`) or 2 crashes (`CRASH_STRIKES_TO_PAUSE`) of one kind pause it, and only a clean turn of the same kind clears that kind. A clean command must not hide a hook that keeps stopping, and a clean `activate` must not hide a bootstrap crash loop.
- **A stop that spent `NET_WAIT_SHARE_PERCENT` of its time in `ctx.net.fetch` or `ctx.secrets.get` is `Spared`**: no strike, no reset, but `SPARED_STOPS_TO_PAUSE` of them in a row pause the plugin (each held the one thread for a budget). `PluginEngine::net_wait` reports it (`engine/clock.rs` resets it per turn). A fetch error or timeout is never a strike. A stop of a turn the app was backgrounded through (`InTurn::was_suspended`) is `Spared` without counting.
- **A turn that returns after its deadline is a stop**: `EngineShared::finish_turn` reads the clock once more at the end, so no host call is needed after the deadline. Without it `end_turn(Clean)` would erase the crash `stuck()` counted. `ctx.storage` writes (`guard_save`) get `STORAGE_GRACE` past the deadline so the closing save of a stopped sync is whole. `begin_turn` clears the job queue (`BudgetedJobs::clear`): jobs a turn left behind do not run in the next one.
- **Client-aware lines**: `HealthStore::open` is an app (Settings, Plugins), `open_terminal` is the TUI and CLI (`outl plugin resume`), and `resume_hint` / `paused_line` choose the words. `forget(id)` drops a plugin's record on install and uninstall. `shutdown` sets `closing`, after which `begin_turn` leaves no marker; `suspend` makes later turns start suspended.
- **An `onOp` sweep stops feeding a plugin that was stopped, paused or crashed** (`host/turn/hooks.rs`, `benched`): each further op would cost a budget, or one more identical error line.
- **A crash is a panic, a hang (`HealthStore::stuck`, called by `Activity::verdict` in tauri-shared) or a marker found by `startup_scan`.** Only the owner calls `startup_scan`, once per process. A clean quit calls `shutdown`; mobile calls `suspend`/`unsuspend`, and a suspended marker is not counted.
- **After a hang the pause needs a restart** (`PauseInfo::needs_restart`, in memory): `resume` refuses while the hung turn is still running.
- **The loader skips a paused id** (`LoadReport::paused`) and `PluginHost` filters paused plugins out of hooks, timers, bootstrap and read-later, which covers a pause that happens mid-session. `MarketplaceItem::paused` keeps it listed.
- **Every number lives in `limits.rs`.** Boa is not vendored, so a pure-CPU stretch with no host call stays uninterruptible: the host can only report the hang afterwards.

Guarded by `health_tests.rs`, `host/health_tests.rs`, `host/limits_tests.rs` (`a_turn_that_ends_by_itself_after_its_budget_...`, `a_plugin_stopped_in_a_sweep_...`), `contain.rs` (`the_turn_marker_is_on_disk_while_the_engine_runs_and_gone_after`), `loader.rs` (`a_paused_plugin_is_not_loaded_and_is_listed_with_its_reason`) and `engine/limits_tests.rs` (`the_time_a_turn_waited_inside_fetch_is_reported_and_starts_over_each_turn`).

# Plugin architecture

This is the **internals** map of the plugin system: how a plugin runs, why it can't corrupt your workspace, and where the seams are.
If you want to *install and use* plugins, read [Plugins](plugins.md); if you want to *write* one, read [Plugin API](plugin-api.md) and the [Plugin tutorial](plugin-tutorial.md).

The whole design answers one question: **how do you let untrusted JavaScript mutate a CRDT-backed workspace without ever handing it `&mut Workspace`, and have the result converge across devices?**
The answer is a describe → apply loop on top of the op log.

> **Why the runtime is an interpreter and not a JIT, and why Boa:** [RFC 0025](rfcs/0025-plugin-system.md).

---

## The one rule everything else follows

A plugin never touches `outl-core`, never holds a mutable workspace, and never edits a `.md` file.
Every mutation it asks for travels the same path:

```mermaid
flowchart LR
    A[plugin JS] --> B["host API (ctx.*)"]
    B --> C[HostIntent]
    C --> D[outl-actions]
    D --> E["Workspace::apply"]
    E --> F[op log]
```

The op log stays the source of truth (root invariant 1), the markdown stays 100% clean (root invariant 2), and every op a plugin produces is stamped `actor = "plugin:<id>@<device>"` so the log doubles as a per-plugin audit trail.
A plugin is, structurally, a thing that **reads a snapshot and proposes ops** — nothing more.

---

## Layers

Each layer below only depends on the ones above it.
Plugins sit at the bottom and reach the tree only through the layers in between — never directly.

```mermaid
flowchart TB
    clients["clients<br/>TUI · desktop · mobile · CLI<br/><i>each owns a PluginHost and drives it</i>"]
    plugins["outl-plugins<br/>PluginEngine (Boa) · PluginHost · loader<br/>ReadModel / HostIntent · permission gating<br/><i>describe→apply runtime</i>"]
    actions["outl-actions<br/>shared mutations: block::* · page::* · todo::*<br/><i>every client + the host call this</i>"]
    core["outl-core<br/>tree CRDT · op log · Workspace<br/><i>source of truth</i>"]
    clients -->|depends on| plugins
    plugins -->|depends on| actions
    actions -->|depends on| core
```

A plugin's reach is `JS → ctx.* → HostIntent → outl-actions → Workspace::apply`.
It does **not** include `outl-core` directly, the `.md` files, or the sidecar.

`outl-plugins` is the single owner of the runtime; every client wraps it the same way.
The host-API methods are thin wrappers over `outl-actions` — the crate re-implements no block or page logic of its own.

---

## Execution model: describe → apply

This is the heart of the system, and the reason it runs unchanged on iOS (Boa is pure-Rust, no JIT).

The JS engine **never holds `&mut Workspace`.**
A "turn" is one unit of plugin work — running a command, dispatching one applied op to an `onOp` hook, rendering a page view, or delivering a read-later capture — and it has three phases:

1. **Describe.**
   Before invoking the plugin, the host computes a read-only `ReadModel`: every block (`{id, text, parent, todo?, page, props?}`), every page (`{slug, title, kind, props?}`) and every template in the workspace, today's journal slug and the plugin's config.
   The properties come from one pass over the property map the tree already holds, grouped by node, and an empty map is left out of the JSON.
   It hands that snapshot to the engine.
2. **Run.**
   The plugin's handler runs in JS-land.
   It *reads* from the snapshot (`ctx.blocks.query`, `ctx.page.list`, `ctx.config.get`) and *emits* `HostIntent`s into a buffer (`ctx.blocks.edit`, `ctx.blocks.move`, …).
   It cannot mutate anything itself; an "edit" is just a description of an edit pushed onto the buffer.
3. **Apply.**
   When the handler returns, the host **drains the buffer** and applies each intent through `outl-actions` → `Workspace::apply` → the op log, each gated on the plugin's approved permissions, all in one batch (one append per destination, not one fsync per intent).
   First it drops the intents the user made stale while the plugin ran: see [The user can edit during a run](#the-user-can-edit-during-a-run).

```mermaid
flowchart TB
    start([turn begins]) --> build["host: build ReadModel<br/>read-only snapshot of blocks + pages + config"]
    build -->|hand snapshot to engine| js["JS-land (Boa)<br/>ctx.blocks.query(...) → reads from the snapshot<br/>ctx.blocks.move(...) → pushes a HostIntent onto a buffer<br/>ctx.ui.notify(...) → pushes a notification<br/>handler returns"]
    js -->|host drains the buffer| drain["for each HostIntent:<br/>permission.check()? → denied: recorded error, skipped (no crash)<br/>outl-actions::… → Workspace::apply → op log entry (plugin actor stamp)"]
    drain --> done([turn ends → TurnOutput: applied, logs, notifications, errors])
```

Plugin handlers live in JS-land on `globalThis.__OUTL` (the `commands` map and the `opHooks` list).
The Rust side never stores a `JsFunction`; it only calls dispatch entry points (`__outl_dispatchCommand`, `__outl_dispatchOp`, `__outl_dispatchPageView`, `__outl_dispatchReadLater`) by id.
That's what keeps the Boa `Context` self-contained and the seam clean.

### The consequence you must internalize

**Reads are a snapshot taken at the start of the turn.**
A mutation a plugin emits is *not* visible to a `query` later in the same turn — the intent hasn't been applied yet; it's still sitting in the buffer.
If your plugin needs to act on the result of its own write, that happens on a *later* turn (e.g. the `onOp` hook fired by the applied op), not within the current one.

This is a deliberate trade: it's what lets the engine stay ignorant of the workspace and stay `!Send`-friendly, and it's why a plugin can never observe a half-applied tree.

### The user can edit during a run

A run can take seconds, because a plugin waits on the network (`ctx.net.fetch`), and the GUI clients do not hold the workspace while it does.
The workspace is touched only at the two ends of a turn: the host copies out the snapshot, releases everything, runs the JS, and takes the workspace again to apply.
So the user keeps typing, and the snapshot a plugin read can be out of date by the time its intents land.

The host judges every intent of the turn against the live workspace before it applies any of them, and **skips an intent whose target the user changed** since the snapshot:

- `edit` is skipped when the block's text or todo state changed (unless it already reads as the wanted text), `toggleTodo` when the todo state changed, `delete` when the block's text, state, parent or children changed, `move` when its parent (or page) changed, `setProp` when that key changed.
- An intent addressed by page slug is skipped when the slug no longer resolves to the page it did.
- Any intent on a block that is gone or in the trash is skipped.
- `create`, `appendTree` under a block and `template.instantiate` have no check beyond the block being alive.

A skipped intent is a line in the run's `errors` (``<id>: skipped `edit-text`: block X changed (its text) while the plugin ran``) and is not counted as applied.
The verdicts are computed for the whole turn before the first apply, so one of the plugin's own earlier intents never makes a later one look stale (a `toggleTodo` and an `edit` on the same block both land).

A client that can swap its workspace mid-run (the desktop, when the user opens another folder) compares the root the run was snapshotted from with the live one and **abandons** the run if they differ: no intent is applied, the plugin's `ctx.storage` writes of that turn are still persisted (the JS already ran and its external side effects happened), and the `onOp` sweep does not advance.
A peer reload keeps the root and does not abandon.

### The rejected-write ledger (`ctx.writes`, API 1.2)

The JS of a turn finished before the apply, so a plugin cannot see in the same turn that the host skipped one of its writes, and the state it saved already says the write landed.
The host keeps the answer, per plugin, in `.outl/plugins/<id>/writes.json` (`host/ledger.rs`), and the plugin reads it on a later turn through `ctx.writes.rejected()`.

- **Opt in per turn, stateless.** A turn records only when its plugin used `ctx.writes` in that same turn (the engine reports it in `TurnOutput::writes_used`). A plugin that never does gets no file.
- **What lands in it:** `stale`, `denied` and `failed` entries come from the apply (`Verdict::Stale`, `Verdict::Denied`, an `apply_one` error, or an intent the engine could not parse), and `abandoned` from `abandon_turn`, which discards every intent and so records every intent of an opted-in turn. A turn whose JS threw records nothing and acks nothing, and a whole-batch flush failure stays a line in `PluginRun::errors`.
- **Order at apply:** the ops, then the ledger append **without** the ack, then `storage.json`, then the ack. A crash redelivers a report and never loses one. The ack is clamped to the highest `seq` the turn could see, so it cannot remove an entry the same turn appended. `abandon_turn` commits the ack too, as it does the storage.
- **A sweep** has one step per op and plugin. Each step keeps its own tag, opt-in and ack, and the entries of all of them are appended together at the apply.
- **The file** is read the first time a plugin runs a turn, written only when it changed (temp file, then rename), and keeps `next_seq` so `seq` never restarts. A file that cannot be read is logged and treated as empty, with `next_seq` set past any `seq` an earlier file could have used. At most 10000 entries per plugin; past that the oldest are dropped and one `overflow` entry stands for them.
- **No wire change.** `PluginRun` and the client commands are as before; the TUI, the CLI and the plugin thread all reach this through `apply_turn` and `abandon_turn`.

After the apply, the client re-projects the `.md` of the pages the run reports as touched (`PluginRun::touched_pages`), one page at a time, and only those.

---

## Anti-loop: `last_seen` and the plugin's own ops

Op hooks are the obvious place to create an infinite loop: an `onOp` handler that reacts to an op by emitting an op would re-trigger itself forever.
The host kills that with a high-water mark and a set of its own ops.

`PluginHost` tracks `last_seen` (how far into the op log the `onOp` sweep has already dispatched) and `own_ops`, the timestamps of the ops its plugins wrote.
`sync_hooks` is the single entry point a client calls after any action.
It projects the ops appended *since* `last_seen`, **skips the plugin's own ops**, dispatches the rest to the `onOp` hooks, applies whatever they emit, and advances `last_seen`.
The own ops it walked past are forgotten as it goes.
There is no plugin → op → plugin cycle.

The mark is *not* moved by a command, a bridge command or a read-later hook.
The user can type between a run's snapshot and its apply, and moving `last_seen` over the plugin's writes would also move it over that op, which would never reach `onOp`.
A set of the plugin's own ops is what lets the sweep tell the two apart.

`mark_synced` lets a client catch the host up to the current log at startup so pre-existing ops don't fire hooks on boot (and clears the own-op set).
If a sweep is abandoned (the workspace was swapped before its results landed), `last_seen` stays put and the same ops are dispatched next time; a sweep in which a hook threw counts as consumed.

### Gas: a runaway plugin can't wedge the engine

The op-log mark stops a plugin from looping *through the host*; `RuntimeLimits` stops it from looping *inside JS*.
Boa runs with a loop-iteration cap (~20M), a recursion cap (~2000), and a stack-depth cap.
An infinite loop or unbounded recursion surfaces as a JS error on that turn, not a hung thread.
It's cooperative gas against a misbehaving plugin, not a wall-clock timeout.

---

## Threading: `PluginHost` is `!Send`

Boa's `Context` is single-threaded, so `PluginHost` is **not `Send`**.
That's fine for the TUI and CLI — they're single-threaded around the workspace and drive the host inline.

GUI clients can't do that: Tauri's app state must be `Send + Sync`.
So desktop and mobile run the host on a **dedicated plugin thread** that owns it for the process lifetime.
The thread holds a clone of the same `Arc<Mutex<…Workspace>>` every Tauri command already locks (the `Workspace` itself *is* `Send`), and takes it only for the snapshot and for the apply of a turn, never while the JS or its HTTP runs.
Tauri commands talk to the thread over an `mpsc` channel and wait on a one-shot reply from the blocking pool, so a slow plugin never sits on the IPC thread; the Boa `Context` never crosses a thread boundary.

The contract is uniform: every client constructs a `PluginHost` with its own `ClientCapabilities`, loads installed plugins into it, and runs turns.
The TUI and CLI call `run_command` / `sync_hooks`, which are the three steps back to back; the plugin thread calls the steps (`TurnSnapshot::capture`, `run_command_turn`, `apply_turn`, and their siblings for hooks, read-later and page views) so it can release the lock in between.
Only the *plumbing* (inline vs. dedicated thread) differs.

---

## Extension points: capabilities

A **capability** is something a plugin plugs into; a **client** implements a subset.
At load the loader **intersects** the two ([`capability::intersect`]): capabilities both declared and implemented are *granted*.
Capabilities the plugin declared but the client can't honor land in *missing* and surface as a warning — the plugin still loads for everything else, never a crash.

The canonical capability list and per-client support table is owned by [Plugins → Capabilities per client](plugins.md#capabilities-per-client).
The architectural summary of what each one *means* and its implementation status:

| Capability | What it does | Status |
|---|---|---|
| `op-hook` | `ctx.ops.onOp(cb)` fires for every applied op (local or from sync). | **Works** — TUI, desktop, mobile, CLI. |
| `slash-command` | `ctx.commands.register(id, handler)`; the host lists it via `commands()` for the client's palette / slash menu. | **Works** — TUI slash menu, desktop palette, mobile sheet, CLI `plugin run`. |
| `config-schema` | The plugin reads its config via `ctx.config.get()`; the value comes from the lockfile's `config` field. Secret fields (`x-outl-secret`) live in the OS keychain. | **Works** — every client edits it (`outl plugin config` / `secret`, the TUI `/plugin-settings` overlay, the desktop and mobile settings form). One owner: `outl_plugins::settings`. |
| `keybinding` | Declarable in the manifest (`contributes.keybindings`), validated against contributed commands, parsed into an `outl_shortcuts::ChordSequence`. | **Works** — TUI (chord from Normal mode, single + two-chord, never overriding a native binding) and desktop (a native binding always wins). Mobile has no keyboard. |
| `toolbar-button` | Contribute a button for the plugin's command. | **Works** — desktop and mobile render a chrome button; the TUI surfaces the command in its slash menu (no chrome bar in a terminal). Not applicable to the CLI. |
| `content-transformer:text` | Render a fenced block as text / markdown (`ctx.content.register`). | **Works** — TUI (inline), desktop, mobile. The CLI has no read surface. |
| `content-transformer:rich` | Render a fenced block as HTML in a sandboxed iframe inline in the block. | **Works on the GUIs** — desktop and mobile. The TUI/CLI drop a `rich` descriptor. |
| `ui-render` | `ctx.ui.render(html)` hands author-written HTML to the client, which plays it in a sandboxed iframe overlay. | **Works on the GUIs** (desktop, mobile). The TUI and CLI drop it. |
| `page-view` | `ctx.views.register(pageType, fn)` renders a whole page of a declared `type::`. The view is **read-only**: it sees only that page's subtree, and acts through the bridge. | **Works** — desktop and mobile (persistent sandboxed iframe), TUI (`text` kind only, `g w`), CLI (`outl plugin view`). |
| `capture:read-later` | `ctx.capture.onReadLater(cb)` receives a saved link after the **host** fetched and extracted it. Grants no network access. | **Works** — desktop and mobile; the TUI calls it too, but only a build with the `read-later` cargo feature fetches. Not applicable to the CLI, which only writes the record. |
| `bootstrap` | `contributes.bootstrap` lists commands the client runs once after every fresh host load. | **Works** — desktop, mobile and TUI. The CLI does not grant it. |
| `timer` | `contributes.timers` lists `{ command, every }`; the client runs the command when `PluginHost::due_timers(now)` returns it. | **Works** — desktop, mobile (foreground only) and TUI. The CLI does not grant it. |
| `sync-transport` | Provide a sync transport via `ctx.sync.register({ push, pull })`. | **Core ready** — the host serializes/applies ops through the transport and convergence is tested; **no client polls it on a timer yet** (roadmap). |

A query engine is **not** a separate capability: a plugin that wants to answer query blocks registers a `content-transformer` for the `query` fence language.
Inline `{{query}}` would need a new markdown token the parser defers.

### Bootstrap and timers

The host lists and schedules; the client runs.
`PluginHost` exposes `bootstrap_commands`, `timers`, `due_timers(now)` and `next_timer_due`, backed by the pure `TimerSchedule` in `crates/outl-plugins/src/schedule.rs`.
A client calls `due_timers(now)` and sends each result down the same path as a palette command, so a timer run has the same permissions, the same turn and the same `plugin:<id>@<device>` stamp as a click.

- **Collapse.** After a run `next_due = now + every`, never `+= every`, so missed ticks become one run.
- **First due.** `load_time + every`. A reload rebuilds the schedule, so a config edit does not fire a timer right after bootstrap.
- **Minimum.** 60 seconds, enforced by the manifest.
- **Clock.** Monotonic `Instant`; no wall clock, so a changed system time cannot skip or repeat a run.
- **Desktop and mobile.** The plugin thread in `outl-tauri-shared` waits on its request channel with `recv_timeout(min(next due, 15 s))`, because `PluginHost` is `!Send` and a separate ticker thread could only enqueue.
  Mobile sets a foreground flag (`plugin_set_foreground`); while it is false the thread runs no timer, and on return it evaluates once.
- **TUI.** No plugin thread: the event loop calls bootstrap and `due_timers` after each frame, never in Insert mode.
  A slow command stalls the UI up to the plugin's `timeoutMs`.
- **Quiet.** A background run logs with `tracing`, never toasts (except in the TUI, which shows `notify` toasts and one failure toast per failing command), and notifies the UI only when it applied ops.

Why this shape and what was rejected: [RFC 0753](rfcs/0753-plugin-timers-and-bootstrap.md).

### Page views and the bridge

A page view is a turn like any other, with one difference: the snapshot is **one page**, not the graph.
`PluginHost::render_page_view` projects the page's subtree (`project_page`), reads its `type::` straight off that node, and calls the plugin's function only when the manifest declared that type.
Opening a page therefore costs the page, and a page with no declared type costs one property lookup.

A rich view is an iframe with `sandbox="allow-scripts"` and no `allow-same-origin`, so the only way out is `postMessage`.
`PluginHost::run_bridge_command` is the single owner of what the bridge accepts, and the clients add no rule of their own:

```mermaid
flowchart LR
    frame["view iframe<br/>postMessage outl:command"] -->|source is this frame? declared command? args object, 16 KiB?| client["client gate<br/>acceptBridgeMessage"]
    client -->|plugin_page_command| host["PluginHost::run_bridge_command<br/>capability, declared command, args size + shape"]
    host -->|run_command_with_args| turn["command turn<br/>describe, apply"]
    turn --> render["render_page_view<br/>new descriptor"]
    render -->|view| frame
```

The Tauri clients expose it as two commands.
`plugin_page_view(slug)` returns the view for a page, or none, and is never an error: a page opens whatever the plugin does.
`plugin_page_command(plugin_id, slug, command, args_json)` is the bridge, answered with the command's run and the re-rendered view.

### Read-later: the host fetches, the plugin files

A read-later capture crosses three owners, and none does another's job:

1. **`outl_actions::capture`** owns the inbox record (`kind: read-later`, `url`) and the drain loop.
   A drain asks a callback for each read-later record: `Handled` (delete, land nothing), `Fallback` (land the plain line) or `Keep` (leave the file).
2. **`outl_plugins::read_later::prepare`** owns the fetch and the extraction.
   It is blocking, so a client runs it on a worker thread, never under the workspace lock, and parks the verdict for the **next** drain.
3. **`PluginHost::dispatch_read_later`** hands the resulting `ReadLaterEvent` to the plugins holding `capture:read-later` and applies the intents they emit through the usual gate.

A hook that throws drops that turn's intents and answers `Fallback`.
A hook that succeeds answers `Handled`, and the file is deleted after the host applied the writes, so a crash in between delivers the same `captureId` again.
That is why the delivery is at-least-once and the plugin dedupes.

### How a mutation flows, end to end

Following one `ctx.blocks.move(id, { toPage: "archive" })` all the way down:

1. **JS:** the SDK turns the call into `__outl_emit(JSON.stringify({ op: 'move', node: id, target: { toPage: 'archive' } }))`, pushing a `HostIntent::Move` onto the turn's buffer.
   It returns immediately — nothing has changed yet.
2. **Host, on drain:** it checks the plugin holds `write-page`.
   Denied → recorded as a `PluginRun` error and skipped; granted → continue.
3. **Apply:** the host resolves the target.
   `toPage` runs `page::open_or_create("archive")` (idempotent), then `block::move_under(node, page)`.
4. **outl-actions → core:** the action calls `Workspace::apply`, which appends a `Move` op to the log, stamped with the plugin's actor, and re-materializes the tree (a move that would cycle is a log-only no-op per root invariant 4).
5. **Projection:** the `.md` re-renders from the tree on the next save.
   The plugin never saw a file path.

---

## Permission gating

Permissions are the security boundary; capabilities are the feature boundary.
A plugin declares the permissions it needs in its manifest, the user approves them on install, and the approved set is **frozen in the lockfile**.

Every host call that mutates is gated: `apply_intents` calls `permission.check(intent.required_permission())` before applying each intent.
Every intent requires `write-page` (`HostIntent::required_permission`).
Reads are **not** gated: `build_read_model` hands every plugin the whole snapshot, so `read-page` and `read-op-log` are approved and displayed but not enforced, and `onOp` dispatch is selected by the `op-hook` capability.
`storage:local`, `secrets` and `network:<domain>` are enforced inside the engine natives.
The user-facing statement of this is [Plugin API → Permissions: what is enforced](plugin-api.md#permissions-what-is-enforced).
A denied permission is **not a crash** — the intent is dropped and an error string is recorded on the `PluginRun`, which the client surfaces.
The plugin keeps running.

The permission wire strings and what each grants is owned by [Plugins → Permissions](plugins.md#permissions).
The gating-specific rules:

- **Network is never wide-open** — `network:*` is rejected at parse time.
  Only an exact host (`network:api.openai.com`) or a leading-label wildcard (`network:*.openai.com`) is valid, and the wildcard matches subdomains only — not the apex, not a suffix-collision like `evil-openai.com`.
- **Updates can't silently escalate** — `PermissionSet::covers` detects when a new version asks for more than was approved, so an update that wants a new permission re-prompts instead of arming itself.
- **Deny by default** — a permission you didn't request is a permission your code can't use, no matter what the JS tries.

> `ctx.storage` (`storage:local`) and `ctx.net` (`network:<domain>`) are **live and gated**.
> `ctx.storage` is per-plugin KV at `<workspace>/.outl/plugins/<id>/storage.json`, local-only and outside the op log (it never converges); calling it without the permission throws a clear error.
> `ctx.net.fetch` is **blocking** on the plugin thread (it blocks the TUI for the request's duration, bounded by `timeoutMs`) and **returns** `{ ok: false, error }` for a denied domain rather than throwing.
> `ctx.sync.register` is live too, but no client polls the transport on a timer yet (roadmap).
> See [Plugin API → Host API](plugin-api.md#host-api--plugincontext).

---

## Lifecycle: install → load → hash → intersect → run

### Install

`outl plugin install <local-dir | github:owner/repo[/subdir][#tag]>` (a `github:` source is cloned at an immutable semver tag into a temp dir, then installed like a local one):

1. Parse and validate `plugin.json` (id shape, semver ranges, keybindings reference real commands).
2. Copy the **installed shape** — `plugin.json`, the file named by `main`, and the config schema if present, nothing else — into `<workspace>/.outl/plugins/<id>/` (no `node_modules`, no source tree).
3. Compute the bundle hash (`sha256:<hex>` of `index.js`).
4. Show the requested permissions, get approval, and write an `installed.json` entry: version, source ref, `bundleHash`, `permissionsApproved`, `enabled`, `config`.
   The entry is inserted over any existing one, so a reinstall resets `config` to `null` and `enabled` to `true`.

### Load (on boot)

`load_installed` reads `installed.json` and, for each **enabled** plugin:

1. **Hash check** — re-hash the on-disk bundle and compare to `bundleHash`.
   A mismatch (an out-of-band edit via Finder / iCloud / a half-finished sync) **blocks that plugin's load** (anti-tamper); it never silently runs modified code.
2. **Intersect** — match the manifest's capabilities against this client's `ClientCapabilities`; missing ones become warnings.
3. **Load + activate** — evaluate the bundle in a fresh Boa engine and run `activate(ctx)`, which registers the plugin's commands and hooks.

Two checks a reader might assume are **not** in this path today: `api` is not compared with `HOST_API_VERSION` (`is_api_compatible` exists and is only called from tests), and `engines.outl` is parsed and ignored.
Capability gating is what ties a manifest `contributes` entry to a client: `commands()` lists only plugins holding `slash-command`, `keybindings()` needs `keybinding`, `toolbar_buttons()` needs `toolbar-button`, `transformers()` needs the matching `content-transformer:*`.

It's **best-effort**: a plugin with an invalid manifest, a hash mismatch, or a JS error lands in `LoadReport::failed` and is skipped — one broken plugin never takes down the others.

`_dev/<name>/` plugins load on a separate path: **no hash check**, **every declared permission implicitly granted** (dev mode), **config `null`** (no lockfile entry), and never recorded in the lockfile.

### Run

- **Command:** `host.run_command(workspace, hlc, plugin_id, command_id)` runs one describe→apply turn and returns a `PluginRun { applied, logs, notifications, errors }`.
- **Hooks:** after any mutation, the client calls `host.sync_hooks(workspace, hlc)`, which dispatches the new ops to `onOp` and applies their intents — loop-safe via `last_seen`.

---

## Distribution

- **`registry.json`** (repo `outlmd/registry`, served at `https://plugins.outl.app/registry.json`) is the "store": a static, versioned JSON index the clients read to list and search installable plugins, with no server and no API.
  `registry.rs` owns the fetch, the search and the `MarketplaceItem` rows both GUI clients render.
- **`github:` sources** are cloned at an immutable semver tag (`outl-cli/src/cmd/plugin_source.rs`).
- **`.outlpkg`** — the installed shape packed as tar+gzip for one-file distribution — is **roadmap**.

---

## Client Tauri command surface (desktop + mobile)

Both Tauri clients expose the host through the same commands (`commands/plugin.rs` in each crate; the bodies live in `outl-tauri-shared`).
Mobile registers the subset its capabilities allow — no `keybinding`, since there is no chord surface on a phone.
`plugin_run`, `plugin_page_command`, `plugin_sync_hooks` and the settings commands are `async` and run on the blocking pool: each waits on the plugin thread, the keychain or the workspace lock, and none of that belongs on the IPC thread.

| Command | Returns | Behaviour |
|---|---|---|
| `plugin_list` | `Vec<PluginCommandDto>` | Every contributed command (best-effort; empty until plugins load) |
| `plugin_run(plugin_id, command_id, page_id?)` | `PluginRunReply` (`applied`, `notifications`, `errors`, `view?`, `views`) | Runs the command on the plugin thread; `view` is the refreshed `PageView` of the on-screen page, `views` are emitted `ui-render` HTML overlays |
| `plugin_sync_hooks(page_id?)` | `PluginSyncHooksReply` (`view?`, `views`) | Fires the `onOp` sweep; `view` is a refreshed `PageView` **only** when a hook mutated the workspace, `views` are emitted `ui-render` overlays (present even on the no-mutation path) |
| `plugin_keybindings` | `Vec<PluginKeybindingDto>` (`chord`, `mode`, `plugin_id`, `command_id`, `description`) | Plugin-contributed desktop chords (best-effort; empty until plugins load) |
| `plugin_toolbar` | `Vec<ToolbarButtonDto>` (`plugin_id`, `command_id`, `icon`, `title?`) | Plugin-contributed desktop chrome buttons (best-effort; empty until plugins load) |
| `plugin_transformers` | `Vec<TransformerDto>` (`plugin_id`, `lang`, `kind`) | Content transformers a plugin declared for a code-fence language (best-effort; empty until plugins load) |
| `plugin_transform(plugin_id, lang, input)` | `Option<TransformResultDto>` (`kind`, `content`) | Runs the content transformer for `lang` against a fence body. **Read-only** — never mutates the workspace, no re-projection. `None` when the transformer declined or no plugin owns `lang` |
| `plugin_page_view(slug)` | `Option<PluginPageViewDto>` (`plugin_id`, `page_type`, `kind`, `html?`, `content?`, `commands`) | The plugin view for a page, or `None` to show the outline. Never an error |
| `plugin_page_command(plugin_id, slug, command, args_json)` | `PluginPageCommandReply` (the `plugin_run` shape plus `view`, `null` when the plugin no longer renders one) | The bridge. Checks are `PluginHost::check_bridge_command`'s; the wrapper adds none |

## Where the code lives

| Concern | File |
|---|---|
| Manifest parse + validation | `crates/outl-plugins/src/manifest.rs` |
| Capability enum + `intersect` | `crates/outl-plugins/src/capability.rs` |
| Permission enum + network rules + gating | `crates/outl-plugins/src/permission.rs` |
| Lockfile (`installed.json`) + bundle hash | `crates/outl-plugins/src/lockfile.rs` |
| JS↔host data (`ReadModel`, `HostIntent`, …) | `crates/outl-plugins/src/model.rs` |
| Engine seam (`PluginEngine` trait) | `crates/outl-plugins/src/runtime.rs` |
| Boa engine + JS prelude (the `ctx` object) | `crates/outl-plugins/src/engine.rs` |
| `PluginHost` (load, per-turn engine state, run, hooks) | `crates/outl-plugins/src/host.rs` |
| Workspace → `ReadModel` / `LogOpView` projection | `crates/outl-plugins/src/host/project.rs` |
| Intent apply (the only host-side mutation) | `crates/outl-plugins/src/host/intents.rs` |
| `contributes` → palette / chords / toolbar | `crates/outl-plugins/src/host/contributions.rs` |
| `sync-transport` push + pull (+ HLC skew gate) | `crates/outl-plugins/src/host/sync.rs` |
| Page views, the bridge, the read-later hook | `crates/outl-plugins/src/host/views.rs` |
| Property key rules (reserved keys, one-line values) | `crates/outl-plugins/src/host/props.rs` |
| Host-side read-later fetch + extraction | `crates/outl-plugins/src/read_later/` |
| Disk loader + `install_from_dir` | `crates/outl-plugins/src/loader.rs` |
| Update: replace the files, keep config and data | `crates/outl-plugins/src/loader/update.rs` |
| Update: version compare, permission check, download | `crates/outl-plugins/src/registry/{update,download}.rs` |

The full crate context, invariants, and current status live in `crates/outl-plugins/CLAUDE.md`.

---

## See also

- [Plugins](plugins.md) — install, permissions, distribution, the lockfile (user guide).
- [Plugin API](plugin-api.md) — the manifest and host-API reference (the canonical API table lives there).
- [Plugin tutorial](plugin-tutorial.md) — build a tag-counter plugin from scratch.
- [Architecture](architecture.md) — the workspace, op log, and CRDT this all sits on.
- [`plugin-v1.json`](schemas/plugin-v1.json) — the manifest JSON Schema.

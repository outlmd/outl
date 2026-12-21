# Plugin API

This is the **authoring** reference: the manifest, the host API your code talks to, and the versioning contract.
New to plugins?
Build one first with the [tutorial](plugin-tutorial.md), then keep this page open.
If you only want to install and run plugins, read [Plugins](plugins.md).

The single biggest predictor of a plugin ecosystem's survival is a stable, versioned API surface.
So this document leads with a changelog and treats every entry as a promise.

---

## API changelog

### API 1.2

Additive: everything in 1.1 behaves exactly as before, a plugin built against 1.0 or 1.1 needs no change, and a manifest that asks for `^1.1` still loads.

- **Host namespace (new):** `ctx.writes`, with `tag(label)`, `rejected()` and `ack(upToSeq)`.
  It tells a plugin which of its writes the host did not land: see [Rejected writes](#rejected-writes-api-12).
- **Capabilities, permissions, manifest:** none new.
  `ctx.writes` needs no permission, not even `storage:local`.
- **Detect it, because older hosts do not have it.**
  `ctx.writes` is absent before 1.2, and the manifest's `api` range is not checked at load (see [Versioning](#versioning)):

  ```ts
  if (typeof ctx.writes?.rejected === "function") {
    // this host reports skipped writes
  }
  ```

`HOST_API_VERSION` is `1.2.0`, and `@outl/plugin-sdk` exports the same constant.
A manifest asks for the 1.2 surface with `"api": "^1.2"`.

### API 1.1

Additive: everything in 1.0 behaves exactly as before, and a plugin built against 1.0 needs no change.

- **Capabilities (new):** `page-view` and `capture:read-later`.
  `page-view` turns a page whose `type::` a plugin declared into a persistent view: an interactive sandboxed iframe on the **GUI clients** (desktop + mobile), a `text` descriptor in the **TUI**, and `outl plugin view <id> <slug>` on the CLI.
  `capture:read-later` hands the plugin a link the user saved to read later, **after the host fetched and cleaned it**.
- **Manifest (new):** `contributes.pageViews[]`, `{ pageType }`.
- **Capabilities (new, additive, same API line):** `bootstrap` and `timer`, with `contributes.bootstrap[]` and `contributes.timers[]`.
  A plugin can run a declared command when outl loads it and on a fixed interval, with no new host call: see [Bootstrap and timers](#bootstrap-and-timers).
  `HOST_API_VERSION` stayed `1.1.0` for them; API 1.2 is the next bump.
- **Host namespaces (new):** `ctx.views.register(pageType, fn)` and `ctx.capture.onReadLater(cb)`.
- **Host calls (new):** `ctx.page.setProp(slug, key, value | null)`, `ctx.blocks.setProp(id, key, value | null)` and `ctx.page.today()`.
  `ctx.page.today()` was typed in 1.0 and threw; it now answers.
- **Snapshot (new):** `props` on every `Block` and `Page` the host hands you, omitted when empty.
- **Commands (new):** a command handler receives the `args` object a page view sent over the bridge, and `undefined` from the palette, the slash menu and `plugin run`.
- **Host calls (new):** `ctx.assets.readText(path)` reads the cleaned article a read-later capture stored, and returns `null` when the file is not on this device: see [Reading an asset](#reading-an-asset-api-11).
- **Tree (new):** a `TreeNode` accepts `props`, so `appendTree` writes a node's properties in the same turn that creates it: see [Properties](#properties-api-11).
- **Page views (new):** the page a view function receives carries `form`, `"rich"` or `"text"`, when the client says which form it can draw.
- **Permissions:** none new.
  Writing a property is a write, so it needs `write-page` like every other mutation.
  `ctx.assets.readText` is checked against `read-page`, which makes it the first call that permission gates at run time.
  `network:*` stays rejected, and `capture:read-later` grants no network access: see [Read-later hook](#read-later-hook-api-11).

A manifest asks for the 1.1 surface with `"api": "^1.1"`.
A 1.1 host reports `HOST_API_VERSION` `1.1.0`; a later minor reports its own, and `@outl/plugin-sdk` exports the same constant.

**The 1.1 additions arrive together, in one release, and no 1.1 tag exists yet.**
`ctx.assets.readText`, `TreeNode.props` and `PageViewPage.form` need a host from the same release as the rest of API 1.1.
A host built before that release can have part of the surface (`ctx.views`, say) without the rest, and the manifest's `api` range is not checked at load (see [Versioning](#versioning)), so the plugin has to ask the host instead of assuming.
Detect what you use and say so when it is missing:

```ts
if (typeof ctx.assets?.readText !== "function") {
  // show a clear message ("this version of outl cannot show saved articles")
  // instead of an empty view or a thrown error
}
```

- `ctx.assets.readText`: the `typeof` check above.
- `PageViewPage.form`: may be absent, so branch on it and keep a default (see [Page views](#page-views-api-11)).
- `TreeNode.props`: there is no flag to test.
  Do not assume `appendTree` wrote them on a host you have not seen: read the node back, or set the property with `ctx.blocks.setProp` once its id is known.

### API 1.0

The day-zero surface.

- **Capabilities (live):** `op-hook`, `slash-command`, read-only `config-schema`, `keybinding`, `toolbar-button`, `ui-render`, and `content-transformer:text` / `:rich`.
  `keybinding` fires the bound command from a chord on the **TUI** (Normal mode, single + two-chord, never overriding a native binding) and the **desktop** (a native binding always wins); mobile has no keyboard.
  On the desktop the first chord needs Ctrl, Alt or Cmd, or has to be F1 to F12; any other binding is ignored with a console warning.
  `toolbar-button` renders a chrome button on **desktop** and **mobile**, and surfaces the command in the **TUI** slash menu (a terminal has no chrome bar).
  `ui-render` and `content-transformer:rich` run author-written HTML/JS in a sandboxed iframe on the **GUI clients** (desktop + mobile); the TUI/CLI drop HTML.
  A Content-Security-Policy keeps that HTML from loading scripts, images, fonts or data from a remote host: fetch with `ctx.net.fetch` and inline the result.
  At most 3 `ui-render` overlays stay open, and a new one closes the oldest.
  `content-transformer:text` renders on every read surface (inline in the TUI).
  `sync-transport` is **core-ready** (the host serializes and applies ops through a registered `{push, pull}`) but no client polls it yet — see [Roadmap](#roadmap-not-yet-available).
- **Host namespaces (live):** `ctx.ops`, `ctx.blocks`, `ctx.page`, `ctx.commands`, `ctx.config`, `ctx.content`, `ctx.storage`, `ctx.secrets`, `ctx.net`, `ctx.sync`, `ctx.log`, `ctx.ui`. (`ctx.sync.register` is live; the client polling that drives it is roadmap.)
  `ctx.blocks.appendTree` / `ctx.page.appendTree` build a nested tree in one turn (the describe→apply escape hatch for seeding fresh content), and `ctx.blocks.query` results carry `parent` for reconstructing hierarchy.
- **Permissions:** `read-page`, `write-page`, `read-op-log`, `submit-op`, `storage:local`, `secrets`, `network:<domain>`.
  Which of them the runtime enforces is in [Permissions: what is enforced](#permissions-what-is-enforced).
- **Entry contract:** `definePlugin({ activate(ctx), deactivate?() })`.

Anything not listed here is **not** part of API 1.0, even if a capability string for it exists in the manifest schema (see [Versioning](#versioning)).

> **The SDK types describe the API 1.0 *target*; the runtime ships a subset.**
> `@outl/plugin-sdk` types every read/write as `async` / `Promise`.
> The runtime today is **synchronous** (describe → apply: reads return from a turn snapshot, writes are buffered and applied when your handler returns — see [Plugin architecture](plugin-architecture.md#execution-model-describe--apply)).
> Write against the typed contract; the [Host API](#host-api--plugincontext) table below is the authority on what actually runs.

> **Gas: the engine can't be wedged by a runaway plugin.**
> Boa runs under `RuntimeLimits` — a loop-iteration cap (~20M), a recursion cap (~2000), and a stack-depth cap.
> An infinite loop or unbounded recursion ends the turn, which counts as a stop ([Limits](#limits)). A plugin cannot catch it.
> This is cooperative gas against a misbehaving plugin, not a wall-clock timeout.

---

## Anatomy of a plugin

A plugin has two shapes: the **dev** layout (your repo) and the **installed** layout (what lands in a workspace).

### Dev layout (your repo)

```
outl-todo-archiver/
├── plugin.json             # contract with the host (manifest)
├── package.json            # build deps + SDK (NOT shipped)
├── tsconfig.json
├── config.schema.json      # JSON Schema for user config
├── src/
│   ├── index.ts            # entry: calls definePlugin(...)
│   ├── commands/
│   │   └── archive-done.ts
│   └── hooks/
│       └── on-op.ts
├── README.md
└── LICENSE
```

You build with `esbuild` / `tsup` into **one bundled `index.js`** — no `node_modules`, no runtime resolution.
The bundle must be an **IIFE** (`--format=iife`): the engine runs it as a script with no module loader, so an `export` statement is a syntax error and the plugin never loads.

### Installed layout

```
.outl/plugins/com.avelino.todo-archiver/
├── plugin.json
├── index.js                # bundled, single JS file
└── config.schema.json      # only if contributes.configSchema is set
```

`install` copies exactly three things: `plugin.json`, the file named by `main`, and the `configSchema` file.
A README or a source map in your repo does not travel.
The rule is hard: a plugin survives deleting `node_modules`.

Dev mode lives in `_dev/<name>/`: no hash check, every permission the manifest asks for granted, no lockfile entry, so no saved config (`ctx.config.get()` returns `null`).
See [Plugins → Dev mode](plugins.md#dev-mode).

Scaffolding all of the above is one command:

```sh
outl plugin init my-plugin [--id com.example.my-plugin] [--dir ./my-plugin]
```

It writes `plugin.json`, `package.json`, `tsconfig.json`, `README.md`, `.gitignore` and a starter `src/index.ts` with one `slash-command`.
`--id` defaults to `com.example.<slug>` and `--dir` to `./<slug>`.
Then `bun install && bun run build` produces `index.js`.

---

## The manifest — `plugin.json`

A single JSON file at the plugin root.
It's validated against [`plugin-v1.json`](schemas/plugin-v1.json) at install and on every load; point your editor at that `$id` for autocomplete.

| Field | Required | Description |
|---|:---:|---|
| `id` | ✅ | Reverse-DNS identity (`com.avelino.todo-archiver`). Never changes across versions. Used as the install directory and the op-log actor stamp `plugin:<id>@<device>`. |
| `name` | ✅ | Human-readable display name. |
| `version` | ✅ | Plugin version (semver). Resolved from the install tag, frozen in the lockfile. |
| `api` | ✅ | Plugin API range this plugin targets, e.g. `^1.0`. Matched against the host's plugin API, **not** the binary version. |
| `main` | ✅ | Path to the bundled entry file, e.g. `index.js`. |
| `engines.outl` | — | Minimum binary version (semver range), e.g. `>=0.8.0`. Independent of `api`. |
| `capabilities[]` | — | What the plugin plugs into (see below). |
| `permissions[]` | — | What it requests against the host (see below). |
| `description` | — | One line, shown in lists and search. |
| `icon` | — | Path to an icon inside the plugin folder. |
| `contributes.commands[]` | — | `{ id, title }`: what the slash menu, palette and mobile sheet list. Needs the `slash-command` capability, or the command is not listed. |
| `contributes.keybindings[]` | — | `{ command, key, when? }`: default chord for a command. `key` is `Ctrl+Shift+A` or a two-chord sequence `Ctrl+G A` (three or more parts are skipped). A chord needs `Ctrl`, `Alt` or `Meta`, or is one of `F1` to `F12`: a bare letter would steal typing, so it is skipped. `when` is `tui`, `desktop` or `mobile`. Needs the `keybinding` capability. |
| `contributes.toolbar[]` | — | `{ command, icon, title?, when? }`: a chrome button. `icon` is a short glyph or emoji, `title` the tooltip, `when` is `desktop` or `mobile`. Needs the `toolbar-button` capability. |
| `contributes.transformers[]` | — | `{ lang, kind? }`: a code-fence language the plugin renders, `kind` is `"text"` (default) or `"rich"`. Clients only call plugins that declare the language here, so `ctx.content.register` alone is not enough. Needs `content-transformer:text` or `:rich` to match. |
| `contributes.pageViews[]` | — | `{ pageType }`: a `type::` value whose pages the plugin renders as a view (API 1.1). Needs the `page-view` capability, and `pageType` must be non-empty and unique, compared case-insensitively. |
| `contributes.bootstrap[]` | — | Command ids to run once each time the plugin is loaded: see [Bootstrap and timers](#bootstrap-and-timers). Needs the `bootstrap` capability. |
| `contributes.timers[]` | — | `{ command, every }`: run a command on an interval. `every` is `<n>s`, `<n>m` or `<n>h`, at least `1m`. Needs the `timer` capability. |
| `contributes.configSchema` | — | Path to a JSON Schema file (`config.schema.json`) for the user-editable config form. |
| `author`, `license`, `homepage`, `repository`, `funding`, `locales`, `keywords`, `category` | — | Descriptive, none of it load-bearing. Read from the **top level** of `plugin.json` (`author` is a string like `"Name <mail>"` or `{ name, email?, url? }`). |

Validation at install and on every load, with the error you get:

| Rule | Error starts with |
|---|---|
| `id` is lowercase `[a-z0-9-]` labels, at least two, no empty label, no leading or trailing `-` | `invalid manifest: invalid id` |
| `name` is not blank | `invalid manifest: name must not be empty` |
| `main` and `configSchema` are relative, with no `..`, no leading `/`, `\` or `~`, and no `:` | `invalid manifest: main must be a relative path inside the plugin` |
| every keybinding and toolbar `command` names a declared command | `invalid manifest: keybinding references unknown command` |
| capabilities and permissions are known strings, `network:*` is not allowed | `unknown permission`, `network:* is not allowed` |
| `contributes.pageViews` needs the `page-view` capability, and each `pageType` is non-empty and unique | `invalid manifest: ` + ``contributes.pageViews` requires the `page-view` capability``, `pageViews: empty`, `pageViews: duplicate` |
| `contributes.bootstrap` and `contributes.timers` need their capability, name a declared command, and list each command once | `invalid manifest: ` + ``contributes.bootstrap` requires the `bootstrap` capability``, ``contributes.timers` requires the `timer` capability``, `bootstrap references unknown command`, `timers references unknown command`, `bootstrap: duplicate command`, `timers: duplicate command` |
| a timer's `every` matches `^[1-9][0-9]*[smh]$` and is between 60 seconds and 7 days | `invalid manifest: timers: `every` ... is not a duration like 30s, 5m or 1h`, `timers: `every` must be at least 1m` (`30s` parses, then fails the minimum), and `Name (id): timer `every` is `...`. Limit timer-every=...` above 7 days |

> **The shipped schema and the loader disagree about metadata.**
> [`plugin-v1.json`](schemas/plugin-v1.json) groups `author`, `license` and friends under a `metadata` object, and the loader reads them from the top level.
> Every example in `examples/` puts them at the top level, so do the same.
> An object named `metadata` is ignored by the loader.

### `id` — reverse-DNS

The `id` is identity, not a label.
It's the directory name under `.outl/plugins/`, and it's what stamps the op log, so it must be stable forever and unique across the ecosystem.
Pattern: lowercase reverse-DNS, e.g. `com.avelino.todo-archiver`.

### `capabilities[]`

The loader intersects what you declare with what the running client implements (see [Plugins → Capabilities per client](plugins.md#capabilities-per-client)).
A capability the client can't honor lands in a warning, and the plugin still loads for the rest.

Live capabilities: `op-hook`, `slash-command`, `keybinding`, `config-schema`, `toolbar-button`, `ui-render`, `content-transformer:text` / `:rich`, and, since API 1.1, `page-view` and `capture:read-later`, plus `bootstrap` and `timer` (see below).
Declare the capability for each thing you contribute.
A command in `contributes.commands` without `slash-command` is never listed, a keybinding without `keybinding` never binds, and so on.
`query-provider` parses but nothing uses it.
`sync-transport` is core-ready (the host serializes/applies ops through a registered transport) but no client polls it yet.
A plugin that wants to be a query engine registers a `content-transformer` for the `query` fence language (` ```query `).
Plugins and JS code blocks can also call `outl.query({ status: "todo", … })` to get structured `QueryHit[]` results — see [Query code blocks → Plugin SDK API](query.md#plugin-sdk-api-outlquery).
Blocks on template pages are left out unless the call passes `includeTemplates: true`.

### Bootstrap and timers

A plugin can do work without the user asking.
It does not schedule anything itself: it **declares** a command, and the host runs it.

```json
{
  "capabilities": ["slash-command", "bootstrap", "timer"],
  "contributes": {
    "commands": [{ "id": "sync", "title": "Sync now" }],
    "bootstrap": ["sync"],
    "timers": [{ "command": "sync", "every": "5m" }]
  }
}
```

- **Bootstrap** runs the command on every fresh load of the plugin: app start, a reload after a config edit, enable and install.
  Commands run in the order you list them.
- **A timer** runs the command every `every`.
  The first run is one interval after the load, never together with bootstrap.
  After a run the next one is a full interval away, so a gap (a sleeping laptop, a phone in the background) gives one run, not a burst.
- The grammar is `<n>s`, `<n>m` or `<n>h` with `n` of at least 1. The interval is at least 60 seconds and at most 7 days.
- The command is an ordinary command: the handler gets `undefined` as `args`, runs under the same permissions and writes through the same turn as a palette run.
- **A background run is quiet.**
  It never shows a toast, and a failure goes to the log only. The TUI is the exception: it shows `notify` toasts and one failure toast per failing command.
  The screen refreshes only when the run changed something.
  One plugin failing does not stop the others.
- **Latency on desktop and mobile.** Bootstrap runs inline before the request that triggered the load, and timers share the single plugin thread.
  A slow fetch delays other plugin requests (toolbar, page view, op hooks) by up to the plugin's `timeoutMs`, so keep background commands fast.
- **Where it runs:** desktop and TUI always; mobile only while the app is in the foreground, with one catch-up run on return; `outl plugin run` ignores both.
  The TUI never runs them in Insert mode.
  See [Plugins → Capabilities per client](plugins.md#capabilities-per-client) and [RFC 0753](rfcs/0753-plugin-timers-and-bootstrap.md).

Make the command idempotent: it can run on a start, a timer and a click, and a client that lacks the capability runs it only on the click.

### Limits

Every turn of a plugin has a time budget: 15 s for `activate`, 120 s for a command, a timer run or a bootstrap, 30 s for a hook or a view.
The clock is read on every host call (`ctx.*`), between promise jobs and when the turn returns, and one turn may run at most 100,000 promise jobs.
A turn that returns after its deadline is stopped like one a host call cut short: nothing it wrote is applied, even when no host call came after the deadline.
A fetch is cut to the time the turn has left, and `ctx.storage` writes get a short grace (`STORAGE_GRACE`, a quarter of a second) past the deadline, so the closing save of a sync that spent its whole budget on the network is written whole instead of in part.
Time spent in `ctx.net.fetch` or `ctx.secrets.get` (the keychain can wait for you to answer a prompt) is time spent waiting, not working.

When a turn passes a limit it is discarded as a whole: no intent is applied, `ctx.storage` keeps what it had written, and the user sees one line, `Name (id): ... Limit turn-time=30 s. This run was discarded, nothing was written.`
A plugin that uses `ctx.writes` finds every write of that turn as `abandoned` with the same text.
A plugin that catches the error and keeps calling the host is stopped again by its next call.

Boa has no interrupt, so a stretch of pure JavaScript that makes no host call cannot be cut: a long `filter` inside a `some`, a regex that backtracks forever, a huge `repeat`.
Keep such loops short or do the work in pieces.
An endless loop is cut after about 20 million iterations, but when it comes after an `await` Boa does not tell the host, so that run counts as clean and what it wrote before is applied.
outl does not vendor Boa, so these stay uninterruptible for now: the host can only report a hang (as a crash on the record) and pause the plugin afterwards.
A plugin whose engine panics is switched off until outl restarts, and the other plugins keep running.
The values live in `crates/outl-plugins/src/limits.rs`.

On desktop and mobile one thread runs every plugin, so a call to a plugin can be held up, and the host tells two cases apart.
A plugin that is mid-turn and inside its budget is **busy**: a menu or a page view waits about 2 s behind it, a command the user ran about 5 s, and then the caller gets a message that names the running plugin.
That request is cancelled, so it never runs later.
A plugin whose current turn is past its budget plus `STUCK_SLACK` (10 s) is **stuck** (only a pure-CPU stretch can do that, see above): every call is answered at once with `Name (id) stopped responding`, and the plugin works again as soon as the turn ends.
Waiting in line behind a healthy plugin is never held against the one waiting.
A turn that ends late is stopped when it ends, so what it wrote is discarded, and a hang counts as one stop on top of the crash it was called.
The waits, the slack and the poll interval are `STUCK_SLACK`, `QUICK_WAIT`, `RUN_WAIT` and `WAIT_POLL` in `limits.rs`.

#### A plugin that keeps failing is paused

outl keeps a small record per device (never in the workspace, so a hang on your laptop does not pause the plugin on your phone) and counts two things.

- **Stops.**
  A turn that goes past its time budget is a stop, and so is one that ends in an endless loop or endless recursion.
  Three stops in a row of the same kind of turn (a command, a hook, a timer, a view, the bootstrap, `activate`) pause the plugin, and each stop message says where it stands: `Stopped 2 of 3 times in a row: after 3 it is paused.`
  A turn of that kind that ends cleanly starts the count over, and a command that works does not hide a hook that keeps being stopped.
- **Crashes.**
  A panic in the engine, a turn that hung past its budget plus 10 s, and a turn the app was in the middle of when it died each count as one crash.
  Two crashes of the same kind with no clean turn of that kind between them pause the plugin.
  On the launch after the first crash, outl says which plugin was running when the app ended.
  Quitting normally never counts, and neither does the mobile app going to the background: a turn the system froze there is marked suspended, and it counts only if it is still unfinished when the app comes back.

Waiting on the network is not misbehaving.
A fetch that fails or times out is never a stop.
When a turn is stopped and most of its time went into `ctx.net.fetch`, the run still ends and you are told it spent the time waiting on the network, but it does not count as a stop.
A plugin cannot hide behind the network for ever: each such run held the one plugin thread for a whole budget, so `SPARED_STOPS_TO_PAUSE` (10) of them in a row, with no clean turn of that kind between, pause it too.
A run that cannot finish inside the time limit is discarded every time, so a sync that needs longer than its budget on a slow link has to do its work in pieces.
A turn the mobile app was backgrounded through is never held against the plugin: the clock kept running while the process was frozen.

A paused plugin is not loaded and runs no command, hook, timer or bootstrap.
It stays in the plugin list with what happened and a **Resume** button (Settings, Plugins, on desktop and mobile).
In the terminal, run `outl plugin resume <id>`; `outl plugin list` shows which ones are paused.
The apps and the terminal keep separate records, so each client's messages tell you only the way that works there.
If Resume cannot reload the plugin because another plugin is running, the plugin stays paused and Resume is still there.
After a hang, Resume asks you to restart outl first, because the thread that hung is still running.
Installing a plugin again, or uninstalling it, forgets its stops, its crashes and its pause: a new version starts fresh.
The record lives in `plugin-health/<id>.json` under the app data dir (desktop and mobile) or `~/.config/outl` (TUI and CLI); the CLI reads and clears it but never counts turns.
A stopped run that changed nothing (a timer, a bootstrap run, a hook) reaches the desktop and mobile apps as a `plugin-notice` event and shows on the same toast as a command's reply.

### `permissions[]`

Declared here, approved by the user on install, frozen in the lockfile.
Every host call is gated against the approved set, so a permission you didn't request is a permission your code can't use.

```json
"permissions": ["read-page", "submit-op", "network:*.openai.com"]
```

Network must be scoped to a domain.
`network:api.openai.com` and `network:*.openai.com` are valid; a bare `network:*` is rejected at parse time.

### Permissions: what is enforced

| Permission | Enforced at run time |
|---|---|
| `write-page` | Yes. Every mutating call (`edit`, `create`, `createAfter`, `appendTree`, `move`, `toggleTodo`, `delete`, `setProp`, `page.create`, `template.instantiate`) is checked when the host applies it. A denied write is dropped, an error is recorded (``<id>: denied `write-page` for intent``) and the plugin keeps running. |
| `storage:local` | Yes. `ctx.storage.*` throws without it. |
| `secrets` | Yes. `ctx.secrets.get` throws without it. |
| `network:<domain>` | Yes, per request and per redirect hop. |
| `read-page` | **Only for `ctx.assets.readText`.** `query`, `get`, `page.list` and `template.list` read the snapshot whatever you declared. Declare it anyway: users read the list to decide, and enforcement may arrive. |
| `read-op-log` | **No.** `onOp` is gated by the `op-hook` capability. Declare both. |
| `submit-op` | **No.** Writes are checked against `write-page`. Declare both, as the examples do. |

An update that asks for more than the user approved must be re-approved (`PermissionSet::covers`), but there is no `outl plugin update` command yet, so today the path is remove and install again.

---

## `definePlugin`

The entry file exports a single `definePlugin(...)` call.
Metadata redundant with `plugin.json` stays in the manifest; the entry file is behavior only.

```ts
// src/index.ts
import { definePlugin, type PluginContext, type LogOp } from "@outl/plugin-sdk";

export default definePlugin({
  activate(ctx: PluginContext) {
    // 1) op-hook — runs on every applied op (local or from sync)
    ctx.ops.onOp((op: LogOp) => {
      if (op.kind === "Edit" && op.text?.startsWith("DONE ")) {
        ctx.log.info(`block ${op.node} completed`);
      }
    });

    // 2) command — fired by the "/" slash menu / palette (CLI: `plugin run`)
    ctx.commands.register("todo-archive-done", async () => {
      const cfg = ctx.config.get<{ archivePage: string }>();
      const done = await ctx.blocks.query({ todo: "DONE" });
      for (const b of done) {
        ctx.blocks.move(b.id, { toPage: cfg.archivePage });
      }
      ctx.ui.notify(`${done.length} blocks archived`);
    });
  },

  // optional, typed in the SDK, never called by the host today
  deactivate() {},
});
```

`activate(ctx)` runs once when the plugin loads.
`deactivate()` is optional and typed in the SDK, but the host never calls it today: disabling or removing a plugin just stops loading it.
Do not rely on it for cleanup.

The SDK types every read as a `Promise` (`await ctx.blocks.query(...)`), and the runtime answers synchronously, so `await` is free and keeps `tsc` happy.
Page slugs are kebab-case with no `/` or `.`: `archive`, not `notes/archive`.
A bad slug is an error on the turn (`invalid page slug`), not an exception in your code.

Mutation never happens in JS.
`ctx.blocks.move` becomes a host call → `outl-actions::block::*` → `Workspace::apply` → an op log entry stamped `plugin:<id>@<device>`.
You think in blocks and ops; the host owns the CRDT and the `.md`.

Hooks and command handlers run under a re-entrancy guard (the host tracks how far into the op log it has dispatched), so a plugin that triggers ops that trigger the plugin again can't spin into an infinite loop.
There is no ambient I/O — only what a permission grants.

---

## Host API — `PluginContext`

**This table is the canonical owner of the runtime host-API surface.**
The [architecture](plugin-architecture.md) and [tutorial](plugin-tutorial.md) link here rather than restating it.
Every namespace is gated by the permission in the right-hand column.
The typed signatures live in `@outl/plugin-sdk`; the runtime ships the subset below (the SDK types reads/writes as `Promise`, but the runtime resolves them synchronously within the turn — see the [describe → apply note](#api-changelog)).

| Namespace | Functions (what runs today) | Permission |
|---|---|---|
| `ctx.ops` | `onOp(cb: (op: LogOp) => void)` | `read-op-log` |
| `ctx.blocks` | `query({ page?, todo?, textContains? }) → Block[]` (all fields optional and ANDed, `{}` matches every block; `textContains` ignores case and needs every word, in any order, and an empty string matches every block), `get(id) → Block \| null`, `edit(id, text)`, `create(parentId, text)`, `createAfter(afterId, text)`, `appendTree(parentId, tree)`, `move(id, { toPage } \| { toParent })`, `toggleTodo(id)`, `delete(id)`, `setProp(id, key, value \| null)` (1.1) | `write-page` for the writes (`read-page` is declared for reads but not enforced, see [above](#permissions-what-is-enforced)) |
| `ctx.page` | `list() → { slug, title, kind, props? }[]` (`kind` is `"page"` or `"journal"`), `create(slug)` (idempotent), `appendTree(slug, tree)`, `setProp(slug, key, value \| null)` (1.1), `today() → slug` (1.1) | `write-page` for `create`, `appendTree` and `setProp` |
| `ctx.template` | `list() → { name, slug, params? }[]`, `instantiate(name, blockId)` — stamp a structural template under a block (see [Templates](templates.md)) | `write-page` for `instantiate` |
| `ctx.commands` | `register(id, handler)`; the handler gets `(args?)`, see [Command arguments](#command-arguments-api-11) | — (declared in `contributes.commands`) |
| `ctx.config` | `get<T>() → T` | — |
| `ctx.content` | `register(lang, fn)` — `fn(body) → { kind: "text" \| "rich", content } \| null` renders a fenced block of language `lang` (e.g. ` ```query `) | capability `content-transformer:text` / `:rich` |
| `ctx.storage` | `get(k) → v \| null`, `set(k, v)`, `delete(k)` — per-plugin KV at `<workspace>/.outl/plugins/<id>/storage.json`, local-only (never converges) | `storage:local` |
| `ctx.secrets` | `get(k) → string \| null` — read the plugin's own secret from the **OS keychain** (namespaced `outl-plugin:<id>`, never on disk in the workspace). Set out-of-band by the user; the plugin only reads | `secrets` |
| `ctx.net` | `fetch(url, { method?, headers?, body?, timeoutMs?, encoding? }) → { ok, status, headers, text(), json() }` (or `{ ok: false, error }` on a denied domain — it returns, it doesn't throw); **blocking** on the plugin thread | `network:<domain>` |
| `ctx.views` | `register(pageType, fn)` — `fn(page) → { kind: "rich", html } \| { kind: "text", content } \| null` renders every page whose `type::` is `pageType` (1.1) | capability `page-view` |
| `ctx.capture` | `onReadLater(cb)` — `cb(event)` receives a link the host already fetched and cleaned (1.1) | capability `capture:read-later` |
| `ctx.assets` | `readText(path) → string \| null`: the text of a read-later article, synchronous, see [Reading an asset](#reading-an-asset-api-11) (1.1) | `read-page` |
| `ctx.writes` | `tag(label \| null)`, `rejected() → RejectedWrite[]`, `ack(upToSeq)`: which writes the host did not land, see [Rejected writes](#rejected-writes-api-12) (1.2). Absent on a host older than 1.2 | — |
| `ctx.sync` | `register({ push(opsJsonl), pull() → jsonl \| null })` — register a sync transport (core live; client polling is roadmap) | capability `sync-transport` |
| `ctx.log` | `info(m)` / `warn(m)` / `error(m)` | — |
| `ctx.ui` | `notify(m)` | — |
| `ctx.ui` | `render(html)` — run author-written HTML/JS in a sandboxed iframe overlay (GUI only; at most 3 overlays are open at once, see [The bridge](#the-bridge)) | capability `ui-render` |

`Block` is `{ id, text, parent, todo?, page, props? }` — `text` has the task prefix stripped, `todo` is `"TODO" \| "DOING" \| "DONE"` or absent, and `parent` is the parent block id or `null` for a top-level child of the page (use it to reconstruct hierarchy from a `query`).
Branch on the state you care about and treat the rest as unfinished, rather than assuming `todo !== "DONE"` means `"TODO"`: a plugin written against two states counts every started block as neither.

`TreeNode` (what `appendTree` takes) is `{ text, props?, children? }`, recursive; `props` is described under [Properties](#properties-api-11).
`LogOp` (what `onOp` receives) is `{ kind, node, text?, todo? }`, where `kind` is one of `"Create" | "Move" | "Edit" | "SetProp" | "SetCollapsed"`; `text` and `todo` are present only on `"Edit"`.
The runtime does **not** send an `actor` field, and the SDK's `LogOp` type lists other `kind` strings and extra fields (`parent`, `target`, `actor`).
Trust this paragraph over the type: branch on `kind === "Edit"`, and do not rely on `op.actor`.
You do not need an actor check to avoid loops, your own writes never reach your own hook.

A few load-bearing notes:

- **`ctx.ops.onOp`** receives a `LogOp` that has **already been applied** — local edits and ops arriving from sync alike.
  Use it to react, not to gate; you can't veto an op.
  Your own writes never re-fire your hook (the host remembers which ops are yours and skips them).
- **`ctx.blocks` writes need `write-page`**, and every mutating call (`edit`/`create`/`createAfter`/`appendTree`/`move`/`toggleTodo`/`delete`) is checked.
  A plugin granted only `read-page` can read but every write is dropped with a recorded error, never a crash.
  Reads are not checked today (see [Permissions: what is enforced](#permissions-what-is-enforced)).
- **`toggleTodo(id)` cycles one step**: no state, `TODO`, `DOING`, `DONE`, no state.
  **`delete(id)` moves the block to the trash**, it is not a physical delete, so the user can restore it.
  **`edit(id, text)` replaces the whole text**: include the `TODO ` / `DONE ` prefix if the block should keep its state.
- **Reads are a turn snapshot, writes are deferred.**
  `query`/`get` read the workspace as it was at the start of the turn; a write you emit is *not* visible to a later read in the same handler — it lands on the next turn.
  This is the describe → apply model ([architecture](plugin-architecture.md#execution-model-describe--apply)).
- **The user can edit while your handler runs, and a stale write is skipped.**
  A handler that waits on `ctx.net.fetch` can take seconds, and the app does not freeze meanwhile.
  If the user changed a block you wrote to (its text for `edit`, its state for `toggleTodo`, its parent for `move`, the key for `setProp`, a block with different children for `delete`) between your read and the apply, that one write is **skipped**, not merged, and the run's errors say so.
  The rest of your writes still land.
  Your handler cannot see which writes were skipped in the same turn, so do not assume a write you emitted landed. From API 1.2 it learns on its next turn through `ctx.writes`: a plugin that keeps its own record of what it wrote (a sync state) tags its writes, reads `ctx.writes.rejected()` and restores what it assumed. Do not guess by comparing live blocks with your saved state: a block that shows the old value was either skipped or edited back by the user. See [Rejected writes](#rejected-writes-api-12).
  See [The user can edit during a run](plugin-architecture.md#the-user-can-edit-during-a-run).
- **`ctx.page.appendTree(slug, tree)` / `ctx.blocks.appendTree(parentId, tree)`** build a whole nested `TreeNode[]` in one turn.
  This is the escape hatch for the describe→apply limitation above: `create` needs a parent id, but a plugin can't obtain the id of a block (or a fresh page's first block) it just created this turn.
  `appendTree` sidesteps it — the host threads the new ids through internally as it applies, so you can **seed a brand-new page in a single run** (`page.appendTree` creates the page if missing) instead of running the command twice.
- **`ctx.config.get<T>()`** returns the plugin's config from the lockfile's `config` field as-is.
  Schema *validation* of that config (against `configSchema`) is not enforced yet, so treat `T` as a shape you trust, not one the host guarantees.
- **`ctx.commands.register`** wires a handler to a `contributes.commands[].id`, surfaced in the slash menu / palette / mobile sheet, or run headless via `outl plugin run <id> <command>`.
- **`ctx.content.register(lang, fn)`** registers a transformer for a fenced block language: `fn(body)` returns `{ kind: "text" | "rich", content }` or `null` to decline.
  `text` renders on every read surface (inline in the TUI); `rich` is HTML in a sandboxed iframe inline in the block and runs on the GUI clients only — the TUI/CLI drop a `rich` descriptor.
  Also list the language under `contributes.transformers` in `plugin.json`: clients ask the manifest which plugin owns a fence before they run any JS.
  A throw inside `fn` is swallowed and the fence renders as plain source, so log inside your own `try` while you debug.
  A query engine plugs in here by registering for the `query` language.
- **`ctx.storage.{get,set,delete}`** is per-plugin key/value persisted at `<workspace>/.outl/plugins/<id>/storage.json`.
  It's **local-only and deliberately outside the op log** — it does not converge between devices.
  Without `storage:local` the call throws a clear error.
- **`ctx.secrets.get(key)`** reads the plugin's own secret from the **OS keychain** — never from the workspace on disk, so a token is not synced or committed with your notes.
  Secrets are namespaced by plugin id (`outl-plugin:<id>`), so a plugin can only read its own; without the `secrets` permission the call throws.
  The plugin **only reads** — the value is set out-of-band by the user via `outl plugin secret set <id> <key>` or a client's plugin settings, and `get` returns `null` until then (prompt the user to configure it).
  Mark the field in your `config.schema.json` with `"x-outl-secret": true` so the settings form routes it to the keychain instead of the lockfile.
- **`ctx.net.fetch(url, opts)`** is **blocking** on the plugin thread (on the TUI it blocks the UI for the duration of the request, bounded by `timeoutMs`).
  A domain the manifest didn't grant **returns `{ ok: false, error }`** rather than throwing.
  `network:<domain>` gates it; a bare `network:*` is rejected at parse time (use `domain` or `*.domain`).
  These limits apply to the whole exchange, not just the URL you typed, and each one **returns** the refusal instead of throwing:
  - **`timeoutMs` is capped at 60s** and covers every redirect hop together, not each one.
    Ask for more and you get 60s; ask for nothing and you get 10s.
    The plugin thread is shared by every plugin feature in the app, so an unbounded wait is not a slow fetch — it is the whole plugin surface, until the process restarts.
  - **The response body is capped at 8 MiB**, measured on the raw bytes.
    A bigger body returns `{ ok: false, error }`.
  - **Only `http` and `https`.** `ftp://`, `ws://` and friends carry a host your grant may well cover, and are refused anyway.
  - **Every redirect hop is re-checked** against your grants, and an `https → http` downgrade is refused outright.
  - **`encoding: "base64"` is how you read a *binary* body**, and the only way.
    A response crosses into JS inside a JSON string, so bytes that are not valid UTF-8 cannot survive the default text read.
    It replaces each one with U+FFFD, irreversibly, which silently corrupts a cipher text, an image or a compressed stream rather than failing.
    With it, `text()` returns the base64 and your plugin decodes it.
    The size cap is measured on the raw bytes **before** encoding, so asking for base64 does not let a bigger body through.
    Holding it does cost a third more, since base64 of N bytes is 4N/3 characters.
  - **Your `headers` stop at an origin change.** A redirect to a different host, port or scheme is followed *without* them, so a token in `X-Api-Key` never lands on a host that merely happens to be inside a wildcard grant (`*.s3.amazonaws.com`, `*.github.io`).
    If your API needs the header after a cross-origin redirect, follow the redirect yourself with a second `fetch`.
- **`ctx.sync.register({ push, pull })`** registers a sync transport: the host serializes local ops into `push(opsJsonl)` and applies whatever `pull()` returns through `Workspace::apply`.
  The core path is live and convergence is tested; what's missing is a client that calls `push`/`pull` on a timer — see [Roadmap](#roadmap-not-yet-available).

### Properties (API 1.1)

A property is a `key:: value` line in the user's `.md`, and the same value in the op log (`Op::SetProp`).
Plugins read them from the snapshot and write them with `setProp`.

- **Reading.**
  `Block.props` and `Page.props` are `Record<string, string>` maps, omitted when the node has none, so a graph with few properties costs nothing extra.
  Keys keep the case they were written with: compare them case-insensitively, as the `.md` dialect does.
  Structured (list) values and the reserved keys below are left out.
- **Writing.**
  `ctx.page.setProp(slug, key, value)` and `ctx.blocks.setProp(id, key, value)` set one property, and `value` `null` clears it.
  Like every write it is buffered and applied after your handler returns, so a read in the same turn does not see it, and it needs `write-page`.
  A write on a page that does not exist yet needs `ctx.page.create(slug)` (or `appendTree`) earlier in the same turn: intents apply in order.
- **A key is `[A-Za-z0-9_-]+` and a value is one line.**
  An empty key, a key with any other character (`.`, `/`, `:`, whitespace, a non-ASCII letter), and a value with a newline are refused with a recorded error, because they would start a second line in the `.md` or parse as something other than the key you wrote.
  Reading is not restricted: a property a user wrote as `my.key:: x` still shows up in `props`, you just cannot write that key back.
- **Reserved keys are refused, and never shown.**
  outl keeps these for itself: `page-slug`, `page-kind`, `page-source`, `page-frontmatter`, every `outl-backlinks-*` and `outl-section-fold-*` key, `from-template` and `source-hash`.
  Writing or clearing one is a recorded error (``property key `x` is reserved by outl``), compared case-insensitively.
- **A block target must be a block.**
  A page node is not addressable through `ctx.blocks.setProp`: use `ctx.page.setProp`.
- **A tree node can carry its properties.**
  `appendTree` takes `{ text, props?, children? }`, where `props` is a `Record<string, string>` written onto the node it creates, so a block and its properties land in one turn.
  This is how a plugin creates a block it cannot address yet, because it cannot read the id of a block it created this turn.
  It needs `write-page`, like every other `appendTree`, and the same key and value rules as `setProp` apply.
  The **whole tree is validated before anything is written**: one reserved key, one bad key or one value with a newline anywhere in it refuses the entire call with a recorded error, and no block of the tree is created.

`ctx.page.today()` returns today's journal slug (`YYYY-MM-DD`) in the calendar timezone the user configured, from the same owner the clients use for "today".
It is computed once per snapshot, so it is a plain string and not a read.
The journal page itself exists once a client has opened it; `appendTree` on a slug with no page creates a regular page.

### Page views (API 1.1)

A page view replaces the outline of a page with the plugin's own document.
Three things connect it: the capability `page-view`, a `contributes.pageViews` entry, and a `ctx.views.register` call with the same `pageType`.
A page opens as your view when its `type::` property equals `pageType`, compared case-insensitively.

```ts
ctx.views.register("demo-card", (page) => {
  if (page.props?.view === "text") return { kind: "text", content: `# ${page.title}` };
  return { kind: "rich", html: "<button id=b>Bump</button>…" };
});
```

- **What the function gets.**
  `{ slug, title, kind, props?, blocks }`: the page and every block under it, each with `parent` and `props?`.
  The page argument is that page's subtree only.
  It also carries `form`, `"rich"` on the GUI clients and `"text"` on the TUI and `outl plugin view`, when the host provides it, so a view can return the kind the client draws instead of guessing from a property.
  `form` is absent when the host does not say, and a view should treat that as "unknown" and return what it returned before.
  The host also builds the workspace read model, so `ctx.page` and `ctx.blocks` reads inside the function work, but only for a page whose `type::` a plugin declared: one `O(blocks)` pass per view render and per bridge re-render, never per page open.
- **What it returns.**
  `{ kind: "rich", html }` runs in a persistent sandboxed iframe on desktop and mobile.
  `{ kind: "text", content }` is plain text every client can show, and it is all the TUI draws.
  `null` declines, and the client shows the normal outline.
  The function is pure: return the descriptor and do not mutate.
- **One return, one kind.**
  A function cannot return both forms.
  To serve every client, return `text` when the page asks for it (the demo keys off a `view:: text` property) or when your own logic says so, and `rich` otherwise.
- **Ordinary pages stay ordinary.**
  A page whose type no plugin declared, or a client without `page-view`, shows the outline.
  The user can always flip between the view and the outline.

#### The bridge

A rich view is an iframe with `sandbox="allow-scripts"` and **no** `allow-same-origin`, so it has no access to the app or the workspace.
The client also puts a Content-Security-Policy meta first in your document: `default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:; form-action 'none'; base-uri 'none'`.
Inline script, inline style and `data:` images work; `fetch`, XHR, WebSocket and anything loaded from a URL (scripts, stylesheets, fonts, images) do not, so ship a self-contained document.
If the document navigates away (a `location` assignment, a meta refresh, a link, a `location.reload()`), the client puts the original view back once.
If it does it again, the client replaces the view with a short notice.
CSP cannot block `RTCPeerConnection`, so do not put anything in the document you would not show a site you link to.

Plugin overlays (`ctx.ui.render`) and rich fences (`content-transformer:rich`) carry the same policy.
A script, image, font or `fetch` from a remote host inside an overlay or a rich fence stops working: that was a way around the `network:` permission, because the request never went through `ctx.net`.
Inline them or fetch the data in the plugin with `ctx.net.fetch` and pass it into the document.
At most 3 overlays are open at once; opening a fourth closes the oldest.
It asks the host to do something by posting one message to its parent:

```js
parent.postMessage({ type: "outl:command", command: "bump", args: { page: "my-card" } }, "*");
```

The host runs the plugin's command handler with `args`, applies its writes, and re-renders the view, so the document you return next reflects the new state.

| Rule | What happens otherwise |
|---|---|
| The message comes from **that iframe's window** | Dropped. Another window, or a frame that is not mounted, cannot reach the plugin. |
| `type` is exactly `"outl:command"` | Dropped. |
| `command` is one the manifest declares in `contributes.commands` | Dropped, and the backend refuses it again. |
| `args` is a JSON object (or absent, meaning `{}`) | Dropped. An array, a string or `null` is refused. |
| `args` is at most **16 KiB** of JSON | Dropped. |
| The plugin holds `page-view` on this client | Refused. |
| No more than **20** accepted messages per second per frame | The rest are dropped until the window moves on. Only accepted messages count. |

The client drops a bad message before it spends an IPC round trip.
`PluginHost::run_bridge_command` then re-checks the capability, the command and the args, so a client cannot widen what a view may ask for.
Treat `args` as untrusted input in your handler: validate it the way you would a request body.

#### Command arguments (API 1.1)

```ts
ctx.commands.register("bump", async (args) => {
  const page = typeof args?.page === "string" ? args.page : undefined;
  // …
});
```

`args` is `undefined` when the command comes from the palette, the slash menu, a keybinding, a toolbar button or `outl plugin run`, and the object the view posted when it comes from the bridge.
A handler that declares no parameter is unchanged.
Declare the command in `contributes.commands` even if only the view calls it: that list is what the bridge checks.

### Read-later hook (API 1.1)

The user saves a link to read later (`outl capture --read <url>`, or the capture inbox record `kind: read-later`, see [mobile capture](mobile-capture.md#the-capture-file-format)).
When a plugin with `capture:read-later` has registered a hook, a client hands the link to the **host** first.
The host fetches the page, extracts the article, stores the cleaned Markdown as a content-addressed asset (`assets/<sha256>.md`), and calls your hook with the result.

```ts
ctx.capture.onReadLater(async (ev) => {
  // ev: { captureId, url, title?, byline?, siteName?, excerpt?, wordCount?,
  //       assetPath?, capturedAtMs, journal, error? }
});
```

| Field | Meaning |
|---|---|
| `captureId` | Stable id of the capture (the inbox file's ULID). |
| `url` | The URL the user captured. |
| `title`, `byline`, `siteName`, `excerpt` | Article metadata, each present only when the page had it. |
| `wordCount` | Words in the extracted text. |
| `assetPath` | Workspace-relative path of the cleaned Markdown, `assets/<sha256>.md`. |
| `capturedAtMs` | When the capture was made, milliseconds since the epoch. |
| `journal` | Slug of the journal page of the capture day. |
| `error` | Why the fetch or the extraction failed. |

- **A failure is an event, not a lost capture.**
  When the fetch or the extraction fails, `error` is set, `url` is still the captured one, and the article fields are absent.
  Decide what a failed link is worth: the demo still files the page, with an `error::` property.
- **Delivery is at-least-once.**
  If the host applies your writes and then fails to delete the capture file, the next drain delivers the **same** `captureId`.
  Dedupe on it: look for a page or block you already wrote for that id and do nothing if it exists.
  The demo stores `capture-id::` on the page it creates and checks it first.
- **A hook that took nothing falls back to the plain line.**
  If your hook throws or rejects, the host drops the writes of that turn and lands the captured link as an ordinary journal line, so the capture is never lost and never half applied.
  The same happens when the hook wrote nothing, or when a write was denied (no `write-page`) or failed: the host counts a capture as taken only when every write applied and at least one did.
  A replay your hook dedupes away therefore also lands the line, which costs a line and never the link.
  Without a registered hook (or without the capability on that client) the link lands as that line too.
- **A delivery that keeps failing becomes the line after three tries.**
  If the host cannot deliver (the plugin thread is gone, the hook cannot be called), the capture stays in the inbox and the next drain tries again, up to three attempts counted per capture file, across restarts.
  After the third the host lands the captured link as a journal line.
  If your hook applied some writes and others were refused, the verdict is the plain line too, and the writes that applied stay in the workspace and in the `.md`.
  When the line lands and nothing references the stored article, the host deletes the `assets/<sha256>.md` it created.
- **You never choose the URL and never touch the network.**
  `capture:read-later` grants no network access, `network:*` stays rejected, and `ctx.net` is unchanged.
  The host fetches only a URL the user captured and refuses private, loopback, link-local, CGNAT and other non-public addresses and an `https` to `http` downgrade; the rules are in [Plugins → What read-later fetches](plugins.md#what-read-later-fetches).
- **The article is a file, not blocks.**
  Link to `assetPath` from a block (`[Saved article](assets/….md)`) instead of copying the text into the op log.
  The reason is [RFC 0723](rfcs/0723-plugin-api-1-1.md).

### Reading an asset (API 1.1)

A read-later capture leaves the cleaned article in `assets/<sha256>.md`, and a plugin that lists those articles needs their text.
`ctx.assets.readText(path)` returns it:

```ts
const text = ctx.assets.readText("assets/3267372d4bf2ef40480c36fd87bca48c1dab8ed9aeb0ce2d09efc1283711bbc9.md");
if (text === null) {
  // the file is not on this device yet
}
```

It is the one door from a path a plugin typed to a file on disk, so it is narrow on purpose.

It exists only on a host from the same release as the rest of API 1.1: on an older one `ctx.assets` has no `readText`.
Check `typeof ctx.assets?.readText === "function"` before calling it, and tell the user to update outl when it is missing.
The host's size and UTF-8 refusals say `-byte limit` and `not valid UTF-8`, which lets a plugin tell "this file cannot be shown" from "this file is not synced yet" (`null`).

| Rule | What happens otherwise |
|---|---|
| The permission `read-page` is granted | Throws. |
| `path` is workspace-relative and is exactly `assets/` + 64 lowercase hex digits + `.md` | Throws. A `..`, an absolute path, another extension, another folder or an upper-case digit is refused. |
| Neither the `assets` directory nor the file is a symlink, and the file's real path is still under `assets` | Throws. A link planted by a synced peer would otherwise turn "a file under assets" into any file the user can read. |
| The file is opened without following a symlink, and what was opened is a regular file | Throws. A link swapped in after the check is refused at `open`, and a FIFO, a socket or a directory is refused from the open handle. |
| The file is at most **2 MiB**, checked on the open handle and again while reading | Throws. |
| The bytes are UTF-8 | Throws. |
| The file exists | Returns `null`. This is not a failure: a peer has not synced the article yet, so show that. |

- **It is synchronous**, like every read, and an `await` is free.
  It reads the disk, not the turn snapshot, so a file stored this turn is visible.
- **It reads text, never writes.**
  There is no `ctx.assets.write`: the host stores an article through the read-later capture, and a plugin links to it with `asset::`.
- **The host owns the check.**
  `outl_actions::asset::read_read_later_asset_text` applies the shape, the symlink and the size rules, and `outl-plugins/src/assets.rs` gates it on `read-page`, so a client adds no rule of its own.
  It needs the workspace root, which the loader derives from the plugins directory, so a host that was never told where the workspace is refuses the call the same way a missing `read-page` does.
- **A saved article is data from a web page.**
  Escape it before it reaches a view, and never put it in a property: a property is one line.

### Rejected writes (API 1.2)

Your code runs while the user keeps typing, and your writes are applied after the handler returns.
The host skips a write whose target the user changed meanwhile (see the [describe → apply note](#api-changelog)), and you cannot see that in the same turn.
If you saved "this landed" in `ctx.storage`, you are now wrong, and re-reading the block does not tell you why: a block that shows the old value was either skipped or edited back by the user.
Only the host knows, so it keeps a ledger and you ask it on a later turn.

```ts
export default definePlugin({
  activate(ctx) {
    ctx.commands.register("sync", async () => {
      const last = ctx.storage.get("lastRun") as { id: string } | null;
      const seen = ctx.writes?.rejected() ?? [];
      for (const w of seen.filter((w) => w.tag === last?.id)) {
        // w.kind, w.block / w.page / w.key, w.reason: restore what you assumed landed
      }
      if (seen.length) ctx.writes?.ack(seen[seen.length - 1].seq);

      const runId = String(Date.now());
      ctx.writes?.tag(runId); // every write below carries runId
      ctx.blocks.edit(id, text);
      ctx.storage.set("lastRun", { id: runId });
    });
  },
});
```

- `ctx.writes.tag(label)` stamps the writes the turn makes after the call. `null` clears it. The tag resets at the start of every turn, so set it again each turn. It is cut to 256 characters.
- `ctx.writes.rejected()` lists the entries, oldest first, as of the start of the turn. Calling it twice in one turn gives the same list, and the host copies the ledger into your code once per turn, however often you call it.
- `ctx.writes.ack(upToSeq)` forgets every entry with `seq <= upToSeq`. A value that is not a number of at least 1 (`NaN`, negative, zero, a string such as `'7'`, an array) is ignored. It takes effect when the turn is applied, and never past the newest entry the turn could see, so it cannot remove an entry the same turn's writes earned.

An entry is `{ seq, tag, kind, block?, page?, key?, reason, message }`:

| Field | Meaning |
|---|---|
| `seq` | Grows with every entry and is never reused, even after the ledger is emptied. |
| `tag` | The tag in force when the write was made, or `null`. |
| `kind` | The write: `edit-text`, `create-under`, `create-after`, `move`, `toggle-todo`, `delete`, `ensure-page`, `instantiate-template`, `append-tree` or `set-prop`. The one exception is `"unknown"`, below. |
| `block`, `page`, `key` | What the write addressed: the block id (the parent for a create, the target of an `append-tree` under a block), the page slug (`ensure-page`, `append-tree` to a page, `set-prop` on a page) and the property key (`set-prop`). Absent when the write did not have one. |
| `reason` | `stale` (the user changed the target while you ran), `denied` (your approved permissions did not cover it), `failed` (the action returned an error, or the write was malformed: an `append-tree` can fail partway, so its tree may be partly there), `abandoned` or `overflow`. |
| `message` | Text for a log. Do not parse it. |

- **`abandoned`:** when the user opens another workspace while you run, the host drops every write of the run (it keeps your `ctx.storage` writes, since your code already ran).
  Each write of an opted-in turn comes back as `abandoned`.
- **`overflow`:** the host keeps at most 10000 entries per plugin.
  Past that it drops the oldest and keeps one `overflow` entry in their place, with `kind: "unknown"` and the highest dropped `seq`.
  Treat every write of an earlier run as rejected.
  `"unknown"` is also the `kind` of a malformed write whose `op` is none of the ten names, which only a plugin calling the bridge by hand can produce.

What the ledger does not cover:

- **It is opt in, per turn.** A turn records only if you called a `ctx.writes` method in that same turn. A plugin that never does gets no file and behaves exactly as before.
- **A turn that throws drops all its writes, records nothing and acks nothing.** The writes of a turn that returned are the ones that get an answer. In a read-later capture, if a later plugin's handler throws, the writes of the earlier plugins that opted in are dropped with it and come back to them as `abandoned`.
- **A failure to save the whole batch** (the disk is full, say) is a line in the run's `errors` and nothing else. No entry is made for it.
- **An `ack` in a page view or a content transformer is ignored**: they have no apply step.
- **A hook sweep** runs your `onOp` once per op. Each call is its own turn for `tag`, opt-in and `ack`, and the entries of the sweep are appended together when it is applied.

The ledger lives in `<workspace>/.outl/plugins/<id>/writes.json`, next to `storage.json`, local to the device, and needs no permission.
The host appends the entries first, then saves your `ctx.storage`, then applies the ack, so a crash in between gives you a report twice, never loses one.
Handle a report you have already handled.
A file whose content is corrupt is moved aside to `writes.json.bad`, logged and treated as empty, and its `seq` restarts far above any earlier one, so an `ack` you remembered from before cannot remove a new entry. A file the host fails to read (a transient I/O error) is never written over: new entries wait in memory until it reads again.

A plugin is not trusted here either: a huge tag, an `ack(NaN)`, a negative or absurd number, or thousands of calls only ever cost that plugin its own reports.

### Secrets — the full flow

A secret (an API token, a webhook key) should never live in the lockfile or the
synced workspace. `ctx.secrets` keeps it in the OS keychain; the plugin only
reads it. Four steps wire it end to end.

**1. Request the permission** in `plugin.json`:

```json
"permissions": ["network:api.ouraring.com", "secrets"]
```

**2. Mark the field as a secret** in `config.schema.json` with the
`x-outl-secret` extension, so a client's plugin settings routes it to the
keychain instead of the plaintext config:

```json
{
  "type": "object",
  "properties": {
    "token": {
      "type": "string",
      "title": "API token",
      "x-outl-secret": true
    }
  }
}
```

**3. The user stores the value** out-of-band — it never passes through the
plugin. From the CLI (hidden prompt), or a client's plugin-settings form:

```sh
outl plugin secret set run.avelino.ouraring token
# Value for run.avelino.ouraring/token: ••••••••
```

**4. The plugin reads it** at run time and uses it — e.g. as a bearer token on a
gated `ctx.net.fetch`. `get` returns `null` until the user sets it, so guard for
that and tell them how:

```ts
export default definePlugin({
  activate(ctx) {
    ctx.commands.register("oura-sync", async () => {
      const token = await ctx.secrets.get("token");
      if (!token) {
        ctx.ui.notify(
          "No Oura token. Run: outl plugin secret set run.avelino.ouraring token",
        );
        return;
      }

      const r = await ctx.net.fetch("https://api.ouraring.com/v2/usercollection/daily_sleep", {
        headers: { Authorization: `Bearer ${token}` },
        timeoutMs: 10_000,
      });
      if (!r.ok) {
        ctx.ui.notify(`Oura request failed (HTTP ${r.status})`);
        return;
      }
      // …write the data to pages…
    });
  },
});
```

The token stays in the keychain the whole time — it is in memory only for the
duration of the turn, never written to the workspace, never synced, never in the
op log. A plugin without the `secrets` permission throws on `ctx.secrets.get`,
and each plugin is namespaced (`outl-plugin:<id>`), so it can only read its own.

### Roadmap (not yet available)

These are typed in `@outl/plugin-sdk` and/or enumerated in the manifest schema so the contract is forward-stable, but the runtime does **not** drive them end to end yet.

| Surface | State today | Notes |
|---|---|---|
| `sync-transport` client polling | **Core live, no client driver** | `ctx.sync.register` works and convergence is tested, but no client calls `push`/`pull` on a timer yet. |
| `ctx.page.open(slug)` | **Throws** | Typed in the SDK. The runtime defines it and it throws `ctx.page.open is not available yet in this outl version (roadmap)`. A plugin cannot read the cursor or the open page either: it addresses blocks by id from `query`. (`ctx.page.today()` answers since API 1.1.) A page view cannot open a page either, because there is no `ctx.page.open` and no `outl:open` bridge message: a navigation message needs a verdict from each client, and the desktop and mobile mounts would need an `onOpenPage` they do not have today. The [Reader](plugin-examples/reader.md) shows each article's title and says to open it from the sidebar or search. |
| `{{query}}` inline | **Parser defers it** | A fenced ` ```query ` block works natively (auto-run, embeds). Plugins can call `outl.query({ … })` for structured results. Inline `{{query}}` needs a new parser token the project defers. |

`github:` install and `outl plugin init` ship today (see [Plugins → Install](plugins.md#install)).
The remaining tooling roadmap (`outl plugin update`, `.outlpkg` pack, dev hot-reload, a dev console, and discovery / marketplace / signing in the clients) is tracked in [Plugins](plugins.md). A config-editing surface now ships on every client: `outl plugin config` / `outl plugin secret` on the CLI, and a settings form per installed plugin in the desktop / mobile plugin browser and the TUI `plugin-settings` overlay.

---

## Versioning

There are **two independent semver axes**, and keeping them separate is what lets the plugin API stay stable while the binary moves fast.

- **`api`** — the plugin's required range against the **plugin API surface** (the host API + capabilities described here), e.g. `^1.0`.
  The host implements API `1.2.0` (`HOST_API_VERSION`).
  `api` must parse as a semver range, and the matcher (`is_api_compatible`) is tested.
  **The loader does not call it yet**: a plugin that asks for `^2.0` still loads on today's host, and a plugin that asks for `^1.1` is not refused on a 1.0 host either, where `ctx.views` and `ctx.capture` do not exist and its `activate` throws.
  **Marketplace install does call it**, and also refuses a manifest with a capability this host does not know, with "`<Name>` needs a newer outl (…)" and nothing staged.
  The registry's optional `api` field is checked the same way before the tap.
  Pin your range honestly anyway, because the gate is the contract and the day it is wired, plugins that lied stop loading.
- **`engines.outl`** — the minimum **binary** version, e.g. `>=0.8.0`.
  It parses and is recorded, and it is not checked at load either.
  This tracks the fast-moving binary; `api` tracks the slow, long-lived contract.

A plugin built against API 1.0 keeps working on every host that still implements API 1.x, regardless of how many binary releases ship in between.
A plugin that uses an addition (a 1.1 view, or 1.2 `ctx.writes`, say) declares `"api": "^1.1"` or `"^1.2"`, which is what tells a reader of the manifest it needs a host at least that new.

### Changelog discipline

The [API changelog](#api-changelog) at the top of this page is the contract.
When the host adds a namespace, capability, or permission, it gets a new entry there before it ships, and anything not yet listed is not part of the stable surface.
Treat each entry as a promise: things in API 1.0 don't break under API 1.x.

---

## See also

- [Plugin tutorial](plugin-tutorial.md) — build the TODO-archiver end to end.
- [Plugin architecture](plugin-architecture.md) — describe → apply, the host, permission gating, the lifecycle.
- [Plugins](plugins.md) — installing, permissions, distribution, the lockfile.
- [`plugin-v1.json`](schemas/plugin-v1.json) — the manifest JSON Schema.
- [CLI](cli.md) — the `outl plugin` subcommands.

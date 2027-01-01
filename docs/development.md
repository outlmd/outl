# Development guide

The engineer-facing onramp.
This page is about **how you hack on outl** — clone, build, test, debug.

If you're looking for **what reviewers measure your PR against**, that's [Contributing & code review](contributing.md).
The two pages are deliberately split: this one is workflow, that one is policy.
Read this first; read that before opening a PR.

What happens *after* you push — every workflow, the nightly beta gate, the release pipeline and what each package manager points at — is [CI and release](ci-and-release.md).

If anything here is wrong or out of date, that's a bug — open an issue or fix it in the same PR that drifted the behavior.

---

## 1. Quick start

```bash
git clone https://github.com/outlmd/outl.git
cd outl
cargo build --workspace
cargo test --workspace
```

You need Rust **1.99+**.
`rust-toolchain.toml` pins the exact version, so `rustup` installs it on the first build.
No other system dependency is needed for the core, CLI, TUI, or MCP server.

To smoke-test that the build actually does something, generate a fixture workspace and open it:

```bash
# Creates ./playground with a few pages + journals
just init-playground   # or: invoke /init-playground inside Claude Code
cargo run -p outl-tui -- --workspace ./playground
```

Press `?` inside the TUI for the keymap.
`q` quits.

### Optional toolchains by area

| You're touching... | You also need |
|---|---|
| `outl-mobile` (iOS app) | macOS + Xcode 15+ + Bun (`curl -fsSL https://bun.sh/install \| bash`) |
| `outl-desktop` (Tauri 2) | Bun + the Tauri prerequisites for your OS (Linux: `webkit2gtk-4.1`, `libgtk-3-dev`; Windows: WebView2 runtime) |
| Frontend tests (`crates/outl-mobile/src/**`, `crates/outl-desktop/src/**`, `crates/outl-frontend-shared/**`) | Bun + `bun run test` |
| Bench job locally | `cargo install hyperfine --version 1.21.0 --locked` for the CLI side; criterion ships with `cargo bench` |

The CI containers don't install GTK, so `outl-mobile` and `outl-desktop` are **excluded from the workspace `cargo clippy/test/doc` runs** (see [CI walkthrough](ci-and-release.md#1-ci-walkthrough)).
That means a clean `cargo test --workspace` does not exercise those two crates.
If you change them, run their crate-specific commands and let CI's `mobile.yml` / `desktop.yml` matrices cover the rest.

---

## 2. Repository tour

The workspace lives in `crates/`.
Each crate has its own `CLAUDE.md` — read it before editing.

| Crate | What it owns |
|---|---|
| [`outl-core`](../crates/outl-core/CLAUDE.md) | Tree CRDT, op log, HLC, `Storage` trait. **Never** imports UI or CLI. |
| [`outl-md`](../crates/outl-md/CLAUDE.md) | Markdown parse / render, sidecar (`.outl`), 3-level matching, inline tokens, workspace index. |
| [`outl-actions`](../crates/outl-actions/CLAUDE.md) | UI-agnostic workspace operations. Every client calls into here. |
| [`outl-exec`](../crates/outl-exec/CLAUDE.md) | Code-block runtime (desktop + mobile; mobile opts out of `lang-rust`). |
| [`outl-tauri-shared`](../crates/outl-tauri-shared/CLAUDE.md) | Shared Tauri backend — command bodies, wire DTOs, plugin thread, `AppHost` / `StorageRootProvider` traits. Both `outl-desktop` and `outl-mobile` are thin wrappers over this; a new command body always goes here first. |
| [`outl-cli`](../crates/outl-cli/CLAUDE.md) | The `outl` binary (subcommands + JSON envelope). |
| [`outl-tui`](../crates/outl-tui/CLAUDE.md) | The `outl-tui` binary (terminal editor). |
| [`outl-mobile`](../crates/outl-mobile/CLAUDE.md) | Tauri 2 mobile (iOS today) — thin `#[tauri::command]` wrappers, iOS-native bridges (`NSMetadataQuery`, `BGTaskScheduler`), Solid frontend. |
| [`outl-desktop`](../crates/outl-desktop/CLAUDE.md) | Tauri 2 desktop (macOS/Linux/Windows) — thin `#[tauri::command]` wrappers, FS watcher, settings IO, Solid frontend. |
| [`outl-frontend-shared`](../crates/outl-frontend-shared/CLAUDE.md) | `@outl/shared` — Solid + TS lib mobile + desktop both consume. |
| `outl-config`, `outl-theme`, `outl-shortcuts` | Shared config / palette / chord catalog across TUI + desktop. |

### Desktop crate layout

```
crates/outl-desktop/
├── package.json / tsconfig*.json / vite.config.ts / vitest.config.ts / index.html
├── src/                       # frontend (Solid)
│   ├── index.tsx  App.tsx (Onboarding/AppShell gate)  styles.css  setup.test.ts
│   ├── components/            # AppShell, Sidebar, OutlineView (impl BlockCallbacks),
│   │                         #   BlockRow (chrome) → BlockBody (read) / BlockEditor
│   │                         #     (textarea) / block-before-input / block-suggest / block-callbacks /
│   │                         #     outline-paste (createPasteOps) /
│   │                         #     outline-structure (createStructureOps) /
│   │                         #     CodeFenceView / SuggestPopups, BacklinksPanel, Picker,
│   │                         #   SettingsModal, ChromeToggleBar, SyncIndicator,
│   │                         #   PropertyEditor (key:: value chips + create/delete),
│   │                         #   PageProperties (band wiring) →
│   │                         #   PagePropertyBand / PagePropertyRow (page properties:
│   │                         #     summary line, stacked form),
│   │                         #   Onboarding, WorkspacePicker,
│   │                         #   GraphPanel (graph view shell: header, side list,
│   │                         #     states; lazy-loads graph/GraphCanvas),
│   │                         #   InlineBacklinks + BacklinksHeader (fold, count,
│   │                         #     order) + BacklinkFilterPopover (the chips are
│   │                         #     `FilterChips` in @outl/shared/backlink-filter)
│   ├── graph/                 # graph view, a lazy chunk: GraphCanvas (canvas + glue),
│   │                         #   layout.worker / layout (d3-force physics off the main
│   │                         #     thread), interaction (pointer/keys state machine),
│   │                         #   draw (painter, palette tokens only), cache (in-memory
│   │                         #     positions per scope), filter (eager: journals off,
│   │                         #     totals, side-list rows), no-hex.test (invariant 13)
│   └── lib/                   # api.ts (desktop-only cmds), code-block.ts, events.ts,
│                             #   page-property-band.ts (property summary + hints),
│                             #   shortcuts.ts, mode.ts (detectMode), store.ts,
│                             #   backlinks-fetch.ts (the one owner of the backlinks
│                             #     fetch: when it is asked, how often, which answer),
│                             #   backlinks-filter.ts (optimistic, serialized filter
│                             #     changes), backlinks-fold.ts (Cmd/Ctrl+Shift+B),
│                             #   chrome-classes.ts (filter chip + popup shell classes),
│                             #   keyboard-reach.ts (roving focus, F6 regions,
│                             #     focusFirstRowOnOpen, followSelection),
│                             #   action-handlers.ts (assembly) → handler-context
│                             #     (target + round-trip, one or a batch) / chrome- (surfaces + Esc
│                             #     cascade) / cursor- (selection, day, zoom) /
│                             #     block- (ops on the selected block) / page-
│                             #     (delete, undo/redo, fold-all) / visual- (range) /
│                             #     clipboard- (registers) / speed- handlers,
                             #   move-gate.ts (one block move in flight; held chords),
│                             #   key-normalize.ts (WebKitGTK key shapes; every Tab check),
│                             #   switch-workspace.ts (File → Switch Workspace…),
│                             #   palette-vars.ts (reads the --color-outl-* tokens for
│                             #     the canvas; repaints on a theme change)
└── src-tauri/
    ├── Cargo.toml  build.rs  tauri.conf.json (app.outl.desktop)  capabilities/  icons/
    └── src/                   # main.rs, lib.rs (run() registers all commands),
                              #   settings.rs, state.rs, helpers.rs, workspace_open.rs,
                              #   plugin_service.rs, fs_watcher.rs,
                              #   menu.rs (native menu: Switch Workspace, About, Help),
                              #   links.rs (the project's outbound links, one table),
                              #   about.rs (the About window), deep_link.rs (outl://),
                              #   commands/ (thin shims over outl_tauri_shared::commands)
```

### Entry points by intent

When you want to make a change, **don't start from the client** — start from the layer that owns the concept.

| You want to... | Start here |
|---|---|
| Fix or extend the CRDT algorithm | `crates/outl-core/src/tree/mod.rs` (then run the `paper-verifier` agent) |
| Add a new `Op` variant | `/new-op` skill — it lists every place that needs to change |
| Change how `.md` is parsed or rendered | `crates/outl-md/src/{parse,render}.rs` |
| Change how a block survives external edits | `crates/outl-md/src/{matching,diff,reconcile}.rs` |
| Add a shared workspace mutation (TODO toggle, indent, etc.) | `crates/outl-actions/src/{block,collapsed,todo,page}.rs` |
| Add a CLI subcommand | `crates/outl-cli/src/cmd/` (mirror an existing one for the JSON envelope) |
| Add a TUI shortcut, mode, or overlay | `crates/outl-tui/src/` (and update `docs/tui.md` + `docs/shortcuts.md`) |
| Add an MCP tool | `crates/outl-cli/src/mcp/` (mirror an existing tool's shape) |
| Add a theme preset | `crates/outl-theme/src/presets/` |
| Touch the iCloud watcher or sync engine | `crates/outl-actions/src/sync.rs`; mobile-side is `crates/outl-mobile/src-tauri/` |

If you can't tell where something belongs, **grep the [Shared primitives catalog](shared-primitives.md)**.
Its three parts — [core](primitives-core.md), [markdown](primitives-markdown.md), [actions](primitives-actions.md) — are the canonical map of "who owns this concept".
One grep covers all of them: `grep -n 'symbol' docs/shared-primitives.md docs/primitives-*.md`.

---

## 3. Running outl locally

### CLI / TUI

```bash
# From a fresh build, no install needed:
cargo run -p outl-cli -- init ~/playground-notes
cargo run -p outl-tui -- --workspace ~/playground-notes

# Or build once, run many:
cargo build --release
./target/release/outl init ~/playground-notes
./target/release/outl --workspace ~/playground-notes        # TUI
./target/release/outl --workspace ~/playground-notes page list --json
```

### MCP server (Claude Desktop, Cursor)

```bash
cargo run -p outl-cli -- mcp --workspace ~/playground-notes
```

For wiring into Claude Desktop / Cursor, see [docs/mcp.md](mcp.md).
Every MCP tool has a `outl_*` name; the source lives in `crates/outl-cli/src/mcp/`.

### Mobile (iOS simulator)

```bash
cd crates/outl-mobile
bun install                     # only once
bun run tauri ios dev           # boots the iOS simulator with hot reload
```

`crates/outl-mobile/CLAUDE.md` covers the versioning + TestFlight contract.
**Do not touch `tauri.conf.json`'s `version` field** — the version is read from `Cargo.toml` at build time on purpose.

The commands below spell this `cargo tauri` rather than `bun run tauri`.
Both drive the same Tauri CLI and either works: `bun run tauri` goes through the `@tauri-apps/cli` dev-dependency pinned in `package.json` (nothing to install beyond `bun install`), while `cargo tauri` uses a globally installed `cargo-tauri`.
A global `cargo-tauri` has to be 2.12 or newer (`cargo install tauri-cli --version "^2.12" --locked`): 2.11 and older export the deprecated `STATIC_VCRUNTIME`, and every build then prints `STATIC_VCRUNTIME is deprecated` from `tauri-build`.
CI uses the `cargo` spelling, so that is what the release-shaped commands show.

#### Simulator, device, and release archive

```bash
cd crates/outl-mobile

# iOS simulator
cargo tauri ios dev "iPhone 17 Pro outl"

# Physical device, as a SECOND app beside the real one (preferred)
scripts/ios-preview.sh "<device-name>"

# Physical device, over the real app (Mac + iPhone on the same WiFi)
cargo tauri ios dev "<device-name>" --host

# Release archive for TestFlight (local smoke test only — CI ships)
cargo tauri ios build
```

The bare `ios dev` installs over the app from TestFlight, taking its bundle id, container and graph with it.
`scripts/ios-preview.sh` installs **outl Preview** beside it instead: [`ios-platform.md` → Bundle / signing](ios-platform.md#bundle--signing).

#### Why the mobile crate has native Swift / ObjC code

Tauri 2 gives you a WebView + a JS ↔ Rust bridge.
What it does **not** give you is direct access to the iOS platform APIs that outl actually needs to function as a multi-device app:

| Native surface | Why we need it |
|---|---|
| `NSMetadataQuery` + `NSFileCoordinator` + `startDownloadingUbiquitousItemAtURL` (in `main.mm`) | iCloud syncs file metadata aggressively and file content lazily. Without forcing materialisation before a `read`, the Rust side opens an **empty placeholder** for a peer's `ops-<actor>.jsonl`, the merge is wrong, and the projection writes a broken `.md` back. This is *the* iCloud catch — see [ios-platform.md](ios-platform.md#peer-file-materialisation-the-icloud-catch). |
| `BGTaskScheduler` (`OutlBackgroundRefresh.swift`) | Drain peer ops while the app is backgrounded so the user doesn't open to a stale tree. |
| `UIInputAccessoryView` (`OutlToolbar.swift`, scrolling middle in `OutlFadingStrip.swift`) | The formatting toolbar must be UIKit — a WebView toolbar has input-focus latency and the keyboard re-anchors when the toolbar mounts. `OutlFadingStrip` cuts the next button at the edge, fades it with the gradient mask and turns a tap on a cut button into a reveal; the gap, peek and fade maths live in `OutlKit.ToolbarStrip`. |
| Native suggest overlay (`OutlSuggestOverlay.swift`, `OutlSuggestView.swift`) | Autocomplete chips anchored to the caret without the keyboard jumping or the WebView reflowing. |
| Method swizzle + brand chrome (`OutlSwizzle.swift`, `OutlBrandChrome.swift`) | Splash, status-bar, and a few UIKit hooks the WebView doesn't expose. |
| `safeAreaInsets` probe (`OutlSafeArea.swift`, registered from `main.mm`) | The `WKWebView` is full-screen and does not publish truthful `env(safe-area-inset-*)` values, so the header drew under the status bar. A touch-transparent probe view reports UIKit's `safeAreaInsets` on every `safeAreaInsetsDidChange` and pushes them to the page as `--safe-area-inset-*`; the page can also pull through the `outlSafeArea` message handler. Android's twin is `OutlSafeArea.kt`. See [`outl-mobile/CLAUDE.md` → Safe areas](../crates/outl-mobile/CLAUDE.md#safe-areas-the-native-shell-measures-the-page-applies). |

The native code is split into **two tiers** with different test contracts:

- **`crates/outl-mobile/swift/OutlKit/`** — pure Swift package (SPM).
  Logic that's testable in isolation: brand color, autocomplete chip parsing, toolbar action enum + MFU ordering, peer-file predicates, JS string escaping.
  **Has unit tests** under `swift/OutlKit/Tests/OutlKitTests/`.
  Run with `swift test` from `swift/OutlKit/` or via `mobile.yml` in CI.
- **`crates/outl-mobile/src-tauri/gen/apple/Sources/outl-mobile/`** — Tauri-generated iOS shell + outl-specific UIKit / Foundation bridges.
  Files: `main.mm`, `OutlOpsWatcher.swift`, `OutlBackgroundRefresh.swift`, `OutlToolbar.swift`, `OutlFadingStrip.swift`, `OutlSuggestOverlay.swift`, `OutlSuggestView.swift`, `OutlSwizzle.swift`, `OutlBrandChrome.swift`, `OutlSafeArea.swift`.
  **No unit tests** — observed via `NSLog` probes printed on app boot.
  Run on a real device or simulator to exercise.

**Rule of thumb:** if the helper can be tested in a vacuum, it goes in `OutlKit`.
If it has to bind to a UIKit / Foundation API that needs the iOS runtime, it goes in `gen/apple/.../*.swift` and ships with diagnostic logs instead of tests.

### Desktop (Tauri 2)

```bash
cd crates/outl-desktop
bun install                     # only once
bun run tauri dev               # dev window with hot reload
```

A release dmg is built only in CI (`release.yml`'s `build_desktop` job, universal `arm64 + x86_64`).
Linux bundles come from `build_desktop_linux` (AppImage / deb / rpm, one leg per architecture: `x86_64` and `aarch64`, each on a runner of that architecture) and the Windows installer from `build_desktop_windows` (NSIS `.exe`; **not** msi — WiX rejects the non-numeric pre-release identifier every beta carries).
Local `bun run tauri build` is fine for smoke-testing your own arch.

**The dmg's install window is artwork, and CI has to be told to apply it.**
[`crates/outl-desktop/src-tauri/dmg/background.svg`](../crates/outl-desktop/src-tauri/dmg/background.svg) is the source of truth.
`background.png` beside it (660x400, Tauri's default dmg window size) is what the bundler actually consumes, and `tauri.conf.json`'s `bundle.macOS.dmg` places the app and the `Applications` alias on it.
Regenerate with `nix run nixpkgs#resvg -- background.svg background.png -w 660`.
The field is the light brand paper (`#faf8ff`), so Light Mode labels clear WCAG AA comfortably (about 17.8:1).
Dark Mode labels are close to white and land at about 1.18:1, which does not clear AA.
That trade-off is written in the SVG's own comment and was accepted with this art.

Two things about it are silent, which is why they are written down:

- **tauri-bundler turns the whole thing off under CI.**
  It passes `--skip-jenkins` to its vendored `bundle_dmg.sh` whenever `CI == "true"`, and that flag skips the AppleScript applying the background and the icon positions.
  The result is a stock window and no error.
  `release.yml`'s dmg step sets `TAURI_BUNDLER_DMG_IGNORE_CI: "true"` to opt back in, and retries once without it if that AppleScript fails, because it drives the Finder over Apple Events and a runner can refuse it Automation permission.
  The dmg is a `required` asset, so without that retry a background image could hold back the whole macOS release.
- **Don't build a release dmg locally under a tiling window manager.**
  The AppleScript sizes the Finder window, and the Finder then bakes whatever frame it ended up with into the dmg's `.DS_Store`.
  AeroSpace (or any tiler) snaps that window first, so the snapped size is what ships.
  CI has no window manager, so the configured size sticks there.

There is no retina variant: `tauri-bundler` copies the single `background` file verbatim and has no `@2x` or `tiffutil` path, which is why the art is drawn with soft radial washes and a thick rounded arrow stroke.

**`desktop.yml` has no `aarch64` leg, on purpose.**
Its `check` job compiles the whole desktop tree on Linux, so a compile error reaches a PR there whatever the architecture; what is *specific* to `aarch64` is the bundling — the runner's webkit2gtk, linuxdeploy's `aarch64` AppImage tooling, the per-arch `AppRun` seed — and none of that is exercised by a `--no-bundle` debug build.
The thing that does exercise it is `release.yml` dispatched with `dry_run: true`, which builds and verifies every artifact on the branch and publishes nothing.
Run that on any PR touching the release pipeline; adding a second bundling leg to every desktop PR buys the same signal at a recurring cost.

**Adding or renaming a release artifact starts in [`scripts/release_assets.py`](../scripts/release_assets.py)**, not in `release.yml`.
What that file owns, how `publish_release` gates on the draft's assets rather than on job results, and why asset names carry two architecture spellings: [CI and release → What a release publishes](ci-and-release.md#what-a-release-publishes).

```bash
# from the repo root
bun install                            # hoists workspace deps

# dev (Tauri opens a native window with the Vite dev server inside)
cd crates/outl-desktop
cargo tauri dev

# production bundle (.dmg / .AppImage / .msi depending on host OS)
cargo tauri build
```

The Vite dev server runs on **port 1421** so it can coexist with `outl-mobile` (port 1420) when both are running side by side.

**Read the backend log when you are debugging sync.**
The desktop's `EnvFilter` defaults to `info,outl_sync_iroh=debug,iroh=info` and honors `RUST_LOG`.
Every level goes to stderr and to `outl-backend.log` (rotating to `outl-backend.log.1` past 5 MB), so a Finder or Start menu launch keeps its sync lines too.
The plugin's `outl.log` gets only `WARN` and `ERROR` from the backend (via `log_bridge`).
File locations per OS: [Desktop troubleshooting](desktop-troubleshooting.md#stuck-on-opening-your-workspace-or-outl-couldnt-open-your-workspace).
A `cargo tauri dev` run (or `outl-backend.log`) therefore shows the endpoint it bound plus its node id, every connect attempt's target and outcome, and each `delta sync received N ops`.
That is the whole device↔device picture; see [`outl-sync-iroh/CLAUDE.md`](../crates/outl-sync-iroh/CLAUDE.md) for what the transport logs.

#### Why the desktop crate has Windows-only boot code

On macOS and Linux `run()` builds the Tauri app and the webview appears.
On Windows the webview is a separate, user-installable runtime, so two failures happen *before* any outl code would run, and both used to arrive as a crash report instead of a sentence.
`src-tauri/src/webview_boot.rs` owns both decisions and is unit-tested without a Windows machine; `crates/outl-desktop/CLAUDE.md` → "Logging" carries the rules a contributor must not undo.

| Failure | What the user got | What happens now |
|---|---|---|
| **No WebView2 runtime installed.** `tauri::webview_version()` returns `Err`, which is the same reading `tauri-runtime-wry` turns into `Error::WebviewRuntimeNotInstalled` while creating the main window, so `App::run` panics with `Failed to setup app: {e}` | Tauri's own dialog, then a panic — which the crash reporter files | `webview_boot::webview_boot` runs **before** `outl_telemetry::init`, prints a Windows message box naming the Evergreen WebView2 runtime and Microsoft's download page, and `process::exit(1)`. The probe is before `init` so the reporter is not running on the path that exists to avoid a report |
| **Runtime present, controller creation times out** (OUTL-4): a COM `ERROR_TIMEOUT` while `App::run` auto-created the configured window | The same `Failed to setup app: {e}` panic, with no retry | `tauri.windows.conf.json` adds `"create": false` to the same `"main"` entry, so `App::run` parses the window without building it. `setup` then builds it via `webview_boot::open_main_window`, retrying up to `WEBVIEW_CREATE_MAX_ATTEMPTS` before the same message-box-and-exit |

Linux has one failure of the same shape, and `src-tauri/src/display_boot.rs` owns it (OUTL-6): with no usable display, `gtk::init()` returns `Err`, and `tao`'s `EventLoop::new` turns that into a `Failed to initialize gtk backend!` panic.
`run()` calls `gtk::init()` itself, before `outl_telemetry::init`, and on `Err` prints that outl needs a graphical session (naming `DISPLAY` / `WAYLAND_DISPLAY` when one is set) and exits with status 1.
`tao`'s later `gtk::init()` is then a no-op, because GTK is already initialized on the main thread.

Five things about the Windows half are easy to undo by accident:

- **`Ok("")` is success.**
  Tauri's gate is `is_ok()`, so an empty version string must boot; a second reading of that `Result` is how the two answers drift apart.
- **macOS and Linux never call it.**
  A failed WebKit probe on macOS is not a missing runtime, and Tauri still creates the webview there.
- **The window is described once.**
  `open_main_window` builds from `app.config().app.windows`, so there is no hand-maintained copy of title / size / resizable.
  `the_windows_config_matches_the_base_config_entry_except_create` (runs on every platform) pins the two config files to describe the same window aside from `create`.
- **`destroy()` only queues the teardown**, and the retry loop runs inside `setup`, before the event loop could process it.
  So `clear_leftover_main_window` re-checks the label *after* `destroy()` and counts a still-registered leftover as a failed attempt, rather than calling `build()` into a `WindowLabelAlreadyExists` collision.
  Reading `tauri` / `tauri-runtime-wry` 2.12.1, a controller failure does not actually leave one behind today, since the window-manager map insert only runs on the runtime's success path.
  The guard exists to remove the dependency on that staying true across a bump.
- **Both decisions are taken against traits, not `tauri::AppHandle`.**
  `webview_create_decision` is the pure retry/give-up call and `LeftoverMainWindow` abstracts the `destroy()`, which is how either is testable at all on a machine that is not Windows.

### Testing P2P sync from a source build

**A binary cargo launches is a different device from the installed app.**
The repo's `.cargo/config.toml` exports `OUTL_DEVICE_DIR = .dev-device-store` so the test suite stays off your real `~/.config/outl` and `~/.outl`.
A suite that used them would mint keys in your home directory and arbitrate the endpoint lease against your running desktop app.
Cargo exports that variable to **everything it launches**, `cargo run -p outl-desktop` included, so a source build gets its own actor id *and* its own iroh identity — a node id no peer has ever heard of.

Two things follow, and both look like a transport bug when you hit them:

- Devices paired with the installed app store that app's node id, so the source build reads as **offline** to them forever.
- The identity is **not** under `target/`, and that is deliberate.
  It was, and `cargo clean` deletes `target/` — which the size hooks run automatically — so every clean minted a new node id and voided every pairing made with the old one.
  The peer then answers `peer refused: this device is not paired with it`, because pairing is bidirectional and the phone still lists an id that no longer exists.
  Three node ids in one day before the store moved to `.dev-device-store/`, which survives a clean.

`default_device_dir()` logs one `WARN` naming the directory at startup, so a source build always says which device it is.

To exercise sync against real peers (a phone on TestFlight, another machine), clear the variable for that command so the build uses the machine's real identity:

```bash
OUTL_DEVICE_DIR= cargo run --release -p outl-desktop
```

Only do that for a run you want on the wire — it takes the endpoint lease from any installed client that is already running, and writes to your real device store.
A source build is now stably paired by default.
Pair the phone against `.dev-device-store`'s identity once and it stays paired across rebuilds and cleans; deleting that directory is the one thing that breaks it again.

**It does grow, and pruning it is not the same as deleting it.**
Every test opens a temp workspace and leaves an actor binding behind, and `cargo clean` no longer sweeps them: one session left 935 records, all pointing at `TempDir` paths that were already gone.

```bash
./scripts/gc-dev-device-store.sh --dry-run   # count first
./scripts/gc-dev-device-store.sh             # drop bindings whose workspace is gone
```

It only touches `actors/`, and only records whose `root=` no longer exists.
A binding is regenerated on the next open, so losing one costs nothing; `iroh/identity.key` **is** the node id, so losing that voids every pairing.
That asymmetry is the whole reason this is a script and not `rm -rf`.

Symptoms and network-side causes are in [sync.md → Troubleshooting sync](sync.md#troubleshooting-sync).

### Playground workspace

Manual smoke tests share a fixture workspace at `./playground/`.
Generate it with the `/init-playground` slash command (Claude Code) or by hand:

```bash
mkdir -p playground
cargo run -p outl-cli -- init ./playground
# Seed a few pages / journal entries with the `outl page create` / `outl daily append` CLI.
```

`./playground/` is gitignored — feel free to nuke and regenerate.

---

## 4. The dev loop

The expected per-edit cycle:

1. Edit the relevant `.rs` / `.md` / `.ts`.
2. Run `/check` (or `cargo fmt --all && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`).
3. If you touched the CRDT four (`do_op`, `undo_op`, `apply_op`, `creates_cycle`), run `/check-invariants` + `/coverage outl-core`.
4. If you touched `outl-md`, run `/roundtrip`.
5. Commit using Conventional Commits.

### Slash commands

| Command | What it does |
|---|---|
| `/check` | Full gate, both halves: `cargo fmt --check` + `cargo clippy -D warnings` + `cargo test --workspace` + `cargo doc`, then `bun run test` (vitest) + `bun run typecheck` (tsc). Run before reporting done. |
| `/check-invariants` | Faster than `/check`. Runs only the tree CRDT invariant test battery in `outl-core`. |
| `/roundtrip` | `outl-md` `md ↔ ops ↔ md` roundtrip suite. Also invokes the `markdown-roundtrip-tester` agent for extra validation. |
| `/coverage [crate]` | Uses `cargo-llvm-cov`. Flags uncovered branches in the four critical CRDT functions (the 100% rule). |
| `/new-op <Variant>` | Walkthrough for adding a new `Op` variant. Lists every file that needs to move. |
| `/init-playground` | Regenerates `./playground/` with fixture pages + journals. |
| `/roadmap [apply] [move #N to <lane>]` | Brings the [roadmap issue](https://github.com/outlmd/outl/issues/376) in step with the open issues through the `roadmap-keeper` agent. Needs write access to the repo; without `apply` it only shows the diff. |

### Hooks (run automatically)

`.claude/settings.json` wires these PostToolUse hooks on every `Edit` / `Write`:

- **fmt + clippy** on the touched crate (faster than `/check`, runs per save).
- **`file-size-guard.sh`** — informational at 400–600 lines, warns at 600–900, blocks at 900+, for `.rs`, `.ts` and `.tsx` alike.
  When it fires, invoke the `refactor-architect` agent to propose a split.
  It covered only `.rs` until 2026-09, which is why the largest files in the repo are frontend ones it never looked at.

  **A hook only runs when Claude Code is the editor.** A human in an editor, a Copilot PR and a dependabot bump all bypass it, so the same limit is enforced for everyone in CI by `scripts/check-file-size.sh` (the `hygiene` job in `hygiene.yml`).
  That runs as a **ratchet**, not a cliff: the files already past the threshold are frozen with their current line counts in `.github/file-size-baseline.txt`, and the job fails only when a file **not** in the baseline crosses 600 lines, or one in it grows past its recorded number.
  Large files therefore stay editable and the ceiling only moves down.
  After a split lowers a count, re-record it with `scripts/check-file-size.sh --update`; the script refuses to write a baseline from a scan that matched nothing, so a broken checkout cannot silently empty it.

- **`scripts/check-docs-index.sh`** — every RFC in `docs/rfcs/` is reachable from [`docs/SUMMARY.md`](SUMMARY.md).
  It exists because the index was silently wrong five times in a row: one branch added five RFCs — including the two documenting the changes most capable of destroying data — and listed none of them.
  The index was complete each time it was last edited; five separate changes each forgot the same step, and nothing failed when they did.
  It checks **reachability, not wording**: the summary line is the RFC author's to write, and a script that generated it would become a second owner of that fact.
- **`file-size-sweep.sh`** — the same ratchet, wired as a **`Stop`** hook so it runs once at the end of a turn.
  Every hook above it is `PostToolUse` on `Edit|Write`, and **that matcher does not include the Bash tool**: a file created with `python3 - <<'PY'`, `sed -i`, `cat >` or `git mv` lands on disk having passed no guard at all.
  The per-edit hook answers "Claude used Edit/Write on a big file"; this one answers "something got big, however it arrived".
  It exits 2 once with the failure, then reports without blocking if it fires again (`stop_hook_active`), so a condition Claude cannot clear does not loop.
- **`advisories-sweep.sh`** — a **`Stop`** hook that keeps the `cargo-deny advisories` CI job green.
  A new RustSec advisory fails that job on every open PR, whatever the PR changed.
  The hook runs `scripts/fix-advisories.py`, which bumps the flagged crate in `Cargo.lock` and keeps the bump only if it clears the advisory.
  It never edits `Cargo.toml` or `deny.toml`: when no compatible bump exists, it hands Claude the finding instead.
  It checks once per lockfile state every 6 hours and needs `cargo install cargo-deny`.
  Without Claude Code, run `scripts/fix-advisories.py` by hand.
- **`single-declaration-guard.sh`** — catches code written where a cross-client surface *used* to live.
  Three surfaces are declared once and consumed everywhere, each having replaced N hand-maintained copies.
  The Tauri command surface (`outl-tauri-shared/src/wrappers/catalog.rs`), the post-mutation commit sequence (`outl_actions::commit_page`), and the Rust ↔ TypeScript wire contract (`tests/wire_types.rs`, `tests/wire_enums.rs`, `tests/wire_mirrors.rs`).
  Each already has a test that fails when a client drifts; this hook solves a different problem.
  A model working from the shape of the *old* code writes the hand-rolled version again, because the git history is full of it.
  The test catches that in CI; this catches it at the keystroke, with the file the change belongs in.
  Every check is deliberately narrow, because a hook that fires on correct code teaches the reader to ignore it.
  It compares command wrappers **per function signature**, so `open_ref` — which needs an `AppHandle` — stays silent while a plain duplicate does not.
  It flags a bare `apply_page_md_with_sidecar_guarded` only in a file that also mutates.
  And it carries a frozen baseline of the CLI / TUI call sites [issue 264](https://github.com/outlmd/outl/issues/264) already tracks.
  That baseline may only get shorter: migrating a file to `commit_page` deletes its row.
- **`section-ref-guard.sh`** — flags a quoted section title that no longer exists.
  `doc-sync-guard.sh` reasons about *files touched*, so renaming a heading passes it clean while leaving the old title quoted in every file that pointed at it.
  This one resolves `` `path.md` → "Title" `` and `see "Title"` against the target's headings, bold labels and table rows.
  Editing a `.md` also checks the references aimed **at** it, which is the direction a rename breaks.
  Full sweep on demand: `.claude/hooks/section-ref-guard.sh --all`.
  Its deliberate blind spots are listed in the script header — most importantly, a rename that only *appends* to the old title stays silent, because this repo quotes shortened titles on purpose.

If you're not using Claude Code, run `cargo fmt -p <crate> && cargo clippy -p <crate> -- -D warnings` manually after edits.

### Agents (specialised reviewers)

| Agent | Fires after edits in... |
|---|---|
| `crdt-invariant-checker` | `outl-core/src/{tree,log,op}.rs` |
| `paper-verifier` | `do_op` / `undo_op` / `apply_op` / `creates_cycle` |
| `markdown-roundtrip-tester` | `outl-md/{parse,render,sidecar,matching}.rs` |
| `refactor-architect` | Any file that crosses the 600-line warn threshold |
| `roadmap-keeper` | Run after closing or triaging issues. Keeps issue #376 in step with the open issues; refuses to run for anyone without write access. See [`docs/roadmap.md`](roadmap.md) |
| `doc-keeper` | Run at the **end** of every feature that changes public API, markdown syntax, TUI shortcut, slash command, sidecar / op-log format, **CI workflow**, **dev loop**, or user-observable behavior |

The agents are in `.claude/agents/` if you want to inspect or extend them.

### The roadmap is an issue

[Issue #376](https://github.com/outlmd/outl/issues/376) is the roadmap, edited by hand.
How to keep it, and why there is no project board any more: [`docs/roadmap.md`](roadmap.md).

### `cargo doc` gotcha

CI runs `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --exclude outl-mobile --exclude outl-desktop --no-deps` and blocks on **`rustdoc::private_intra_doc_links`**.
The workspace is mostly `pub(crate)`, so almost every `[`Foo`]` link in a doc comment to an internal type breaks the build.

Fix: drop the brackets, keep the backticks.

```rust
// Bad — fails CI:
/// See [`MyInternalThing`] for details.

// Good:
/// See `MyInternalThing` for details.
```

`/check` runs `cargo doc` as step 4, so a broken intra-doc link fails there before CI sees it.

---

## 5. Testing strategy

### Where each test type lives

| Type | Location | What it asserts |
|---|---|---|
| Unit | `crates/*/src/**/*.rs` `#[cfg(test)]` | Single function behavior. Cheap. |
| Integration | `crates/*/tests/*.rs` | Public surface of one crate. Real `MemoryStorage` (or `tempfile` + `JsonlStorage`). |
| CRDT invariants | `crates/outl-core/tests/crdt_*.rs` | Convergence, idempotency, cycle no-op, replay determinism. |
| Roundtrip | `crates/outl-md/tests/roundtrip_*.rs` | `md → parse → render → md` is byte-stable. `md → ops → md` preserves ids via sidecar. |
| Bench | `crates/outl-md/benches/*.rs` + `crates/outl-core/benches/*.rs` (criterion) + `xtask/src/bin/gen-10k.rs` for CLI hyperfine | Hot-path regression detection. Run per push to `main` + weekly via `bench.yml`. `outl-core`'s `boot` is the one a user feels; budgets in [boot performance](boot-performance.md). |
| Frontend | `crates/outl-mobile/src/**/*.test.ts`, `crates/outl-desktop/src/**/*.test.ts`, `crates/outl-frontend-shared/**/*.test.ts` (`bun run test`) | Pure helpers and DTO conversions. |
| Swift (`OutlKit`) | `crates/outl-mobile/swift/OutlKit/Tests/OutlKitTests/` (`swift test`) | Pure native helpers: brand color, suggester chip parser, toolbar MFU, toolbar strip layout / reveal / fade ramp (`ToolbarStripTests`), peer-file predicates, JS escape, background-sync outcome codes and the paired-peers hint. **Required** for new pure Swift logic. |
| Native iOS bridges (`gen/apple/.../*.swift`, `main.mm`) | None (yet) — observed via `NSLog` probes on boot | UIKit / Foundation glue that needs the iOS runtime. If you add a piece that *can* be tested without UIKit, extract it into `OutlKit` first. |
| Toolbar strip (`OutlFadingStrip.swift`) | Maths only: `ToolbarStripTests` (Swift) and `src/lib/toolbar-strip.test.ts` (Vitest) pin the gap, peek, reveal offset and fade ramp. The UIKit view is **Xcode build + device only** | `swift test` does not compile or run `gen/apple/`, so it says nothing about the view: build in Xcode, then on a device check drag, tap on a cut button (reveals, does not fire), tap on a whole button (fires), the fade on each overflowing edge, and VoiceOver reaching every button. |
| Safe-area bridge (`OutlSafeArea.swift`, `OutlSafeArea.kt`) | Page side only: `src/lib/safe-area.test.ts` + `safe-area.css.test.ts` (Vitest). The native measurement is **device-only** | The numbers exist only on hardware: check a notched iPhone in portrait and both landscape orientations, and an Android phone with gesture and three-button navigation, before calling a change done. |

### Per-client test suites

Two layers cover each GUI client.
`outl-mobile`:

| Layer | Tool | What it covers |
|-------|------|----------------|
| Rust commands + storage | `cargo test -p outl-mobile` | command shims, page model glue, capability parity |
| Frontend pure logic | `bun run test` (Vitest + happy-dom) | textarea/native-suggester helpers, future helpers (outline walks are tested in `@outl/shared/outline`) |

Every bug fixed in a pure helper (the tokenize duplicate, refs/tags extraction, fuzzy matching) must land with a unit test before merge so it never regresses.

Native bits (`main.mm` swizzle, BGTaskScheduler, NSMetadataQuery, the `OutlSafeArea` probe) are not covered by unit tests yet — they're observed via the NSLog probes shown on app boot.
If we add Swift Tests later they belong next to `main.mm` in `gen/apple/Tests/`.

`outl-desktop`:

| Layer | Tool | What it covers |
|-------|------|----------------|
| Rust commands | `cargo test -p outl-desktop` | command shims, settings IO, fs_watcher, surgical undo invalidation across a peer reload (`helpers::invalidate_changed_history` — only pages whose projection changed lose their stacks) |
| Frontend logic | `bun --filter outl-desktop test` | scaffold smoke, components + helpers |

Frontend suites today: `src/setup.test.ts` (scaffold smoke — `@outl/shared` alias resolves),
`src/lib/chord-format.test.ts`,
`src/lib/markdown-wrap.test.ts`,
and `src/lib/action-handlers.test.ts` — `OpenRefUnderCursor` regression (`Enter` edits the block; backlink rows open the source; pins #70).
Same file smoke-tests the block clipboard (cut arms `blockClipboard`; paste routes cut → `moveBlockAfter`, copy → `pasteBlockAfter`).

### The 100% rule

`do_op` / `undo_op` (`outl-core/src/tree/op.rs`), `apply_op` (`tree/apply.rs`) and `creates_cycle` (`tree/cycle.rs`) carry a **100% line and branch coverage rule**.
Any new branch needs a new test.

```bash
# Coverage report for outl-core specifically (uses cargo-llvm-cov):
/coverage outl-core
```

The `crdt-invariant-checker` agent runs the same gate from CI on PRs.

### Proptest budget: `PROPTEST_CASES`

The property suites (`outl-core/tests/property_based.rs`, `outl-md/tests/roundtrip.rs`, and any future `outl-sync-iroh` convergence proptests) bake a low default case count via `ProptestConfig::with_cases(200)` so local runs stay fast.
`PROPTEST_CASES` is proptest's built-in override of that number; set it to explore harder without touching the test files.

```bash
# Dev default (fast): 200 cases baked into the suites.
cargo test -p outl-core

# Explore the convergence space harder, locally:
PROPTEST_CASES=1024 cargo test -p outl-core -p outl-sync-iroh --all-targets
```

CI's dedicated **`sync`** job (in [`ci.yml`](../.github/workflows/ci.yml)) sets `PROPTEST_CASES=1024` for exactly this pair of crates.
That way the probabilistic convergence bugs (op reordering, cycle no-ops, concurrent moves) actually get generated cases on every PR.
No check is required ([What blocks merge](ci-and-release.md#what-blocks-merge)), so a red convergence run is its own red check, not a merge block.
It is also the only Linux run of this pair: `test (linux)` excludes both, and `test (macos)` still runs them on pushes to `main`.
Keep the high budget on the `sync` job only — running 1024 across the whole test matrix burns runner minutes for no extra signal.

### TDD for bug fixes

Bug → reproduce as a test that fails on `main` → patch turns it green.

```bash
# Find an existing similar test:
rg 'fn it_' crates/outl-core/tests/

# Add yours, run only that file:
cargo test --test crdt_convergence -- --nocapture
```

A bug fix without a regression test is a blocker in review.

### What to mock and what not to

- **Real `JsonlStorage`** when the test is about persistence, sync, or anything an `ops-*.jsonl` would touch.
  Use `tempfile::TempDir` for the workspace root.
- **`MemoryStorage`** when the test is about the algorithm and the storage is incidental noise.
- **No mocks for the Tree CRDT.**
  Always replay through the real `do_op` / `undo_op`.
  Mocking those is how you ship a sync bug.
- **HLC**: prefer the real generator with a known actor id (`ActorId::from_u128(1)`).
  Hard-coded timestamps creep into test assertions and break when you change the encoding.

### Frontend tests

```bash
# From repo root:
bun install              # first time
bun run test             # vitest across every package that declares the script
bun run typecheck        # tsc --noEmit across the same set

# Or per-package:
cd crates/outl-mobile && bun run test
cd crates/outl-frontend-shared && bun run test
```

Most shared helpers (`looksLikeOutline`, `utf16OffsetToCharOffset`, `detectRefContext`) have direct unit tests under `crates/outl-frontend-shared/src/**`.
New helpers go there, not under a client.

---

## 6. Cookbooks

Concrete walkthroughs for the changes contributors hit most often.

### Add a new `Op` variant

1. Run `/new-op <Variant>` for the checklist.
2. Touch order: `Op` enum (`outl-core/src/op.rs`) → `apply_op` + `undo_op` (`tree/mod.rs`) → sidecar projection (if it carries metadata) → markdown rendering (if it's visible) → unit + invariant tests → per-crate docs.
3. Invariants: the inverse must be exact (`apply_op` then `undo_op` is identity); cycle-creating moves remain a no-op on the tree but are still appended to the log; new variant carries an HLC + actor id.
4. Run `/check-invariants` + `/coverage outl-core`.
5. Update `docs/crdt.md` if the op changes how the algorithm is described.

### Add a TUI shortcut

1. Add the chord to `crates/outl-shortcuts/src/`.
2. Wire the handler in `crates/outl-tui/src/`.
3. Add a test that asserts the action ran (against the workspace, not the internal handler).
4. Update `docs/tui.md` (key table) + `docs/shortcuts.md` (canonical chord list).
5. If desktop should mirror it, wire it on the `outl-desktop` side too — the chord catalog is shared.

### Add a shared workspace action

The rule from the root `CLAUDE.md` is: any operation more than one client needs lives in **`outl-actions`** before its first use.

1. Add the function to the right module in `outl-actions/src/{block,collapsed,todo,page,journal}.rs`.
2. Signature: `(&mut Workspace, &HlcGenerator, ...) -> Result<...>`.
3. Routes every mutation through `Workspace::apply` — no direct storage writes.
4. Add an integration test in `crates/outl-actions/tests/`.
5. Wire the TUI / mobile / desktop calls in their respective crates.
6. Add the function to the Shared primitives catalog (`docs/primitives-*.md` + mirror in `.github/instructions/shared-primitives.instructions.md`).

### Add an MCP tool

1. Add the handler in `crates/outl-cli/src/cmd/*.rs` returning `Result<Value, ApiError>`, then register it in `mcp/tools/registry.rs` (schema) and `mcp/tools/dispatch.rs` (dispatch) — mirror an existing tool.
2. Tool name: `outl_<verb>_<noun>` (e.g. `outl_block_append`, `outl_page_create`).
3. Wire the underlying logic through `outl-actions` if it mutates state; through `outl-md` indices if it's a read.
4. **Return the handler's `Value` and let `mcp/tools/payload.rs` wrap it.**
   MCP does not use the CLI's `{ ok, data, error }` envelope: a success reply is content-only (compact JSON in `content[].text`, no `structuredContent`), and only an error keeps the envelope in `structuredContent` ([RFC 0276](rfcs/0276-mcp-content-only-replies.md)).
   Do not build the result shape in the dispatcher, and do not add an `outputSchema` to the tool def — declaring one obliges the server to send `structuredContent` on success.
   Only add a tool to `payload.rs`'s `markdown_field` if the caller already holds every field the flattening drops; `crates/outl-cli/CLAUDE.md` → MCP has the test and the two ways it was got wrong.
5. Update `docs/mcp.md` with the tool's purpose, params, and an example invocation.

### Add a theme

1. Add the palette to `crates/outl-theme/src/presets/`.
2. Register it in the preset enum.
3. Update `docs/theming.md`.
4. The TUI and desktop pick it up automatically — both read the same palette catalog.

### Add a CLI subcommand

1. New module under `crates/outl-cli/src/cmd/`, mirroring an existing one.
2. Both human-readable and `--json` output paths — the JSON envelope is documented in `docs/cli.md`.
3. Hook it into `clap` in the main command dispatcher.
4. Update `docs/cli.md`.

### Touch the iOS native bridge (Swift / ObjC)

Decide **which tier** before opening the file:

1. **Can the logic be tested without UIKit?** (string parsing, predicate, MFU ordering, color math, escape) → goes in `crates/outl-mobile/swift/OutlKit/Sources/OutlKit/<Module>/`.
   Add a unit test alongside in `swift/OutlKit/Tests/OutlKitTests/`.
   Run `swift test` from `swift/OutlKit/`.
2. **Does it need a UIKit / Foundation runtime?** (`UIView`, `BGTaskScheduler`, `NSMetadataQuery`, `NSFileCoordinator`, method swizzle) → goes in `crates/outl-mobile/src-tauri/gen/apple/Sources/outl-mobile/`.
   **Add `NSLog` probes** on entry / exit / error so the behavior is observable on the device console.
   No unit test today.

If you find yourself writing UIKit-shaped code inside `OutlKit`, **stop** — extract the pure part into `OutlKit` and keep the UIKit binding in `gen/apple/`.
The iCloud peer-file watcher is the canonical pattern: predicate logic lives in `OutlKit/Watcher/OpsFilePredicate.swift` (tested), the `NSMetadataQuery` driver lives in `gen/apple/.../OutlOpsWatcher.swift` (boot-time logged).

Always re-read `crates/outl-mobile/CLAUDE.md` § "Peer-file materialisation" before touching `main.mm` or the watcher — that section spells out the iCloud race that two lines of code prevent.

Touching `OutlFadingStrip.swift` means changing the maths in `OutlKit/Toolbar/ToolbarStrip.swift` and its web twin `src/lib/toolbar-strip.ts` together: both read `toolbar-strip-cases.json`, so the two clients cannot drift.
`ToolbarStripTests` covers that maths and nothing else: hit testing, the pan gesture, the mask and VoiceOver exist only in the UIKit view, so an Xcode build and a device pass (drag, tap on a cut and a whole button, fade edges, VoiceOver) are what validate a change there.

Touching `OutlSafeArea.swift` (or a component's top / side padding) means re-reading `crates/outl-mobile/CLAUDE.md` § "Safe areas" first.
Components read `var(--safe-area-inset-*)`, never `env()`, and `safe-area.css.test.ts` fails on a stray `env(safe-area-inset`.
The probe has no unit test and the simulator does not prove it: validate on a notched iPhone in portrait and both landscape orientations (the cutout moves to a side inset, top drops to 0), and mirror any contract change in Android's `OutlSafeArea.kt`.

### Add a code-block runtime (`outl-exec`)

1. Add a `lang-<name>` feature in `crates/outl-exec/Cargo.toml`.
2. Create `crates/outl-exec/src/runtimes/<name>.rs` — one struct + `impl Runtime`.
   Use `echo.rs` as the simplest template, or `runtimes/query/` for the full pattern (workspace access + embed output + auto-run).
3. Register in `RuntimeRegistry::with_builtins` behind the feature.
4. Add aliases to `KNOWN_ALIASES` in `crates/outl-md/src/lang.rs` **and** the TS mirror `crates/outl-frontend-shared/src/highlight/aliases.ts` (same commit — the `doc-sync-guard` hook checks this).
5. If the runtime returns `OutputFormat::Embeds`, the orchestrator already handles it — no UI change needed.
6. If the runtime should auto-run, override `auto_run()` to return `true`.
7. Document the DSL in `docs/markdown-format.md` § Query code blocks (or create a new section for non-query runtimes).
8. Read `crates/outl-exec/CLAUDE.md` for the full surface and "what this crate does NOT own".

---

## 7. Debugging

### Common failure modes

| Symptom | Likely cause | Fix |
|---|---|---|
| `error[rustdoc::private_intra_doc_links]: public documentation for X links to private item Y` | A `[`Foo`]` link in a doc comment to a `pub(crate)` type | Drop the brackets, keep the backticks |
| `cargo doc` works locally but fails CI | `RUSTDOCFLAGS="-D warnings"` is only set in CI | Run `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` locally |
| `Sidecar { version: V1, ... }` parse error | Old workspace, sidecar pre-v2 | The reader is backward-compatible; if it isn't, that's a regression — open an issue |
| TUI shows blocks the `.md` doesn't | Sidecar / `.md` desync; orphan log will tell you which | `cat .outl/orphans.log` for the unmatched block ids |
| Two devices show different trees after sync | HLC tiebreak missed, or an op was dropped from a log replay | Replay the ops in actor order with a custom binary (see below); also run `/check-invariants` |

### Dump the op log

Each device's log is a plain JSONL file under `ops/`:

```bash
cat ops/ops-<actor-uuid>.jsonl | jq .
cat ops/ops-<actor-uuid>.jsonl | jq -r '.timestamp + " " + .op.type' | head
```

To replay a log into a fresh `MemoryStorage` and inspect the materialized tree, write a tiny binary under `xtask/` — there's already a pattern in `xtask/src/bin/gen-10k.rs`.

### Tracing

The libraries emit `tracing` spans at `debug`.
Run any binary with `RUST_LOG` to enable them:

```bash
RUST_LOG=outl_actions=debug,outl_core=debug cargo run -p outl-cli -- --workspace ./playground page list
RUST_LOG=outl_tui=debug,outl_md=info cargo run -p outl-tui -- --workspace ./playground
```

Spans of interest:

- `outl_actions::sync` — `SyncEngine` work loop, peer detection.
- `outl_core::log` — replay, append, lock acquisition.
- `outl_md::reconcile` — 3-level matching decisions.

### Doctor

```bash
cargo run -p outl-cli -- workspace doctor --workspace ./playground --json
```

Walks the workspace and reports: corrupted sidecars, orphan blocks, mismatched hashes, missing op log entries.
Run this before assuming the bug is in your patch.

---

## 8. Performance

### Hot paths (from [contributing.md](contributing.md#performance--hot-paths-only))

- `outl_core::tree` — every op apply, every tree walk.
- `outl_core::log` — every append, every replay.
- `outl_md::parse` / `render` — every `.md` read/write, every TUI buffer refresh.
- `outl_md::index` — backlink rebuild; scales with workspace size.
- `outl_tui` render loop — runs on every keystroke.
- `outl_actions::SyncEngine` work loop — every file event.

Anything outside those is a correctness conversation, not a perf one.

### Running benches locally

The criterion suite lives under `crates/outl-md/benches/` and `crates/outl-core/benches/`:

```bash
# Boot — the latency a user actually waits on. Four modes
# (replay_memory / replay_cold / replay_warm_index / snapshot) at
# three sizes; `10k` is what CI runs per PR.
cargo bench -p outl-core --bench boot
cargo bench -p outl-core --bench boot -- "10k"
```


```bash
# Whole suite (small + medium + large fixtures, sub-second each):
cargo bench -p outl-md

# Single bench:
cargo bench -p outl-md --bench parse
cargo bench -p outl-md --bench index -- "medium_"

# 10k-file xlarge (slow — minutes, not seconds):
cargo bench -p outl-md --bench index -- \
  --warm-up-time 2 --measurement-time 10 --sample-size 10 "xlarge_"
```

Criterion writes `target/criterion/<bench>/report/index.html`.
Open it in a browser to compare a baseline against your change.

### End-to-end CLI bench

`xtask/src/bin/gen-10k.rs` builds a 10k-page payload; `hyperfine` measures CLI wall-clock.
The exact recipe lives in `.github/workflows/bench.yml` `bench-cli-xlarge` if you want to reproduce locally.

### Composite-write diagnostic bench

`crates/outl-actions/tests/composite_write_bench.rs` is an `#[ignore]`d, non-criterion test.
It times the two write shapes the MCP / batch surface uses most (page create + forest + properties, full page replace) with and without an outer `Workspace::begin_batch()`.
It's a diagnostic baseline, not a CI gate — run it manually when touching the batch persistence path:

```bash
cargo test -p outl-actions --release --test composite_write_bench -- --ignored --nocapture
```

---

## 9. Where to ask

- **Bugs**: GitHub issues with the [bug report template](../.github/ISSUE_TEMPLATE/bug_report.md).
- **Feature requests**: GitHub issues with the feature template.
- **Security**: [SECURITY.md](../SECURITY.md).
  Do not open a public issue.
- **Design discussion**: open an issue with the `discussion` label, or a draft PR labeled `RFC`.
- **Direct contact**: the project maintainer is [@avelino](https://github.com/avelino).

Welcome aboard.
Read [contributing.md](contributing.md) before opening a PR — it's the policy this dev guide is the workflow for.

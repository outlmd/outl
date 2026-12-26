# CLAUDE.md — outl-desktop

Tauri 2 desktop client (macOS, Linux, Windows).
Solid + Tailwind frontend, Rust backend that **must stay thin** — every workspace operation delegates to `outl-actions`.

Feature-by-feature behaviour — what a surface shows, what a popup inserts, what a panel lists — is [`docs/desktop-ux.md`](../../docs/desktop-ux.md).
This file keeps the rules: why something is the way it is, and the regression each guard bought.

## Status

**Feature-complete v0**, with `desktop.yml` CI, signed bundles and the Homebrew cask on top.
Per-feature state is [`docs/client-parity.md`](../../docs/client-parity.md), which is generated.

## Layering

```text
outl-core      (CRDT, op log, storage trait)
outl-md        (.md parse/render, sidecar)
outl-actions   (workspace operations + SyncEngine, shared with TUI + mobile)
   ↑
outl-desktop   src-tauri/ (commands: parse args → outl-actions → render)
               src/       (Solid + Tailwind + @outl/shared)
```

## Hard rule

**This crate adds no business logic.**
Anything involving the workspace shape (edit, move, todo, journal render) delegates to `outl-actions` — root `CLAUDE.md` → "Shared logic" is the owner of that rule.
Same rule on the frontend: before writing a helper under `src/lib/`, check `@outl/shared` ([`crates/outl-frontend-shared/CLAUDE.md`](../outl-frontend-shared/CLAUDE.md)).
It owns the inline-token renderer, paste detection, ref autocomplete, the DTO types and the shared command wrappers.

**Do not hand-write a `#[tauri::command]` wrapper.**
Every purely-delegating command module here is a single macro invocation — `outl_tauri_shared::block_commands!(crate::state::AppState);` and friends — declared once in that crate's `wrappers/catalog.rs` so both clients get it.
Which stay hand-written (those needing more than `State<'_, AppState>`), why a client takes a whole module, and the parity test: [`outl-tauri-shared/CLAUDE.md`](../outl-tauri-shared/CLAUDE.md) → "One command surface, not two".

What this crate **does** own: path discovery, the desktop-only command surface, the Solid 3-pane frontend, and an `AppState` holding a `ProjectionWriter` for async `.md` + sidecar writes.
Plus the cross-platform `notify` FS watcher that signals the frontend when peer `ops-*.jsonl` files grow — what replaces the `NSMetadataQuery` dance iOS forces on mobile.
`run_code_block` is a **thin adapter**: the orchestration is `outl_actions::exec`, shared with mobile, so adding behaviour to `commands/exec.rs` is almost always a smell.

## Layout

The frontend / `src-tauri` file tree (which component owns what, where each `lib/*.ts` helper lives) is in [`docs/development.md`](../../docs/development.md#desktop-crate-layout).

Two parts of this client are reference rather than rule, and they live under `docs/`:

| Page | What it covers |
|---|---|
| [`docs/desktop-keybindings.md`](../../docs/desktop-keybindings.md) | How a keystroke resolves, group by group: the `action-handlers.ts` assembly, keyboard reach, undo / redo, inline markdown, paste, block-editor chords, vim parity |
| [`docs/desktop-page-surface.md`](../../docs/desktop-page-surface.md) | The `BlockRow.tsx` split, the sections below the outline and their loading rule, the cursor regions, the property editor, the history panel, `applyPageState`, the day clock, zoom, the task panel |

Read the matching one before editing those modules.

## First-run onboarding

`components/Onboarding.tsx` is the flow and `App.tsx` gates between it and `<AppShell />`; the two steps are in [`docs/desktop-ux.md`](../../docs/desktop-ux.md#first-run).

The "has the user onboarded" flag is a **per-install UI flag in `localStorage`** (`outl.onboarded`), **not** workspace state — it deliberately does NOT go through the op log.
It is intentionally not in `settings.json` either, since `settings.last_workspace` is the only first-run signal the backend tracks.
The **copy** lives in `@outl/shared/onboarding`, identical to mobile, and pairing is **not** reimplemented — `Onboarding` renders the real `<SyncPanel />`.

## "This page isn't syncing" banner

`<PageAheadOfLogBanner client="desktop" />` (`@outl/shared/warnings`) renders above the outline when `PageView.md_ahead_of_log` comes back set.
`aheadOfLogNotice` owns the copy; `client="desktop"` is what makes it name `outl reconcile --ahead-of-log`.
What the condition means and why it has to reach the user: [`docs/clients.md` → Surfacing a page that stopped syncing](../../docs/clients.md#surfacing-a-page-that-stopped-syncing).

`appState.mdAheadOfLog` is sticky per page (`stickyAheadOfLog`), because only the open commands carry the flag — a mutation reply would otherwise clear the banner on the user's first edit, the very action it warns against.
Sticky stops at `PageView.md_ahead_of_log_checked`: a reply that ran the check is authoritative both ways, so the next open after a reconcile clears the banner instead of leaving a healthy page marked broken.

## What a launch waits for

**The loading screen paints today's journal, not a spinner.**
`App.tsx` subscribes to `onPagePreview` before any `await` (the backend emits it before it opens the op log, so a listener armed after the theme round-trip would miss it on a fast workspace) and renders `<PreviewOutline />` in place of "Opening your workspace…".
The spinner stays as the fallback for a launch with nothing to preview, and a small line above the content is what stops the read-only state reading as a frozen app.
Rules the preview carries: [`docs/boot-performance.md`](../../docs/boot-performance.md).

The boot opener publishes the workspace, emits `workspace-ready`, latches `WorkspaceReady`, and stops.
The filesystem watcher, the iroh transport, the orphan reconcile and the snapshot refresh are registered on `outl_tauri_shared::FirstPaintGate` and start when the frontend reports `first_content`.

`workspace_open::spawn_interactive_phase` is where that registration lives, and [`docs/boot-performance.md`](../../docs/boot-performance.md) owns why each one waits.

**A failed open is an answer, not a wait.**
The opener calls `WorkspaceReady::fail` instead of logging and returning, and wraps its body in `record_panic`, so a panic is a failure too.
`wait_workspace_ready` still answers `false`; the `workspace_open_failure` command (`{ path, reason }`) is what tells "failed" from "not yet".
`App.tsx` asks it when the wait ends and renders `WorkspaceOpenFailed.tsx`, which never spins forever on a failed open (#717).
Its two buttons:

- **Try again** calls `retry_workspace_open`, not `set_workspace`.
  `set_workspace` is the picker's and `create_dir_all`s a missing folder, so a retry on a moved folder would open an empty workspace there and repoint `last_workspace` at it, which looks like the notes were wiped.
  `retry_workspace_open` refuses a missing folder with the opener's own sentence (`missing_folder_failure`) and otherwise goes through the full switch.
- **Choose another folder** is the normal `switchWorkspace` picker.

A later successful `publish()` clears the recorded failure.
The wording is `@outl/shared/boot`'s and shared with the phone; the user-facing page is [`docs/desktop-troubleshooting.md`](../../docs/desktop-troubleshooting.md).

Four things in this crate that are easy to undo:

- **`setup` arms the gate's deadline (4 s), and must keep doing so.**
  The painted signal comes over IPC; a webview that fails to load leaves it unsent, and without the deadline this window would sync with nobody and say nothing.
- **Deferring the watcher opens a window, and the fix is to ask the log, not to start earlier.**
  A watcher only reports what happens after it starts, so the `fs_watcher` job asks `ops_watermark::read_needed` once it is up and emits a single `peer-ops-changed` when a peer appended in between.
- **`App.tsx` waits instead of polling.**
  The 500 ms `setInterval` is gone; `waitWorkspaceReady` resolves when the opener publishes. The loop around it keeps the old ~20 s budget and still calls `refresh()`, because a rejected wait (an older backend) has to fall back to asking.
- **`window_paint::window_background` repaints the native window from the theme on disk.**
  `tauri.conf.json`'s static `backgroundColor` covers the brand default; this is what stops a light-theme user opening outl with a dark rectangle. It **cannot** resolve `mode = "auto"` (the OS appearance setting is the webview's question), so `auto` takes the dark side and `index.html`'s cached-palette script corrects it one frame later.
  **`tauri.windows.conf.json` mirrors the window entry**, and `webview_boot`'s parity test fails when it does not.
  **`tauri.macos.conf.json` mirrors it too**, plus the window chrome keys (overlay title bar, `transparent`, `windowEffects`).
  `tests/window_chrome_config.rs` fails when the two entries differ by anything else, and when `app.macOSPrivateApi` and the `macos-private-api` Cargo feature disagree.
  The private-API flag lives in the base config on purpose: the Tauri CLI rewrites the `tauri` dependency's features from the config it reads, and on Linux it would strip a feature only the macOS file asked for.
  A transparent page is only safe where the material exists, so `styles.css` goes transparent under `data-window-chrome` and nowhere else; `index.tsx` sets the mark before the first render.
  It also waits for the shell's sidebar (`:has([data-outl-region="sidebar"])`): the loading screen, the workspace picker and onboarding have no tinted region, and theme text on the bare material is unreadable when the OS appearance and the theme disagree.
  The drag strips need `core:window:allow-start-dragging` and `allow-internal-toggle-maximize` in `capabilities/default.json`, which `core:default` does not grant; `capabilities.test.ts` pins both.

The four marks the frontend reports (`html_parsed` in `index.tsx`, `theme_applied` after `installTheme`, `first_content` off whichever cold-start target won, `interactive` at the end of `AppShell`'s mount) are `@outl/shared/boot`'s.
`first_content` rides the deep-link and open-file paths too, and fires even when the target **failed**: the shell is mounted and the error is on screen, so holding the mark back would hold sync behind a state nothing resolves on its own.

## Theme tokens

`applyPaletteToRoot` (`@outl/shared/theme`) writes only the canonical `--color-outl-*` namespace, and `src/styles.css`'s `@theme` block declares only that one.
The legacy `--color-ios-*` / `--color-iosd-*` set is gone, which is what stops the OS appearance setting from changing markdown block elevation through Tailwind's `dark:` variant (invariant 13, RFC 0022).
Details: [`docs/theming.md`](../../docs/theming.md#desktop-css-custom-property-namespaces).
`commands/theme.rs` is a thin wrapper over `outl_tauri_shared::commands::theme`, so mobile registers the identical two commands rather than hardcoding palette values.

## Running and tests

Dev + bundle commands, why Vite runs on port 1421, and what a terminal-launched dev build logs: [`docs/development.md`](../../docs/development.md#desktop-tauri-2).
Test layers, tooling and the frontend suites: [`docs/development.md`](../../docs/development.md#per-client-test-suites).

## Reminders (`remind::`)

`<RemindersPanel />` lists them, `set_block_remind` authors a rule, `<AppShell />` polls `deliver_due_reminders` every 30s.
Panel wiring, the chord choices and the `[reminders] enabled` default: [`docs/reminders.md`](../../docs/reminders.md#desktop-outl-desktop).
The one rule here: **nothing about when a reminder fires is computed in the frontend** — the instants come from `outl_actions::reminders`, the labels from `@outl/shared`.

## Trust and polish

- The saved mark: `savedMarks` in `lib/store.ts`, written when `edit_block` resolves and rendered by `BlockRow` as a fading dot.
  Do not mark before the command resolves — the mark means "the op is on disk".
- **A `Full` cell in `outl_shortcuts::support` promises the action, not a chord.**
  `CopyBlockRef` / `CopyBlockEmbed` therefore ship twice: as handlers in `lib/clipboard-handlers.ts`, and as rows of the row's native right-click menu (`lib/block-menu.ts`, opened by `BlockRow.tsx` through `lib/native-menu.ts`).
  Both paths call the same command through the same `copyBlockHandleToClipboard`, so a row and a chord cannot drift: add a row to `blockMenuRows`, never a second copy of the round-trip.
  Labels come from `@outl/shared/context-actions`, the table mobile's sheet reads too, because one action with two labels reads as two actions ([`docs/desktop-ux.md`](../../docs/desktop-ux.md#right-click-menus-are-the-oss)).
  **`lib/context-menu-guard.ts` is the only code that cancels a `contextmenu`**, installed in `AppShell`.
  A component opens its menu and leaves the event alone; a second `preventDefault` is a second opinion about when the webview's menu may show.
  Cancelling it also takes the webview's Copy away, so where no app menu opened (`nativeMenuRequests` did not move) and the user right-clicked text selected in an `.outl-selectable` element, the guard opens the OS menu with the predefined Copy row itself.
  **Every OS clipboard read and write goes through `lib/os-clipboard.ts`** (the clipboard plugin, backend `arboard`); `navigator.clipboard` is not used.
  The web API is gated on a user gesture in WKWebView: a write after an IPC round-trip was refused and the refusal swallowed, so `yy` copied nothing.
  The module keeps one queue for both directions, so a `p` right after `yy` waits for the yank's write, and it rejects instead of swallowing, so a caller hands the failure to `deps.setError`.
  `capabilities/default.json` grants `allow-read-text` and `allow-write-text`; a missing one fails only at runtime, so `capabilities.test.ts` pins both.
- **A copy goes to the OS clipboard; only a cut stays in the app.**
  `appState.blockClipboard` holds a pending cut and nothing else, and `p` / `Cmd+V` with no cut armed paste the OS clipboard through one function, so the two chords cannot paste different things.
  After a Visual `y`, `lib/yank-echo.ts` swallows one more plain `y` (and a held `y`'s repeats), because a vim hand types `yy` and the stray `y` would otherwise eat the `p` after it.
- Focus mode is the catalog's `ToggleFocusMode` (`Cmd/Ctrl+Shift+F`, rows in `outl-shortcuts/src/defaults/focus.rs`), handled in `lib/speed-handlers.ts` like any other chord.
- Find in page is three files: `lib/find-session.ts` (the origin and the three ways out, a module signal and not a `*Open` store field, so `togglePanel` cannot open a bar with nothing to restore), `components/FindBar.tsx` (query, matching, preview, keys) and `lib/find-paint.ts` (CSS Custom Highlight API).
  It opens on `Cmd/Ctrl+F` (`Global`) and on a plain `/` in Normal, both catalog rows the dispatcher resolves: no key is matched here, and a `/` in a textarea never reaches the lookup (`lib/find-slash.test.ts`).
  **Matching is `@outl/shared/find`**, the declared mirror of `outl_md::find`: never a second matcher here.
  **One walk per keystroke over `unwrap(visibleRoots())`**, re-run on `outlineRevision` (bumped by `setOutline`, the one outline writer) rather than subscribing to every block.
  **Hits are held by block id**, never by position: a reload under the open bar is what made the TUI unfold the wrong block.
  **The input `stopPropagation`s every key**, so the window dispatcher never sees them, and therefore never `preventDefault`s them either: the bar's own `preventDefault` on `Cmd/Ctrl+F` is what keeps WebView2's find box away while the bar has focus, and `Ctrl+F inside the bar is kept from the webview too` pins it.
  **`openFind` does nothing while a modal is up**: `FindInPage` is `Global`, so it reaches the dispatcher from the picker's input, and the bar (`z-30`) would mount under the backdrop (`z-50`) and take its focus.
  **A step repaints only the current hit**: `paintHits` scans the row bodies once per match, `paintCurrent` touches no DOM.
  **`Esc` while the blur's commit is in flight waits for it**: the commit closes the editor when `editBlock` resolves, so re-entering before that would be undone.
  The bar and the batch toolbar share `components/FloatingBar.tsx`, the one shell `DESIGN.md` names.
  The page-change close is keyed through `createPageKey`: a mutation reply assigns a fresh `PageMeta`, and an unkeyed `on()` closed the bar on it.
  What it does for the user: [`docs/desktop-ux.md` → Find in page](../../docs/desktop-ux.md#find-in-page).
- Mouse block selection is `lib/block-drag-select.ts`, wired on the outline scroller in `OutlineView.tsx`.
  It writes the Visual range (`visualAnchorId` + `selectedBlockId` + `mode = "vim-visual"`) and nothing else, so every Visual op and `Cmd+C` work on a dragged range unchanged.
  **Do not add a second "selected blocks" field for the mouse.**
  The `onStartEdit` wrapper asks `allowEdit(id)` first: a click ending a text selection, a block drag or a Shift+click opening the textarea would throw the selection away.
  Only a selection touching that block's row vetoes it, because html is `user-select: none` and pressing a control does not clear a selection left in another block.
  **A yes leaves Visual.** A press inside the range keeps it so a drag can start there, but `detectMode` checks Visual before focus, so an editor opened under it sent every key to the range ops (`d` deleted the range being typed in).
  Only ids in `flattenVisible(visibleRoots())` (the rows on screen, so a zoom into a collapsed block still counts its children) and outside `[data-backlink-row]` count, the rule `extendVisualRange` keeps for the keyboard.
- **The webview never answers a browser key.**
  `lib/browser-guard.ts` is a capture-phase `keydown` listener, installed in `AppShell` next to `installMouseNav`, that calls `preventDefault` on the chords in `lib/browser-guard.chords.json` (reload, print, devtools, `Alt+←`, …) and on `auxclick` for mouse buttons 3 / 4.
  It **never** calls `stopPropagation`: the dispatcher still runs the chord or shows the nudge.
  The table is the catalog's wire `Chord` shape so `src-tauri/tests/browser_guard.rs` can read it against `default_bindings()`: a guarded chord bound to an action the desktop does not perform fails, because the dispatcher leaves that key to the platform on purpose.
  Devtools rows are released in a dev build; `Alt+←/→` are released inside a text field, where macOS moves by word.
  Never add `Cmd/Ctrl+A`: select-all is `SelectAllBlocks` and the field's.
  On Windows release builds `webview_boot/accelerators.rs` also turns off WebView2's accelerators through `with_webview`, since Tauri has no config for it.
- Motion, focus mode and the first-run tips come from `@outl/shared/polish`: [`docs/desktop-ux.md`](../../docs/desktop-ux.md#motion-focus-mode-first-run-tips).

## Graph view

`components/GraphPanel.tsx` is the eager shell (header, side list, states) and `src/graph/` the lazy canvas.
What the user can do is [`docs/desktop-graph-view.md`](../../docs/desktop-graph-view.md), and the layout is in [`docs/development.md`](../../docs/development.md#desktop-crate-layout).

- **It never writes.**
  A node opens through `openExistingPage`, never `openPageBySlug` / `openJournalFor` / `openRef`, which create a page that is not there (a peer can delete or rename it after the snapshot); `GraphPanel.test.tsx` pins the client side, `outl-tauri-shared/tests/open_existing_page_command.rs` the command.
- **Nothing about a link is decided here.**
  Edges, `tag`, the local graph and hiding journals come from `graph_snapshot` (`BacklinkIndex::page_graph`, `PageGraph::neighborhood`, `PageGraph::without_journals`).
  Journals are dropped before the walk: filtering the reply afterwards left pages reached only through a hidden day as unlinked dots.
  `graph/filter.ts` only counts what is drawn and orders the list.
- **It is the lowest modal.**
  `AppShell` mounts it before every other `z-50` overlay, so the picker or Settings opened over it paints on top instead of taking keys invisibly behind it.
- **It is an overlay for keys.**
  `detectMode` says so while `graphOpen` is truthy, and the card stops every key without Cmd / Ctrl / Alt, so `o` or `d d` never reach the page behind it; a row handles its own Enter, which the dispatcher would cancel.
- **`LABEL_CAP` bounds labels in both modes**, lit neighbours included: depth 3 or a hovered hub is thousands of `fillText` per frame otherwise.
- **`graph_snapshot` runs only while the panel is open** — the resource's source is `undefined` while `graphOpen` is `false`, so boot, a page-list bump and a peer reload cost nothing.
- **`graphOpen` is `false | "global" | { focus }`, not a boolean**, so it is excluded from `PanelFlag` (`togglePanel` would write `true`) and opened through `toggleGraph`.
  Anything that asks "is a modal up" must test truthiness, not `=== true`: `find-session.ts`'s `modalOpen` did, and would have let `Cmd+F` open the find bar under the graph.
- **The canvas is a lazy chunk and the worker its own asset**; `diagram-chunk.test.ts` fails if either reaches the entry.
- **Colours are palette tokens only** (`lib/palette-vars.ts` for the canvas, `--color-outl-graph-*` classes for the list dots); `graph/no-hex.test.ts` fails on a literal.

## The `/date` picker

`components/block-date-pick.ts` is the state and the key map, `components/DatePickerPopup.tsx` the grid, and `BlockEditor` mounts both; what the user sees and the keys are [`docs/desktop-ux.md`](../../docs/desktop-ux.md).
`BacklinkRowEditor` reuses `<BlockEditor />`, so a backlink row has the picker too, and `BacklinkRowEditor.test.tsx` pins that.

- **Nothing about a date is computed here.**
  The text is `resolveInsertCommand(command, slug)` (`outl_actions::insert`), the cursor moves through `stepSlug` (`@outl/shared/date-picker`), and today is `appState.todaySlug`, never `new Date()`.
  Before the backend has answered today, the picker refuses on the status line rather than open on the machine's day.
- **Which row opens it is `isDatePickRow` (`@outl/shared/slash`), not the string `"date"`.**
  `block-suggest.ts` passes `datePicker: true` to `buildSlashUniverse`; dropping it hides the row again.
- **`datePick.handleKey` is the first statement of `handleKeydown`.**
  Below the move or paste chord, an arrow would move the block instead of the cursor.
  Keys it owns are `stopImmediatePropagation`ed, for the reason the Tab branch gives; any other key closes the picker and does what it always does.
- **The block is not committed while the picker is open, and `mousedown` is prevented on the whole popup**, not only on the days.
  A blur is a commit (`onBlur`), so a press on the label, a header, a blank cell or the hints would close the editor and the picker.
- **A pick lands at the textarea's caret when it starts, never at a caret stored by `begin`.**
  A click in the text moves the caret while the picker is open, and text typed during the resolve round-trip stays after the link.
  Esc closes the picker only: the `/date` token is already gone and the user keeps typing.

## Plugins

The effect layer, the toolbar and the view surfaces: [`docs/plugins.md`](../../docs/plugins.md) → "Desktop plugin surface".

Bootstrap and timers run on the shared plugin thread ([`outl-tauri-shared`](../outl-tauri-shared/CLAUDE.md) → "Background plugin runs").
`plugin_service.rs` grants `Capability::Bootstrap` and `Timer`, and its notifier emits `workspace-reconciled` only when a background run applied ops.
A background run never toasts.

## Logging

`run()` in `src-tauri/src/lib.rs` ignores `SIGPIPE`, probes the Windows webview runtime and the Linux display, calls `outl_telemetry::init`, then installs a `tracing_subscriber` fmt subscriber.

**The Windows probe comes before `init` on purpose**, so the crash reporter is not running on the path that exists to avoid a report.
`src-tauri/src/webview_boot.rs` owns both Windows boot failures: a missing WebView2 runtime, and a present runtime that times out handing Tauri a controller (OUTL-4).
Those, the sentences the user gets, and the rules that are easy to undo: [`docs/development.md`](../../docs/development.md#why-the-desktop-crate-has-windows-only-boot-code).
Both decisions are taken against traits, not `tauri::AppHandle` — the only reason either is testable off Windows, so do not inline them back.

**The Linux display check sits in the same place for the same reason** (OUTL-6).
`src-tauri/src/display_boot.rs` runs `gtk::init()` — the call `tao`'s `EventLoop::new` makes, and `expect`s on — and turns an `Err` into a message and `exit(1)`.
The `gtk::init` result decides, never `DISPLAY` / `WAYLAND_DISPLAY`: those only word the message, so `GDK_BACKEND=broadway` keeps working.
Calling it early is safe because `gtk::init` returns `Ok` at once when the main thread is already initialized, which is what `tao` then sees.

The subscriber writes through `outl_telemetry::BackendLog` (stderr via `lossy_stderr`, plus `outl-backend.log` in the OS log dir, rotated to `.1` past 5 MB) with `log_internal_errors(false)`.
`src-tauri/src/log_dir.rs` resolves that dir before the Tauri app exists, and the file has a different name from the plugin's `outl.log` so the two never share a writer.
A Mac app launched from Finder has no stderr to read, so without the file the sync, iroh and boot lines were lost (#710).
`log_dir::probe_log_file` runs before the plugin is built and leaves the `LogDir` target out when `outl.log` cannot be opened or rotated, with one message naming the path.
The plugin's setup returns that `io::Error` from `build()`, and the `.expect` turned it into a launch panic (OUTL-8).
The probe cannot see a directory that changes between the probe and `build()`, so the `.expect` stays for every other build error.
A closed stderr — a desktop launched with no terminal — must not panic, and `eprintln!` turns `EPIPE` into `failed printing to stderr`, including in the fmt layer's own error report.
The `EnvFilter` defaults to `info,outl_sync_iroh=debug,iroh=info` and honors `RUST_LOG`; what a terminal-launched dev build shows is in [`docs/development.md`](../../docs/development.md#desktop-tauri-2).
`src-tauri/src/log_bridge.rs` adds a layer that forwards `tracing` **WARN and ERROR** to the `log` facade, which `tauri-plugin-log` writes to its rotating file and the Webview console.
Without it a `tracing` event reached stderr only, and a Windows release build (`windows_subsystem = "windows"`) has no stderr, so a failed open left no trace (#717).
Only those two levels cross: `info` and `debug` from sync and iroh would be paid for on every sync round of every device for lines nobody reads there (invariant 15).
Stderr still gets everything.
A warning emitted before the plugin installs its logger is lost from the file.
Where the file is per OS: [`docs/desktop-troubleshooting.md`](../../docs/desktop-troubleshooting.md).
Init uses `set_global_default`, not `.try_init()`: `try_init` also claims the `log` slot, which `tauri-plugin-log` needs.

## Settings

Stored through `outl-config` at the shared global config path; the flat JSON DTO `settings.rs::Settings` hands the frontend, field by field, is in [`docs/desktop-ux.md`](../../docs/desktop-ux.md#settings-modal).

`settings.rs::restore_unmodeled_sections` lists only fields the modal does not own.
`[calendar]` is no longer one of them: the modal owns `journal_title_format`, `week_start` and `timezone`, so `into()` carries all three and a blank clears its key.
Restoring any of them from disk would make the modal's edit inert; a new `[calendar]` field must be modelled in `Settings` or restored there on purpose.
`update_settings` validates a **changed** timezone (`validate_calendar_change`, same changed-only guard as the title format) and refreshes `state.calendar.week_start` after every save; the timezone is restart-to-apply because `outl_actions::clock` is a first-call-wins `OnceLock`.
`config_path` is display-only like `managed`: `load` fills it and `update_settings` pins it.
**A new unmodeled config field omitted there will get silently dropped on the next modal save.**
`backlinks_order` is the same pattern from the other side: it rides the DTO as the `config.toml` **default**, and `save` restores it from disk so the modal cannot clobber it.
The live order is workspace state written by the dedicated `set_backlinks_order` command ([RFC 0683](../../docs/rfcs/0683-synced-backlinks-view.md)), and the desktop never hydrates its order from settings.
`managed` is one of those: it belongs to whoever installed the file (Nix/home-manager), so `restore_unmodeled_sections` restores it from disk and `update_settings` pins the DTO field to `outl_config::managed()` before storing — the client's `managed` value is display-only and can never reach the file. When set, `outl_config::save` is itself a no-op, `settings::load` carries the flag, and `SettingsModal` shows a notice and disables Save (the theme picker still previews live). See [`docs/nix.md`](../../docs/nix.md#declarative-config).

### Privacy: the crash-reporting toggle writes outside Save

`SettingsModal`'s **Privacy** section (RFC 0377) is the one row that does not live in `draft()`.
`[telemetry] enabled` is not in the flat `Settings`, and `restore_unmodeled_sections` puts the section back from disk on every save.
So routing it through Save would make the toggle inert, and dropping the restore would flip a user's opt-out back on with every unrelated save, because the default is `true`.
It reads `getTelemetryEnabled()` on every open and writes `setTelemetryEnabled()` on change, the same split the backlinks direction button has.
On open rather than `onMount`, because `AppShell` mounts it for the app's lifetime and another process can write the flag while the window runs (`outl telemetry off` in a terminal).
The switch moves only on the command's reply: an optimistic flip that fails to save leaves a checkbox reading "off" over a reporter that is still on.
The words are `CRASH_REPORTS_SETTING` (`@outl/shared/onboarding`), never written here.

**This section is where a user *looks*; it is not where they are *told*.**
Reporting is on by default, so a disclosure that lives only here reaches only the curious.
The proactive half is `<CrashReportsNotice />` (`@outl/shared/polish`, RFC 0377 §6), mounted at the **shell**, not above the outline, because per page it would re-run its dismissed check on every navigation.

## Peers

`commands/peers.rs` carries no business logic: `outl_sync_iroh::PeersStore` owns the store, and `peers.json`'s per-graph location is in [`docs/desktop-ux.md`](../../docs/desktop-ux.md#paired-devices).
`outl_sync_now()` just calls `Arc<dyn SyncTransport>`'s trait method — the trigger behind Refresh ([panel](../../docs/desktop-ux.md#sync-panel)).
What that pass actually does: [`outl-sync-iroh/CLAUDE.md`](../outl-sync-iroh/CLAUDE.md) → "Force-sync trigger (`sync_now`)".

The always-visible capsule dot ([states](../../docs/desktop-ux.md#sync-status-dot)) and the panel's derive reachability from the same `peersOnline` (`@outl/shared/peers`) mobile uses.
**Do not add a second reachability path**; `peersOnline` is the one owner.
The same module owns the state built on top of it — `syncState` (checking / online / offline / syncing), `syncStateLabel`, `syncStateColor` and the `<SyncDot>` glyph — because it did not, and the two clients had already drifted: this one started dim on `null` and mobile started orange on `false`, so a phone claimed "offline" over a probe that had not answered yet ([#575](https://github.com/outlmd/outl/issues/575)).
`<SyncIndicator />` keeps only the chrome: the button, the click-to-sync pass, the right-click into Settings, and the "last synced" half of the tooltip.
**The button's `aria-label` says what pressing it does, never what the dot shows** — `<SyncDot>` is the live region that announces the state, and putting it in both reads it out twice on every change.
When adding a control to the top-right capsule, keep it in the same order as mobile's top bar.

### When this window does not hold the device endpoint

A device binds **one** iroh endpoint, and a lease decides which process gets it — not being the GUI ([`outl-sync-iroh/CLAUDE.md`](../outl-sync-iroh/CLAUDE.md) → "One endpoint per identity, elected not assigned").
So the desktop can run with `iroh_transport` / `iroh_pairing` empty while sync works fine through the shared `ops/` dir; a co-resident `outl mcp serve` that started first is the ordinary case, since Claude Desktop launches it at login.

`iroh_sync::no_endpoint_reason()` separates why those slots can be empty, because the cases deserve opposite answers.
`P2pDisabled` is the user's opt-out, `HeldByAnotherProcess` lost the election, `Unavailable(why)` could not arbitrate the lease or failed to build the transport.
It is rewritten on every `wire_iroh_transport`, so a workspace swap that wins the endpoint clears the previous warning.
Only `P2pDisabled` refuses to pair; collapsing the others into it told a user whose transport failed to build to switch on a setting that was already on.

- **Pairing** falls back to the CLI's one-shot `host_pairing` / `join_pairing`, which bind their own endpoint and close it before returning.
  For those seconds it **does** take the relay route from the lease holder.
  Accepted deliberately: pairing is rare, user-initiated and short, the holder recovers when the one-shot closes, and the alternative is a user who cannot add a device at all.
  It is not a precedent — no other path in the GUI may bind an endpoint.
  With P2P simply **off** (`transport = "file"`) pairing is **refused** instead, because binding there would override the setting the user picked.
- **Refresh** returns an error naming the reason rather than an `Ok(())` that did nothing.
  The silent no-op was the actual defect: the dot stays orange, Refresh appears to work, nothing says why.
  `transport = "file"` stays a quiet no-op — the user's own choice is not a degraded state.
  It also **re-runs the election** first (`retry_endpoint`): the recorded reason is a snapshot of login, nothing here notices the holder exiting, so without that the window would explain a dead process all session.
  It re-contends only from `HeldByAnotherProcess` / `Unavailable` — `P2pDisabled` is a setting rather than a race, and a `None` reason with no transport means the boot opener has not wired yet and a second pass would race it for the same lease.

**Still missing:** the status dot cannot tell "every device is offline" from "another local process holds the endpoint".
Teaching it that state means changing `PeerStatusDto` in [`outl-tauri-shared`](../outl-tauri-shared/CLAUDE.md), not a desktop-local patch, because `peersOnline` is the one owner of reachability on both clients.
Until then the Refresh error is the only surface that explains it.
Note this is **not** what kept the dot orange on a window that did hold the endpoint: that was the responder recording nothing, fixed in `outl-sync-iroh` ([#575](https://github.com/outlmd/outl/issues/575)).

### `reload_workspace` offloads the replay off the IPC thread

The desktop command is a thin caller of `outl_tauri_shared::reload_workspace_into`.
That owns the offload, the publish-only-what-it-cannot-have-dropped retry, and why both exist: [that crate's CLAUDE.md](../outl-tauri-shared/CLAUDE.md) → "A reload publishes only what it cannot have dropped".
Only the cheap tail — history invalidation, the `Mutex` swap, the reconcile spawn — runs on the command thread here.

## "Open With → outl" (`.md` / `.txt` from the OS)

`src-tauri/src/open_with.rs` is the plumbing and all this crate adds, alongside `bundle.fileAssociations`' deliberate `role: "Viewer"` + `rank: "Alternate"`.
The namespace, the re-open rule, the refusals and the three delivery paths belong to `outl_actions::open_with` and [`docs/client-outside-the-app.md`](../../docs/client-outside-the-app.md#opening-a-file-from-the-os-open-with--outl).

Three things a contributor will trip on:

- **`RunEvent::Opened` is also where `outl://` deep links arrive on macOS.**
  `file_path_from` keeps only `file://`; without that filter a deep link would be navigated twice — once by the `deep-link` plugin, once here.
- **"Is the frontend listening" is a flag the frontend sets, never inferred, and it comes back down.**
  `setup` creates the main window inside `build()`, before the event loop starts, so *every* `RunEvent::Opened` sees a window.
  An earlier version read that as "warm" and emitted every cold-start file into a webview that had not mounted; the emit was lost and the app silently opened today's journal instead of the file the user double-clicked (issue #98).
  `take_pending_open_file` marks the flag and `AppShell` subscribes before calling it; both paths go through `route`, warm ones included, since a slow boot keeps the loading screen up long after the process is "running".
  `on_page_load` clears it again on `PageLoadEvent::Started`: a reload takes the listener with it while the process keeps running, and a latch that only goes up tells the same lie one layer in.
  `onMount` drains the open-file and deep-link buffers together — the deep link wins when both are set, but the other drains anyway, so an unread target cannot replay later.
- **`PendingOpenFile` is managed on the `Builder` (`open_with::install`), never inside `setup`, and every lookup goes through `open_with::pending`.**
  macOS can deliver `RunEvent::Opened` before `setup` finishes, and `Manager::state` panics on an unmanaged type (OUTL-5).
  `pending` uses `try_state` and logs, so an OS event costs one file at worst.
  Net: `a_file_routed_before_setup_runs_is_buffered_not_a_panic`.
- **`run()` is `.build(…).run(|app, event| …)` now, not `.run(generate_context!())`.**
  The event callback is the only place `RunEvent::Opened` is reachable.
  Do not collapse it back.

## Application menu

`src-tauri/src/menu.rs` builds the native menu on **macOS only** (`menu::install`, a no-op elsewhere).
Tauri's default menu is macOS-only, so Windows and Linux had no menu bar before; installing one there would be new chrome.
On macOS the default's File menu had only "Close Window" while Settings pointed users at "File → Switch Workspace…".
Windows and Linux switch from the **Switch…** button in `SettingsModal.tsx`, which calls the same `switchWorkspace`.
Behaviour and the frontend half: [`docs/desktop-ux.md`](../../docs/desktop-ux.md#switch-workspace--file-menu-macos-and-settings-button).

- **The Rust side only emits `menu://switch-workspace`.**
  The dialog, `set_workspace` and the store reset are `lib/switch-workspace.ts`, so no workspace logic sits behind a menu click or a button.
- **`build` and `on_event` are `cfg(target_os = "macos")`; `action_for` and the constants are not**, so Linux CI still runs `menu.rs`'s tests.
  Do not add a Windows / Linux branch to `build`.
- **It replaces the default menu, so it has to carry what the default carried.**
  The Edit items are what route `Cmd+C` / `Cmd+V` / `Cmd+A` to the webview; dropping them breaks text editing.
  A new predefined item belongs in `build`, not in a second menu.
- **Edit → Select All is a custom `MenuItem` (`CmdOrCtrl+A`), the one Edit item that is not predefined.**
  `PredefinedMenuItem::select_all` sends `selectAll:` to the webview, and outside a text field that selects the whole window as page text.
  Ours emits `menu://select-all`; `lib/select-all.ts` selects the focused field's text, or runs `SelectAllBlocks` when no field has focus, and does nothing under an overlay.
  `installShortcuts` registers that listener with the same handler map the `Cmd/Ctrl+A` chord uses, so the menu and the key cannot select different things.
  Do not swap it back to the predefined item: that is the web-page select-all the native-feel work removed.
- **The label is written twice** (`SWITCH_WORKSPACE_LABEL` and `switchWorkspaceHint` in `lib/switch-workspace.ts`); `menu.rs`'s test pins the Rust side.
  The hint must not mention a File menu off macOS.
- **No chord, no palette row.**
  Either needs an `Action`, and an `Action` needs a verdict from every client in `outl_shortcuts::support`.
- **A click resolves to a `MenuAction` and nothing else happens in `menu.rs`.**
  `Emit` hands off to the frontend, `ShowAbout` to `about.rs`, `OpenUrl` to the opener plugin.
  `action_for`'s tests are what stop a new item shipping as an enabled row that does nothing.

### About window and the Help menu

Both macOS-only; what they show is [`docs/desktop-ux.md`](../../docs/desktop-ux.md#about-window-and-the-help-menu-macos), and the gap on the other clients is `Capability::AboutAndSupport`.

- **`src-tauri/src/links.rs` owns the project's outbound links** (id, label, URL).
  The Help items are built from it, a click resolves back through it, and `src/lib/links.ts` is a mirror pinned by `the_frontend_mirror_matches_this_table`.
  Never write a URL or a label in a component: About and Help are two surfaces for one fact.
- **About is a window, not a modal, and not `PredefinedMenuItem::about`.**
  The predefined item opens AppKit's panel, where no link is clickable.
  A modal is the smaller change and the wrong one: `<AppShell />` mounts only once a workspace is open, so About would be dead during the boot replay and on the first-run picker.
- **`src/index.tsx` branches on `?view=about` first, and reports no boot mark.**
  The four marks measure the app's cold start; a second window reporting `html_parsed` lands in that budget as a launch nobody made.
- **`capabilities/about.json` is scoped to the window by label**, narrower than the main window's on purpose.
  A label that stops matching `ABOUT_WINDOW_LABEL` is silent: every command the window calls is denied, which reads as an About screen stuck loading.
  `the_capability_file_scopes_this_window` is the net.

## Capture from outside the app (RFC 0363)

`drain_capture_inbox` plus `AppShell`'s `installForegroundRefresh` (`@outl/shared/capture`) land a line `outl capture` left in `<root>/.outl/captures/`, on mount and on every return to the foreground.
That is the whole story: outl registers **no** Service, menu bar item or global hotkey that writes one, which is why `CaptureOutsideTheApp` is `Partial`.

**The refresh is skipped while the user is in a block**, for the reason `onPeerChange` defers a peer reload: re-applying a view re-materializes the outline under the cursor.
The capture is in the op log either way, so the next refresh shows it ([`UX.md` → Never block a keystroke](../../UX.md#2-never-block-a-keystroke)).

## Deep links (`outl://`)

The scheme contract, the shared `outl_actions::parse_deep_link` parser, and this client's warm / cold wiring live in [`docs/deep-links.md`](../../docs/deep-links.md#desktop-wiring-outl-desktop).
The cold-start buffer, the parse and the warm dispatch are `src-tauri/src/deep_link.rs` (lifted out of `lib.rs` unchanged when that file crossed the size ratchet).
`outl://daily/…?append=…` is the one kind that proposes a write: `deep_link::payload_for` parks it in `AppState::pending_link_append` and the payload (`daily-append`) carries only a nonce.
The user confirms in `<ConfirmDialog />` (`lib/deep-link-append.ts` maps the shared `runLinkAppend` flow onto it; the wording is `@outl/shared/api/link-append-flow`'s, and `detail` renders as plain text), and the three `deep_link_append_*` commands take that nonce and no markdown.
One thing bites every time, and it applies to "Open With" too: **testing on macOS needs a bundled, installed app**.
LaunchServices only registers `outl://` and reads `CFBundleDocumentTypes` from the built bundle, so `cargo tauri dev` never sees either.

## When you're done

1. `cargo fmt && cargo clippy -p outl-desktop --all-targets -- -D warnings && cargo test -p outl-desktop`
2. `bun --filter outl-desktop test` (Vitest)
3. `cd crates/outl-desktop && cargo tauri dev` — smoke open in a real window, click the parts you touched.
4. If you touched `@outl/shared`, also run `bun --filter outl-mobile test` to confirm paridade.
5. If you changed what a surface *does*, update [`docs/desktop-ux.md`](../../docs/desktop-ux.md) in the same change.

### Journal stream rules

- **A stream day is a page.** In stream mode `OutlineView` does not mount the pinned `PageHeader`; each day renders its own inline (`StreamDay` takes it as a render prop). The focused day gets the actionable one, the rest `readOnly`, `placement` `first` / `next`. There is no "Back to <day>" on the desktop.
- **The property band scrolls with its page.** A single page mounts `<PageProperties />` inside the scroller, never in the pinned header, where an expanded form covers the outline. The arrows' handler sits on `<main>` there, the only ancestor holding every stop (#774).
- **The day heading is pinned.** The eyebrow + title of `PageHeader` (`placement` `first` / `next`) is the `.outl-stream-pin` unit; the header and the `data-stream-day` wrapper are `display: contents` so the unit sits directly in the day's `<section>` and sticks inside it. Nothing may scroll to the wrapper (no box) or to the pinned unit (a no-op while stuck): `scrollToFocusedDay` and `ensureFocusedVisible` target `[data-stream-section]`. Keep the property band outside the unit, and keep the section's top padding (`pt-5` / `pt-1`) plus the unit's `pt-11` equal to the old `pt-16` / `pt-12`, or the layout battery sees every row shift.
- **Keys cross days.** In Normal mode `j` / `k` and the arrows past a day's last or first row (backlinks included) call `stepInStream` with a landing, never `openJournalFor`, and add no history entry.

- **A reply is about its page.** Every async reply that applies a view goes through `applyViewIfShown` / `applyViewIfCurrent` (`lib/view-guard.ts`) or `createHandlerCtx`'s guarded `applyView`; a refused reply refreshes the unfocused day's snapshot instead of repainting the day left.
- **A plugin reply lands seconds late.** Every `pluginRun` / `pluginSyncHooks` / `pluginPageCommand` reply goes through `applyPluginReply` / `applyPluginView` (`lib/view-guard.ts`): notifications and errors always show, the view applies only if its page is still open and no block is being edited (otherwise `takeDeferredRefresh` makes `<AppShell />` re-read the page when the edit ends). Chords, slash rows and the palette run through `lib/plugin-run.ts`, which ignores a repeat of a command still in flight.
- **Stream steps are re-checked after every await** (`stepInStream` returns `"stale"`).
- **A peer reload refreshes snapshots** (`refreshSnapshots` in `lib/stream-peer.ts`); a snapshot wins over the batch, so nothing else reaches it.
- **The held reconcile lives in the store** (`holdReconcile`), and `applyPageState` discards it.

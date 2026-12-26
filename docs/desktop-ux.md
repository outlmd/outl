# Desktop UX behaviour

How `outl-desktop` behaves, feature by feature, with the code that owns each behaviour.

**Using the app?** Start at [Using outl on the desktop](desktop.md), which is the task-oriented tour, then [Desktop settings](desktop-settings.md) and [Desktop troubleshooting](desktop-troubleshooting.md).
This page is the behaviour reference behind them: the rules, the reasons, and the component names a contributor needs.

Moved out of `crates/outl-desktop/CLAUDE.md`, which is loaded into the model's context on every session in that crate and had grown past the point where that is useful.
These sections are reference: you read one when you touch that feature, not every time you open the crate.
The rules a contributor must not break stayed in `CLAUDE.md`.

Its mobile twin is [`docs/mobile-ux.md`](mobile-ux.md), and the cross-client contract behind most of these surfaces is [`docs/clients.md`](clients.md).
Chords are [`docs/shortcuts.md`](shortcuts.md); which client performs which action is [`docs/client-parity.md`](client-parity.md), generated from `outl_shortcuts::support`.
Anything visual — colours, tokens, spacing, components — is specified in [`DESIGN.md`](../DESIGN.md).
The behaviour rules these sections are instances of are in [`UX.md`](../UX.md).

## Window and launch

The main window opens at 1280 by 800 with a 800 by 600 minimum (`tauri.conf.json`).
`tauri-plugin-single-instance` is the first plugin registered, so a second launch does not open a second window: it focuses the running one, and on Linux and Windows hands it an `outl://` URL or a file path from `argv`.
What a launch waits for, and what the loading screen shows, is in [`boot-performance.md`](boot-performance.md).

## First run

`App.tsx` decides between `<Onboarding />` and `<AppShell />`:

- **Returning user** — the workspace already opens at boot (`currentWorkspace()` plus `workspaceStats().ready`), so they go straight to `<AppShell />`.
  `refresh()` also sets the onboarded flag silently for them, so they never see the flow.
- **First run**, or a workspace folder that was removed — `<Onboarding />`.

The flow is two honest steps, no filler:

1. **Storage** reuses the existing `<WorkspacePicker />` (folder pick via `tauri-plugin-dialog` → `set_workspace`).
   On pick it fires `onWorkspacePicked`, which re-runs `App`'s gate, and advances.
2. **Sync**, optional, is the shared `SYNC_STEP` copy (`@outl/shared/onboarding`) plus the real `<SyncPanel />`, so the user can pair right there or skip.
   A single device is first-class.

Only the chrome is desktop-local; why the copy and the panel are shared rather than rebuilt is in [`crates/outl-desktop/CLAUDE.md`](../crates/outl-desktop/CLAUDE.md) → "First-run onboarding".

## Switch workspace — File menu (macOS) and Settings button

The native menu is built in `src-tauri/src/menu.rs` and exists on **macOS only**.
Tauri installs a default menu on macOS alone, so Windows and Linux never had a menu bar, and adding one there would be new chrome nobody asked for.
On macOS the default's File menu held only "Close Window", so the menu is built here instead.
It keeps what the default offered (the app menu, Edit with undo / redo / cut / copy / paste / select all, View, Window, and File → Close Window) and adds **File → Switch Workspace…** and **File → Import…** above Close Window, plus the **Help** menu described below.

**Settings → Workspace → Switch…** is the cross-platform route, and the only one on Windows and Linux.
It runs the same `switchWorkspace` flow as the menu item, and closes the modal once the workspace actually changed (not on cancel or failure: the draft still holds the old `last_workspace`, and Save writes it back).
The helper line under the path names the File menu on macOS and says only "Use the button to change." elsewhere (`switchWorkspaceHint`, which reads `@tauri-apps/plugin-os`).
Each time the modal opens it re-reads `last_workspace`, so a switch made through the menu does not leave a stale path on screen.

Clicking the menu item picks nothing in Rust; it emits `menu://switch-workspace`.
`AppShell` listens (`onMenuSwitchWorkspace`) and runs `switchWorkspace` (`lib/switch-workspace.ts`), the same function the Settings button calls:

1. A folder dialog titled "Switch outl workspace".
   Cancelling does nothing.
2. `set_workspace(path)`, the command the first-run picker calls.
3. The page, selection, backlinks and other slices tied to the old workspace are cleared, then today's journal of the new workspace is loaded.
   A failure lands on the error toast and leaves the current page on screen.

The menu item does nothing while `<Onboarding />` or the loading screen is up, because the picker is itself the screen then.
It has no chord and no palette row: both would need a new `Action`, which every client has to declare a verdict for ([`client-parity.md`](client-parity.md)).

Edit → Select All is outl's own item on macOS, not the system one.
With a text field focused it selects that field's text, with none focused it selects every block, and under a modal with no field focused it does nothing.
The system item would have selected the whole window, sidebar and header included.

## About window and the Help menu (macOS)

**outl → About outl** opens a real window, not AppKit's standard panel.
The panel shows an icon, a name, a version and a block of credits text, and nothing in it is clickable, so a user who hit a bug learned their version number and no way to act on it.

The window (`src-tauri/src/about.rs`) loads the shipped bundle at `index.html?view=about`; `src/index.tsx` branches on that query before it mounts anything and renders `<AboutWindow />` instead of `<App />`.
It is 380×460, fixed, centred, with the macOS title bar left empty so the content starts at the top.
A second click focuses the window already open rather than stacking a copy, and `Esc` or `Cmd+W` closes it.

It carries the brand mark in the theme's accent, the name, the running version, one line describing the project, the three links below, and "MIT licensed · Avelino and contributors".
The version comes from `getVersion()` and is simply absent when that read fails.
A placeholder build number would be worse than none: the version is the one fact this window exists to state correctly.

**Help** holds the same three links:

| Item | Opens |
|---|---|
| outl on GitHub | <https://github.com/outlmd/outl> |
| Report a Problem | <https://github.com/outlmd/outl/issues> |
| Sponsor outl | <https://github.com/sponsors/avelino> |

The table itself is `src-tauri/src/links.rs`, and it is the only copy.
The menu builds its items from it, and the click router resolves a clicked id back through it.
`src/lib/links.ts` is a mirror, pinned to it by `the_frontend_mirror_matches_this_table`.
So the two surfaces cannot name the same destination differently, and adding a row reaches both.

The window opens during the boot replay and on the first-run picker too.
That is the reason it is a window and not a modal inside `<AppShell />`, which only mounts once a workspace is open.
Those are the two moments a user most wants a version number and an issue tracker.
`capabilities/about.json` scopes it to exactly what it does: read the version, close itself, open an `https://` URL.
Nothing in it touches the workspace.

Windows and Linux have neither surface, for the same reason they have no menu bar.
The gap is recorded as `Capability::AboutAndSupport` across the three clients in [`client-parity.md`](client-parity.md).

## Chrome capsules, status bar, help and quick capture

`components/ChromeToggleBar.tsx` mounts two fixed capsules at the top of the window, both with `outl-focus-hide` so focus mode removes them.

- **Top-left, `role="toolbar"` labelled "Window":** the sidebar toggle (mirrors `Cmd/Ctrl+Shift+E`).
- **Top-right, labelled "Page and app", in this order:** Fold all (`zM`), Unfold all (`zR`), one button per plugin `toolbar-button` contribution, Trash, Reminders (`Cmd/Ctrl+Shift+R`), Plugins, the sync dot ([below](#sync-status-dot)), Focus mode (`Cmd/Ctrl+Shift+F`), Settings (`Cmd/Ctrl+,`).

There is no shortcuts-help button.
Help opens with `?` in Normal mode (there is no `Cmd/Ctrl+/` chord), and lists every binding of the catalog grouped by mode (Global, Normal, Insert, Visual, Overlay).

A button carries no business logic: it flips the same store signal the dispatcher flips, so button and chord cannot drift.
The active toggle is inverted to the accent colour.
`rovingKeydown` makes each capsule one keyboard stop, with arrows moving between its buttons.

The footer is `components/StatusBar.tsx`: a mode badge (NORMAL, INSERT, VISUAL, OVERLAY) coloured from the theme's `status_*` tokens, then hints for that mode.
The status line and the error toast share it.

Quick capture is a box (`components/QuickCapture.tsx`) over state in `lib/quick-capture.ts`.
Three doors open it: the in-app `Cmd/Ctrl+Shift+Space` (`Action::QuickCapture`), the same chord registered with the OS (`src-tauri/src/quick_capture.rs`, which emits `quick-capture://open` and brings the window forward), and an `outl://capture` deep link.
`Enter` appends the line to the end of today's journal through `create_block`, `Shift+Enter` breaks the line, `Esc` closes.
A failed write keeps the text in the box.
If another application owns the OS-wide chord, registration fails, is logged, and the app boots without it: the in-app chord, the palette and the deep link still work.

The palette is `components/Picker.tsx`.
`Cmd/Ctrl+P` opens it on pages, tasks, blocks and actions, in that order (`@outl/shared/palette`); a query starting with `>` lists actions only, and `Cmd/Ctrl+K` or `:` in Normal mode opens it already on `>`.
Block results need `BLOCK_QUERY_MIN` characters and arrive after the pages, debounced about 150 ms.
It also lists actions that have no chord at all, from `CHORDLESS_ACTIONS` in `lib/palette-results.ts` (today only "Export as Markdown"), and splits task hits (shared `taskState`) out of block hits.
`Enter` on a name that matches no page creates it through `open_ref`.

The sidebar (`components/Sidebar.tsx`) is hidden at launch (`sidebarOpen: false`, not persisted) while the backlinks section is unfolded (workspace state that syncs between devices, `outl-section-fold-backlinks`, default open).
Top to bottom: Search (opens the palette), Today, a month calendar (a dot per journal that exists, a ring on today, accent on the day on screen), Pinned (pages with `pinned:: true`, alphabetical) and Recent.
Recent lives in `localStorage` because "recent on this device" is the right scope and is not state that should converge.

The plugin browser (`components/PluginMarketplace.tsx`) searches, installs official plugins, and updates, enables, disables or removes installed ones.
A dot on the Plugins button means an installed plugin has a newer version ([Update](plugins.md#update)).
The backend owns the check and emits the list on the `plugin-updates` event; the client only renders it.
Updating asks first (`Update <name> to <version>?`, with the versions and a note that settings, secrets and stored data are kept), and a plugin's Settings panel starts with `Version <installed>` plus, when one is waiting, `<latest> available` and an `Update` button that runs the same flow.
The header has an `Update plugins automatically` switch, off by default and per device (`[plugins] auto_update` in `config.toml`); it applies only updates that ask for no new permissions.

## Sync status dot

`<SyncIndicator />` sits in the top-right capsule of `<ChromeToggleBar />`, right before Settings, so the mesh state is glanceable without opening Settings.

The capsule mirrors the mobile top bar (`outl-mobile/src/components/JournalChrome.tsx`): fold all, unfold all, plugin toolbar buttons, reminders, plugins, sync dot, focus, settings — same icons, same order.
Two things are desktop-only: Trash sits between the plugin buttons and Reminders, and Reminders is a header button here where mobile moved it to its bottom bar's Reminders tab (#364).
The sidebar toggle has no mobile twin either and sits alone top-left.
The sidebar pads its own top so the capsule never covers search, and the page header (`OutlineView`) pads its top the same way so the eyebrow's attach and history icons clear the right capsule.

Dot states: green when at least one device is reachable, orange when none are, dim while the first probe runs, and a spinner while a sync pass runs.
**The state, its sentence and its colour are `@outl/shared/peers`' `syncState` / `syncStateLabel` / `syncStateColor`, and the glyph is that module's `<SyncDot>`** — the same four states, decided once, for this client and mobile ([#575](https://github.com/outlmd/outl/issues/575)).
Reachability counts both directions: a device that can only dial *us* (a phone behind carrier NAT) is reachable, and the responder records it on every confirmed inbound exchange.
The tooltip shows the reachability state and when this window last saw a sync land (a finished pass, or a `peer-ops-changed`).
Clicking syncs now — `syncNow()` then `reloadWorkspace()`, the same pass as the Sync panel's Refresh — and clicks during a pass are ignored.
Right-click opens Settings → Sync.
It re-probes on a slow interval and immediately on `peer-ops-changed`.

## Sidebar — hover `×` to delete a page

`Sidebar.tsx`'s `<Row>` takes an optional `onDelete` callback; when it is provided, a `×` button appears on hover.
`handleDelete(p)` asks through `askConfirm` (`lib/confirm.ts`, drawn by `<ConfirmDialog />` with a destructive "Delete" button; `window.confirm` was the one dialog that could take no theme token), then calls `deletePage(slug)` (from `@outl/shared/api/commands`), applies the returned today's-journal view, and refetches the page list.
Journals are excluded, so only regular pages show the affordance.

The `g d` chord ("go delete", Normal mode) routes through the `DeletePage` handler and runs the same flow.
The backend is the shared `outl_tauri_shared::commands::page::delete_page` body, with no desktop-specific logic.

## Renaming and merging a page

**The page title is the rename door.**
Click it and it becomes an input, prefilled with the current name and selected, so typing replaces it.
Enter commits, Escape restores, and clicking away commits.
Submitting the name the page already has runs no command at all.
A **journal title is not clickable** and shows no affordance: its slug is its date, so the rename is refused, and offering a door only to refuse it is the defect rather than the guard.
The affordance is also absent while zoomed into a block, where the heading belongs to the block rather than to the page.

While the rename is in flight the title stays exactly where it is with a small pulsing dot beside it.
The outline and the editor are never disabled, unmounted or put in a load state.
A rename is a workspace-wide link rewrite, and none of that work is the page you are typing in ([`UX.md` → Never block a keystroke](../UX.md#2-never-block-a-keystroke)).

Two more page actions sit beside the sidebar's delete `×`: **Rename page...** and **Merge into...**.
Journals are excluded there too, so only regular pages show them.
All of them call the shared `outl_actions` functions through the `rename_page` / `merge_pages` Tauri commands, so every link to the page is rewritten in the same batch as the move ([RFC 0557](rfcs/0557-page-merge-and-rename.md)).
The dialog behind the sidebar's two icons is mounted at the shell rather than inside the sidebar, so it no longer depends on a panel that opens closed.

- **Rename** from either door offers the merge when the name is taken.
  Nothing is written yet, and a dialog asks whether to merge this page into the one that holds the name.
  Accepting runs the merge, cancelling leaves both pages as they were.
- **Merge into...** opens the page picker, which leaves out the page itself.
  It always asks for a confirmation before anything is written, because a merge has no undo.
- **Afterwards** the app opens the resulting page (the renamed one, or the merge target) and shows a summary toast: blocks moved, links updated, and one line per property both pages held with different values (the target's value is kept, the dropped one is named).

There is **no undo** for either action, and a merge in particular does not come apart.
The blocks stay under the target, the links stay rewritten and the old name stays as an alias: see [RFC 0557 → The opposite direction](rfcs/0557-page-merge-and-rename.md#the-opposite-direction).

The two actions have no chord on any client.
`Capability::PageRename` and `Capability::PageMerge` record the verdicts in [client-parity.md](client-parity.md): rename is missing in the TUI, merge is full on every client.
The warning about an alias that another page shadows (`alias_conflicts`) is deliberately not part of this change, so no GUI client shows it yet.

## Backlinks and nested pages below the outline

`components/PageSections.tsx` is what `OutlineView` mounts below the outline: `<InlineBacklinks />`, then `<NestedPages />` (`@outl/shared/namespace`, issue #275).

`InlineBacklinks.tsx`'s header direction button calls `setBacklinksOrder` to flip newest / oldest; `appState.backlinksOrder` hydrates at boot.
Contract: [`client-backlinks.md` → Backlinks order](client-backlinks.md#backlinks-order-issue-142).

### Backlinks fold and filter

Each of the three sections has a `▸` / `▾` header (`FoldHeader` from `@outl/shared/section-fold`), and a folded header keeps its count (`Backlinks · 312`).
The fold is one flag per section for the whole workspace, shared by every page, and it follows the user to the other devices ([RFC 0683](rfcs/0683-synced-backlinks-view.md)).
A peer folding Backlinks while the cursor sits on a backlink row moves the cursor to the last outline block.
`Cmd/Ctrl+Shift+B` folds or unfolds Backlinks.
Folded, `j` / `k` skip the rows; folding with the cursor on a row, or with a row editor open, saves the draft and moves the cursor to the last block of the outline.
Contract: [`client-backlinks.md` → Section fold](client-backlinks.md#section-fold-issue-683).

The Backlinks header also carries the filter, in this order: the count, a `loading…` mark, the filter chips, the filter button, and the order toggle.
Filtered, the count reads `Backlinks · 12 of 312 refs`.

- **Chips.**
  One per clause.
  An include chip uses the `selected` colours and an exclude chip is neutral with a leading "not ", so polarity never rests on colour alone.
  `destructive` is not used: an exclude is undone with one ×.
  The × removes the clause and moves focus to the next chip, else back to the filter button.
- **Popover** (`BacklinkFilterPopover.tsx`, anchored under the filter button).
  It fetches the candidate pages once when it opens and shows its own "Loading pages…" line while it waits.
  Type words and press `Enter` to add a text filter, `Shift+Enter` to add the same words as an exclude; a blank input adds nothing.
  The list below narrows with what you type, each row shows the label with its count at the right (journals included), a click includes the page and `Shift+click` excludes it, and `Enter` / `Shift+Enter` on a focused row do the same.
  `Escape` closes it and puts focus back on the button; a click outside closes it and leaves focus where the click landed.
  Every key typed inside it stays inside it, so no letter reaches the block dispatcher.
- **No page-level load state.**
  Changing a filter keeps the current rows until the reply lands, and the outline editor stays mounted.
  Two quick clicks both count: the second builds on the first.
- **A filter that drops the row under the cursor** moves the cursor to the first remaining row, or to the last block of the outline when none remain.
- **Zero matches** keeps the header and the chips and says "No backlinks match these filters. Remove a filter above to see more."
- **Keyboard reach.**
  The header is its own `data-outl-region="backlinks"`: `F6` reaches it, the arrows move between the fold toggle, the chips' ×, the filter button and the order toggle, `Enter` or `Space` presses one, and `Escape` returns to the outline.
  `F6` from inside it moves on to the next region instead of re-entering it.
  Nested pages and Mentions headers stay pointer-only, like their rows.

The scan lands after the first paint, so **the section is on screen only once it has rows**.
A first load draws nothing at all, and the section then appears once, complete, below the last block.
A page with no references never draws anything, so there is no placeholder to take away and no reserved gap left under the page either.
A **refetch** is the opposite case and keeps everything it has, marked `loading…` beside the count — that is the one moment the mark is owed, because the rows are up and about to change.
`lateSectionVisible` (`@outl/shared/outline`) owns that rule, the measurement behind it and what each case costs.

A backlink row is drawn by the outline's own `<BlockBody>`, so code fences (a `call:x` fence included, with its chip linking to the template page), tables, quotes, images, multi-line text and `![[page]]` expansion look as they do on the block's page, and clicks on a `[[ref]]`, `#tag` or link navigate.
The **Run** button works from the row: it runs on the source page, the open page does not switch, and the `> **result:**` children appear under the row.
Property chips are read-only in a row; edit the block's text to change one.
A row with children shows the outline's fold chevron, and it (or the outline's fold chord on the focused row) folds the **source** block, so the fold syncs and shows on its own page.
Contract: [`client-backlinks.md` → A row is drawn by the outline's renderer](client-backlinks.md#a-row-is-drawn-by-the-outlines-renderer).

A backlink row carries its own `▢` / `▣` / `•` indicator ahead of the text.
Clicking the indicator toggles the **source** block's TODO without leaving the page.
They are two buttons in one flex row, so the gestures cannot collide.

**Clicking the text edits the block in place**, in the same editor the outline uses — the chords and the four autocomplete popups come with it.
The two paste routes do not: they live in `commands/block.rs`, where a stale block id is re-targeted, which is the recovery `edit_backlink_block` exists to refuse, so a paste is the webview's literal splice and commits through the one audited command.
`i` and `Enter` on the row do the same thing, and `Esc` commits and returns to the row.
Every structural chord lands on that block on **its own** page: `Cmd+T` / `g D`, `dd`, `Tab` / `Shift+Tab`, `Alt+↑` / `Alt+↓`, and `o` / `O`.
A commit writes to a page you are not looking at, so nothing moves in the outline to confirm it: the row keeps its place and shows the committed text (backlink rows carry no saved mark, which is an outline-row affordance).

The row used to **navigate** instead, and the source page is still one click away: the group header is the page's title, and it is a `<button>`, so `F6` and the arrows reach it without a chord to memorise.
`o` on a citing block opens a new first child under it (unfolding it if folded), drawn as a row in this section with the editor on it.
`O` adds the sibling above on the source page and says so, because no row here shows a block above a reference — unless the page cites *itself*, in which case the block is in the outline on screen and the cursor lands in it.
On a child row both are siblings, inside the drawn children.
A row whose citing block lives outside any page is inert: there is nothing to write to and nothing to open.

Contract, including why a cross-page edit **refuses** where an ordinary one re-targets: [`client-backlinks.md` → Editing a backlink where it is cited](client-backlinks.md#editing-a-backlink-where-it-is-cited).

**Hovering a row highlights it and nothing else.**
`j` / `k` cross into this section from the outline's last block, and the row holding that cursor draws the same accent bar a selected block does — so a pointer merely passing over the section on its way elsewhere must not move it.
It used to: `onMouseEnter` wrote the keyboard's own cursor, which took `j` and `Enter` off the block the user had left them on, from a gesture they never aimed.
The highlight is CSS now, and which row owns the cursor is `backlinkCursor()`'s answer alone ([`desktop-page-surface.md`](desktop-page-surface.md#the-cursor-lives-in-one-region)).

**The breadcrumb above a row is a link.**
It has `role="link"`, `tabindex="0"` and a pointer cursor with a hover tint, and a click (or `Enter` / `Space`, which stop at the row so Normal mode does not start an edit) opens the source page with the immediate parent selected and centered, unfolding whatever hides it.
`g o` does the same from the cursor row, including when `sameCrumbTrail` has hidden the crumb.
A `[[ref]]` or `#tag` inside the line navigates to itself and does not trigger the jump; an external link in it stays inert; an orphan row's line stays plain text.
The block flashes on arrival (`data-landed` on `BlockRow.tsx`, accent at 14% for 1200ms then a 400ms fade, static under reduced motion; the exception is recorded in [`DESIGN.md` Motion](../DESIGN.md#motion)).
The sequence is `openBacklinkContext` in `lib/backlink-jump.ts`, and the unfold writes ops: [`client-backlinks.md` → The breadcrumb opens the page at its parent](client-backlinks.md#the-breadcrumb-opens-the-page-at-its-parent).

## Properties (`key:: value`) chip row

`components/PropertyEditor.tsx` renders the chip row and owns three verbs:

- **Create**: `+` at the end of the block's first line, shown on the selected or focused row (never on hover), or `Cmd/Ctrl+Shift+P` in Normal mode.
- **Delete** — `×` on each chip.
  Same backend call as emptying the value; the button exists because the gesture was undiscoverable.
- **Key autocomplete** — `known_property_keys` (→ `outl_actions::known_keys`), most-used first, minus the keys the block already carries.
  Fetched on each open and never cached: the backend answer is a map scan, and a cached list is wrong the first time the user adds a key.
  Navigation goes through `handlePopupNav`, the same contract the `[[` and `/` popups use.

**Page properties** sit under the page title as a band (`components/PagePropertyBand.tsx`, wired to the store by `PageProperties.tsx`), fed by `appState.pageProperties` ← `PageView.page_properties` and written through `set_page_property`.
The band is part of the page body, so it scrolls with the outline.

- **Collapsed (the default)** it is one quiet line: the values first, the key in the tooltip, at most three of them, then `+N more`.
  A blog page with `date`, `url`, eight tags and three other keys reads `2026-11-28 · https://outl.app/blog/… · 8 tags · +3 more`.
  The summary leaves out a `draft` that is not truthy (`true`, `yes`, `1`, `on`) and a `title` that only copies the page heading; both are still in the expanded form.
  A page with no properties shows only `+ prop`.
- **Expanded** it is a stacked form, one property per row: the key, the value (click to edit), `×` to delete, and `+ prop` at the end.
  A value over 80 characters is cut to one line with a `more` / `less` control, and `tags` shows three values and a `+N` count.
  Tags are separated by commas or spaces, so `tags:: #book #fiction` counts two; a `[[multi word]]` tag stays one.
  `url` is drawn in the mono font and a truthy `draft` in a heavier weight.
  These are display hints only: every property is still the `key:: value` string you wrote, and editing writes that string back.
- **Open and close** by clicking the line, or with the arrow keys from the title and the icons beside it (the band is part of the header's arrow group) and `Enter` / `Space`.
  The `Properties ▾` button on the expanded form puts the line back.
  `+ prop` on the collapsed line opens the form with the add row ready; closing the form drops an add row you did not confirm, as `Esc` does.
- **The choice is remembered on this device** (`outl.page-props-expanded` in `localStorage`, like focus mode) and applies to every page.
  It is not written to the `.md` or the op log.
- **Focus mode** (`Cmd/Ctrl+Shift+F`) fades the band with the rest of the chrome; hovering or focusing it brings it back.
- The band is hidden while zoomed, as before.

Full cross-client table: [`shortcuts.md` → Properties](shortcuts.md#properties-key-value).

## Page history panel

The `⏱` button in the page-header eyebrow opens `components/TimelinePanel.tsx`: what the op log says happened to this page, newest first (issue #241).
`Esc` or a click outside closes it, and `appState.timelineOpen` is the flag.

Edits render as a word diff (`@outl/shared/trust`'s `DiffText`).
Two kinds of row carry a one-click restore, both decided by `restorePlan`: an edit puts the block's previous text back (`edit_block`), and a deletion brings the lost text back as a new block at the end of the page (`create_block`).
Moves, property changes, and an edit on a block that is now in the trash get no button — a deletion row offers that text back instead.

Contract and what a history counts as an event: [`client-page-lifecycle.md` → Page history](client-page-lifecycle.md#page-history).

## Trash panel

The `🗑` button in the chrome toggle bar opens `components/TrashPanel.tsx`: every block deleted out of this workspace, from any device, on any day (issue #287).
`Esc` or a click outside closes it, and `appState.trashOpen` is the flag.

Each row says what the block held, how long ago it went, and how many blocks come back with it — a deleted subtree is one row, not one per block.
**Restore** puts it back under the block it was deleted from and opens the page it landed on, so you see where it went rather than being told it came back.

A row that cannot come back says why instead of offering the button: a deleted page (its slug is usually taken by now), or a block whose parent went to the trash after it did.
That sentence is the backend's, so it reads the same here, in `outl trash list` and in the `outl_trash_*` MCP tools.

**A refusal can also arrive on a row that looked fine**, because the verdict is computed against the live tree and the list is a snapshot — another device can trash the landing parent in between.
The panel puts that sentence in the row rather than in a toast, keeps itself open, and re-reads the listing so the row settles into the state it should have been in.

No chord yet.
A chord needs an `Action` in `outl-shortcuts`, whose per-client `support()` match is at its frozen size baseline, which is the same reason the page-history panel has none.
Per-client reach is `Capability::Trash` in [`client-parity.md`](client-parity.md).

Contract, the three refusals and why a page cannot come back: [`client-page-lifecycle.md` → Restoring a deleted block](client-page-lifecycle.md#restoring-a-deleted-block).

## Blockquote chrome

A `"> "`-prefixed block renders with a left border and a ~6% tint, right-rounded, body at full colour; the outline bullet stays outside the quote chrome.
Detection is `splitQuote` plus `stripQuoteFromTokens`.

**`/quote` toggles it**, in the inline slash menu, on the block the slash was typed in.
The route is `blockSlashCommands` → `createNativeSlashOps` (both `@outl/shared/slash`) → `toggleQuote` → the registered `toggle_quote` command → `outl_actions::block::toggle_quote`.
The phone runs the same route from its own `/` menu.
Typing `> ` at the front of the block still works, and it is the only route on the TUI.

The row rides a reserved sentinel `plugin_id` (`@outl/block`), the same escape hatch `/upload` and `/date-today` use for a core feature with no chord.
**There is no chord and cannot be one yet**: that needs a `ToggleQuote` `Action` in `outl-shortcuts`, whose `support()` match and `defaults.rs` are both at their recorded file-size baseline.
Same reason the trash and page-history panels have none.
So the per-client reach is `Capability::BlockquoteToggle` in [`client-parity.md`](client-parity.md), where the TUI reads `❌` with the marker to type instead.
Convention: [`client-editing.md` → Blockquote convention](client-editing.md#blockquote-convention).

## Zoom / focus on a block

Click a neutral `•` bullet, or fire `ZoomIn` (`z i` / `Cmd/Ctrl+Shift+]`), to zoom into the selected block; `ZoomOut` (`z o` / `Cmd/Ctrl+Shift+[`) pops one level.

The header becomes the focused block's own **page-like header**, Roam-style, with the block's text as the `<h1>` title.
The title is **rendered markdown** (`<ZoomTitle />`), not the raw source: a `#tag`, a `[[ref]]` and a `[label](url)` read as they do in the row the user zoomed out of, and the ref and the tag navigate from there too.
The eyebrow is a clickable **zoom path**: a leading page crumb (page glyph plus `<slug>` or `<title>`) exits the zoom back to the journal or page, then one crumb per ancestor re-focuses it.
The outline body renders the focused block's **children** (`rootBlocks()` → `fv.root.children`), so the block is not duplicated as both title and first row.
`navBlocks()` traverses the same children, so `j` / `k` stay in the body.
`addFirstBlock()` creates into the focused block (`parentId: focusBlockId`) when it is a zoomed-into leaf.

**Nothing that belongs to the page is on screen while zoomed.**
The page's `key:: value` row, the backlinks section, the nested-pages list and the namespace mentions all disappear, because the header is a *block* then and the page's references sitting under a block title read as that block's.
`j` off the last row of the zoom therefore stops instead of crossing into the backlinks, the way it clamps on an unzoomed page with the section folded.

**Opening a page leaves the zoom, including the page already open.**
`Cmd+J` zoomed into a block of today's journal returns to today's full journal; so do the sidebar's Today, a `Cmd+P` pick, a click on a `[[ref]]` or `#tag` that points back at this page, going back or forward (`[` / `]`) onto it, and an `outl://` deep link.
A commit, a batch op, a quick capture into today, a timeline restore and a peer-driven refresh all **keep** it — none of them is the user asking to go somewhere.

Cross-client contract: [`client-editing.md` → Zoom / focus on a block](client-editing.md#zoom--focus-on-a-block-roamworkflowy).

## Journal stream: the pinned day heading

In the continuous journal the heading of the day you are reading (the meta line and the title) stays at the top of the page while you scroll through its blocks.
When the next, older day's heading reaches the top it pushes the previous one up and takes its place.
The property band and "+ prop" are not pinned, so the pinned part stays two lines.

- The heading has an opaque background, so blocks never show through it, and it sits under every menu, popover, autocomplete and dialog.
- Keyboard motion and `scrollIntoView` stop below the pinned heading: every row carries `scroll-margin-top` of the measured heading height plus 1rem (`--outl-stream-pin`).
  `ensureFocusedVisible` and the drag-select edge band treat a row under the heading as hidden, and the heading doubles as the window drag strip on macOS.
- Jumping to a day (`[` / `]`, back / forward) puts that day's heading at the very top, not under the previous day's.
- Only the stream pins. A single page (a non-journal page, a zoom, or the stream turned off) keeps the eyebrow and title above the scroller.
  Its property band is inside the scroller, and opening another page starts at the top.

## Find in page

`Cmd+F` on macOS, `Ctrl+F` on Linux and Windows (and on macOS too), `/` when no block is being edited (vim's search key), or `/find-in-page` in the `/` menu and the `Cmd+K` palette.
The two modifier chords are `Global`, so they open the bar from inside a block too.
A `/` typed inside a block stays text, and at the start of a word it opens the inline slash menu as always.
While a modal is up (the picker, Settings, a panel) the chord does nothing.
`<FindBar />` sits centred one row below the top-right buttons, where the Visual batch toolbar goes (opening it leaves Visual), so a narrow window never puts it over those buttons.

| Key in the bar | Does |
|---|---|
| typing | The selection follows the first match at or after where the bar opened (the caret, when it opened from a block) |
| `↓` / `↑`, `F3` / `Shift+F3` | Next / previous match, wrapping, folded ones included |
| `Enter` | Stays on the match: selected, centred and briefly lit. A folded one is unfolded first |
| `Esc` | Puts the selection, the block being edited and its caret (an outline row or a backlink row), focus and the scroll back |
| `Cmd/Ctrl+F` again | Selects the query |
| click outside, `×` | Closes on the match the bar shows, writing nothing (a click on the bar's own counter or icon does not) |

- **What it searches** is the raw text of the open page's blocks, so `todo` matches a `TODO ` prefix.
  While zoomed, only the rows under the zoom title (the rows `j` / `k` walk).
  Properties, embeds and backlinks are not searched.
- **One difference from the TUI, on purpose: the zoom title.**
  In the TUI the zoomed block is a row and its own text is searched.
  Here it is the page heading, which no key can select, so like the page title it is not searched, and the same page and zoom can count one match fewer here.
  `zoomed, the zoom root's own text is the heading and is not searched` pins it.
- **Case:** always ignored, so a capital in the query does not make it exact.
- **The counter** reads `3/12`, plus `· 2 folded` when some matches sit under a folded block, or `No matches`.
- **A folded match** is counted and can be stepped to, but the selection stays where the bar opened, because its row is not on screen.
  `Enter` on it unfolds the blocks above it through `unfold_ancestors`, an `Op::SetCollapsed` that syncs like any fold.
  That is the only write the bar ever makes.
- **The page changing under the bar re-matches it.**
  A peer sync or a reconcile can replace the outline while the bar is open, and a match is held by its block, not its position, so `Enter` can never unfold the wrong block.
  Opening another page closes the bar.
- **Highlights** use the CSS Custom Highlight API: every match gets a wash of `accent`, the current one the solid `accent` fill with `accent_fg` text.
  Not `highlight_*`, which means `==highlighted==` text the user wrote.
  A row is painted only when its raw text matches, by re-matching the text it shows, so a hidden `**` marker never hides a hit and a resolved `((ref))` never paints a row that does not count.
  Code fences and tables are counted and selected but not painted.
  A webview without the API (an old macOS WebKit) paints nothing, and the counter and the selection still show where each match is.
- **`n` / `N`, and a highlight kept after `Enter`, are TUI-only.**
  Replace is not in any client.

The matcher is `@outl/shared/find`, the declared mirror of `outl_md::find`; both run `crates/outl-md/tests/fixtures/find_cases.json`.

## Right-click menus are the OS's

A right-click opens a native menu drawn by the OS (`lib/native-menu.ts`, `@tauri-apps/api/menu`), never an HTML popover and never the webview's own Reload / Inspect / Look Up.
What it offers depends on what is under the pointer:

| Under the pointer | Rows |
|---|---|
| A block row (bullet, text, gutter) | **Copy block ref** (`((blk-x))`), **Copy block embed** (`!((blk-x))`) |
| A block in the Visual range | **Copy**, **Indent**, **Outdent**, **Delete** |
| A link | **Open link**, **Copy link address** |
| A `[[ref]]` | **Open page**, **Copy page ref** (`[[name]]`) |
| A `#tag` | **Open tag**, **Copy tag** |
| A sidebar page row | **Rename page...**, **Merge into...**, **Delete page** |

Every menu but the range's leads with the OS **Copy** when text is selected.
A destructive row is drawn last, after a separator, because a native menu cannot paint a row red.
Right-clicking a block moves the selection cursor onto it, because the rows act on it; in Visual it does not, because that would stretch the range the menu acts on.

The block rows are the GUI's half of the TUI's `/refer` and `/refer-embed`, reachable without knowing a chord, and the copy is the same round-trip the chord takes.
A block created this session and not yet projected to disk has no handle yet, and that refusal ("no ref handle yet — save and retry") reaches the status line.
The range rows fire the same handlers as `y`, `>`, `<` and `d`, and Delete asks first when a selected block carries children, as the batch toolbar does.

**Labels are `@outl/shared/context-actions`'**, the same table mobile's long-press sheet reads.
One action with two labels looks like two actions.

**`lib/context-menu-guard.ts` is the only code that cancels a `contextmenu`.**
It keeps the webview's menu off everything except text fields, where spelling, Cut / Copy / Paste and Look Up still belong to the webview.
In a dev build, Alt+right-click reaches Inspect and opens no app menu.

What the webview's menu used to give, and where each went:

- **A row with nothing to offer** (a backlink row, whose host wires neither copy) now opens nothing, where it used to fall back to the webview's menu.
- **Copy of selected text** is the predefined OS Copy row: in a block row's menu, and, where no app menu opens (a backlink row, the error toast), in a menu the guard opens with that one row.
- **Open / Copy link** is the link menu.
- **Copy Image** is gone, on purpose: an image's markdown is in the block, and **Copy block ref** or Visual **Copy** reaches it.
- **Inspect** is Alt+right-click, in a dev build only.
- **The sync dot** keeps its own right-click into Settings → Sync.

## Selecting blocks with the mouse

A drag inside one block selects text, like any text view.
Once the drag crosses into another block, the text selection is dropped and the drag becomes a block range: it starts on the block where you pressed and ends on the block under the pointer.
The range is the same one `Shift+↓` and `V` make, so `Cmd/Ctrl+C`, `Backspace` / `Delete`, indent and move all act on it.
Dragging past the top or bottom edge of the outline scrolls the page.
Shift+click extends the range from the selected block, or from the block you are editing, which is saved first.
A plain click outside the range leaves it.
A drag or a Shift+click never opens the editor, and neither does the click that ends a text selection.
Backlink rows are not part of the range, because a batch op has nothing to do on another page's block.

## Arrow keys walk between blocks in Insert mode

The outline reads as one continuous document while a block is open for editing, so the arrows do not stop at the block's boundary:

| Keystroke | Where the caret goes |
|---|---|
| `←` with the caret at offset 0 | end of the block above |
| `→` with the caret at the end | start of the block below |
| `↑` on the block's first line | block above, same column |
| `↓` on the block's last line | block below, same column |

The draft is committed on the way out, so the step is a save, not a loss.
Anywhere else inside the block the arrows are the browser's own motion, and a block with soft newlines (a fenced code block) is navigated internally first — `↑` only leaves once the caret is on its first line.

Three things it deliberately does not do.
A **modified** arrow is a different chord and never walks (`Alt+↑` / `Alt+↓` move the block; `Cmd+↑` / `Cmd+↓` are the OS's document-edge motion).
An arrow with text **selected** collapses the selection in place, like everywhere else.
And the walk **stops at the outline's edges** rather than stepping into the backlinks section below — those rows belong to another page, and opening one for editing from an arrow key aimed at this one is not what was pressed; at the top or bottom block the keystroke stays inside the block and nothing is committed.

A zoom is honoured: the walk covers the rows on screen, so the caret cannot leave a subtree the reader zoomed into.

The decision is `@outl/shared/caret-nav`, shared with mobile and mirroring the TUI, so the keystroke means the same thing on all three.
One shared limit: a *line* is a logical `\n` line, never a soft-wrapped visual one, so `↑` from the middle of a long wrapped block steps to the previous block instead of to the row above it.

## Writing assistants (LanguageTool, Grammarly)

A block being edited is a plain text field to macOS, so a writing assistant that reads other apps through the Accessibility API can check it and apply its fixes.
outl registers nothing with them and needs nothing from them.

- **Grammarly** checks every app unless you turn it off for one, so it works in outl as is.
- **LanguageTool** checks only the apps on a list it ships, and outl (`app.outl.desktop`) is not on it yet, so it does not check outl.
  Once an app is on that list, its Settings → **Active apps** is where it is turned on.

Taking focus from outside outl does not end the edit.
Picking a suggestion in LanguageTool's card moves focus away from the block for a moment and then types the correction, and leaving the block there lost the correction.
Switching apps with `Cmd+Tab` is the same case: the draft is saved, the block stays open, and coming back puts the caret where it was.
A click elsewhere in outl, `Esc` and every structural key still leave the block as before.

How the two kinds of blur are told apart: [`docs/desktop-keybindings.md` → A blur from outside outl](desktop-keybindings.md#a-blur-from-outside-outl).

## Inline autocomplete popups

`BlockEditor` hosts five popups, and only one is ever open at a time.

| Trigger | Popup | Source | What accepting inserts |
|---|---|---|---|
| `:shortcode` (word-initial `:[a-z]`) | `EmojiSuggestPopup` | `searchEmojis` → `outl_md::emoji::search` | the canonical `:shortcode:` |
| `[[…]]` | `RefSuggestPopup` | `search_pages`, the same command the `Cmd+P` picker calls | the page title, or the ISO slug for a journal |
| `((…))` | `BlockSuggestPopup` | `search_blocks`, from disk, debounced ~150 ms | the ref handle `((blk-XXXXXX))` |
| `#…` (word-initial, one word) | `RefSuggestPopup` | `search_pages` — a tag *is* a page | the page **slug**, never the title: `#` has no closer, so the first space would end the tag and leave the rest as prose |
| word-initial `/` | slash menu | this client's own actions (`actionSlashCommands`, from the `Cmd+K` palette's list), the text inserters (`insertSlashCommands`, from `outl_actions::insert`), plus `/upload`, `/quote`, the workspace's templates and every plugin command, in the order `buildSlashUniverse` (`@outl/shared/slash`) gives, ranked by `rankSlashCommands` | a text inserter splices its answer over the `/token` and stays in the block; `/date` opens the date picker; everything else runs the row: a native one through the dispatcher's handler, `instantiateTemplateAt` for `template: <name>`, the file picker for `upload`, else `pluginRun` |

**`/date-today` writes a date into the block; `/today` opens a journal.**
The first family is `outl_actions::insert` ([`docs/tui-commands.md`](tui-commands.md#date-and-time-inserters) owns the table), and accepting one splices its text over the `/token` without leaving the block or committing it.
`/date` ranks first for the query `date`, because an exact id beats every prefix match.

**`/date` opens a date picker instead of taking an argument.**
The `/` trigger closes on the first space, so there is no way to type `+3d` here.
The picker is how this client collects the day.
Accepting the row removes the `/date` token and opens a month grid under the textarea, on the backend's today (`appState.todaySlug`, never `new Date()`).
The row is told apart by `isDatePickRow` (the catalog's `picks_date`), never by comparing against the string `"date"`.

| Key | Does |
|---|---|
| `←` / `→` | One day back / forward |
| `↑` / `↓` | One week back / forward |
| `PgUp` / `PgDn` | One month back / forward, the day clamped to the month's length |
| `t` | Today |
| `Enter` | Insert the highlighted day |
| `Esc` | Close the picker only |

A pick inserts `resolveInsertCommand("date", slug)` at the caret, and the caret lands after the link.
That is where the token was unless you clicked elsewhere in the text while the picker was open, and anything typed before the link arrives stays after it.
Clicking a day does the same, and a press anywhere in the picker keeps the textarea focused, so it never blurs.
The block is not committed while the picker is open, and `Esc` leaves you in the block with the text as it was before the `/`.
Any other key closes the picker and then does what it always does, so a typed letter is never swallowed.
A modified key (`Cmd+→`, `Shift+t`) counts as another key.
Backlink rows get the picker too, because their editor is the same `BlockEditor`.
The state is `components/block-date-pick.ts`, the grid `components/DatePickerPopup.tsx`, and the arithmetic `stepSlug` / `monthGrid` (`@outl/shared/date-picker`, a declared mirror of `outl_actions::date_picker`).
A typed offset (`:date +3d`) is TUI-only.

**A slash command is called the same thing here, in the TUI and on the phone.**
The name comes from `outl_shortcuts::command_name`, which every client reads — `/today`, `/help`, `/run`, `/pin`, `/refer`, `/open`, `/quit`.
It used to be derived per client: the desktop kebab-cased the `Action` variant, the TUI carried a literal per built-in.
Of 31 TUI built-ins and 66 desktop action rows exactly two names coincided, so `/today` in the terminal was `/open-today` here.
An action the catalog does not name is left out of the menu rather than named locally.

Word-initial means the block's start **or** straight after whitespace, which is the TUI's rule — `nota /` opens the menu, `http://host` and `see docs/api` stay literal.
Detection and span replacement are `@outl/shared/autocomplete`'s (`detectRefContext`, `detectEmojiContext`, `detectSlashContext`, `applySuggestion`, `applyEmojiSuggestion`, `applySlashContext`), which the TUI and mobile run too.
When more than one trigger could fire, an open `[[`/`((` wins over `#` and `@`, and `#` wins over `@` — a tag is one word, so it is always the closer trigger when it matches.

`((blk-…))` handles also **resolve** at render (issue #147, TUI parity).
`OutlineView` gathers them with `collectBlockRefHandles` plus `resolveEmbeds` into `appState.embeds`, and `BlockBody` feeds that to `<MarkdownInline embeds= />`.
An inline `((blk))` renders the source text; an orphan renders a raw chip.
A block whose whole text is one embed (`embedOnlyHandle`) renders `<EmbeddedSubtree />` beneath it: read-only, depth 4, from `ResolvedBlock.children`.

In a `call:<name>` fence, `CodeFenceView`'s `CALL:<NAME>` chip links to the template page through `onOpenPage` → `openPageBySlug` (exact, not `openRef`), resolving the slug via `listTemplates()`; an unknown name is an inert chip.
Template contract: [`client-editing.md` → Structural templates](client-editing.md#structural-templates).

## Pasting a URL over selected text

Select some text in a block, paste a URL, and the text becomes the label of a `[text](url)` link.
It works in a block editor and in the editor of a backlink row, and the caret lands after the link.
`Cmd/Ctrl+Shift+V` still pastes the raw URL.
The rule, its exceptions and the limits are in [Paste](paste.md#paste-a-url-over-selected-text); the wiring is in [Desktop keybindings](desktop-keybindings.md#paste-with-and-without-formatting).
The quick capture box does not do this, because it is not a block editor.

## Opening an external `[label](url)` link

`<MarkdownInline />` renders external links clickable through an `onLinkClick(href)` prop, and `OutlineView` wires it to `openExternalUrl`.
A URL typed as plain text (`https://x.com`) is the same link: the backend tokenizer hands it over as a `link` token, so it opens the same way and a click on it does not enter edit mode ([Typed URLs](markdown-format.md#typed-urls)).
Failures land on the status line; ref and tag clicks still navigate; a backlink row edits in place and its refs and links navigate too, and only an orphan row stays inert.

An `assets/…` link routes to `openAsset` instead (via `isAssetLink`, `@outl/shared/links`), which opens it in the OS default app.
Two import paths share the backend `commands::asset`.
The `📎 Attach file` button (`@tauri-apps/plugin-dialog`) calls `attachAsset` and adds a new block at the end of the page.
Dragging a file onto a row calls the shared `installFileDrop` plus `importAssetFile` (`@outl/shared/drag-drop`) instead.
The link lands in the drop-on block — else the selection, else the block being edited via a caret splice, else a fresh end block.

## Task list panel

`<TasksPanel />` lists the workspace's open `TODO` / `DOING` blocks, grouped by page, over `list_open_tasks` — the command the phone's Tasks tab already read.
That command caps the rows at `TASK_LIMIT` (200) and reports the uncapped total, so the header reads `200 of 1431 open` rather than looking complete; the tail is not reachable from the panel.

It is built the way `RemindersPanel` is: mounted for the app's life, every `createResource` gated on `appState.tasksOpen`, `rovingKeydown` for arrows, `Esc` to close.
It lists each task on its own: the subtasks the phone shows inline are not there yet (verdict in [`client-parity.md`](client-parity.md)).
Open it with `g t` or `Cmd/Ctrl+Shift+L` (`OpenTaskList`); it is also in the `Cmd+P` palette.
A row opens through `openPageBySlug`, selects the block, and zooms into it when it has children — the same rule a block hit in the picker follows.

## Graph view

Every page a node, every link an edge, on a canvas you can zoom, pan and drag; read-only.
How it opens, what each gesture does and what it costs: [Desktop graph view](desktop-graph-view.md).

## Settings modal

The window is a two-pane preferences screen, 880x620 and centred (bounded by the viewport), with `bg_elev` on the window only.
The left sidebar lists **Appearance, Editor, Journal & Calendar, Reminders, Workspace, Sync** (with an "N online" pill once the sync dot has probed, and nothing before that) and **Privacy**.
Below a divider, **Plugins** closes Settings through the same path as Cancel and opens the plugin screen.
Only the active pane renders; the section lives in `appState.settingsSection` and survives a close, so `Cmd+,` reopens where you left off.
The sync dot's right-click sets it to `"sync"` before opening, which is what "Settings → Sync" means.
The footer carries the `config.toml` path, Cancel and **Save changes**.
Theme and diagram previews revert on the open-to-closed transition unless a save just committed, so Esc, the backdrop, Cancel, the gear and `Cmd+,` all behave the same.

The code is split by job: `components/SettingsModal.tsx` is the shell, `components/settings/settings-state.ts` owns the draft, previews, telemetry and save, `settings/controls.tsx` holds the toggle, segmented control and card / row, `settings/SettingsNav.tsx` the sidebar, and one `settings/*Pane.tsx` per section.
The "N online" count is published to `appState.syncOnlineCount` by `SyncIndicator`, which already polls, so the sidebar adds no `peerStatus()` call.

Settings are stored through `outl-config` at the shared global config path (`~/.config/outl/config.toml` on macOS and Linux, the platform config directory on Windows).
What the modal exchanges with the backend is a flat JSON DTO from `src-tauri/src/settings.rs::Settings`:

```jsonc
{
  "managed": false,           // display-only: Nix / home-manager owns config.toml, so Save is disabled
  "last_workspace": "/Users/me/iCloud/outl",
  "vim_mode": true,           // stored and shown; the desktop dispatcher never reads it
  "theme": "outl-light",
  "theme_dark": "outl",
  "theme_mode": "auto",       // "light" | "dark" | "auto"
  "font_size": 15,
  "sync_transport": "iroh",  // "iroh" (P2P, default) | "file" (iCloud/fs)
  "backlinks_order": "newest",  // "newest" (default) | "oldest" — the default only, see below
  "reminders_enabled": true,   // OS notifications for remind:: on this device
  "reminders_quiet_hours": "",  // "22:00-07:00", or "" for none
  "journal_title_format": "",  // [calendar] journal_title_format. "" = YYYY-MM-DD. Display only; a changed pattern that does not validate is refused on Save.
  "diagrams": "pele",  // "pele" (default) | "off". Mermaid fences. Mobile writes the same key.
  "week_start": "",    // [calendar] week_start. "" = Auto (each surface keeps its usual first day) | "monday" | "sunday". Applies live: the modal updates appState.workspace.week_start after Save.
  "timezone": "",      // [calendar] timezone. "" = OS local, else an IANA name. A changed value that is unknown is refused on Save; it applies the next time outl starts (the clock is first-call-wins).
  "config_path": "/Users/me/.config/outl/config.toml"  // display-only, filled by load, never written back
}
```

`settings.rs` maps `sync_transport` to and from `[sync] transport` and preserves `relay_url` on save; it takes effect on next launch.
`backlinks_order` rides the DTO but is read-only here: it is the `config.toml` default, and the live order is workspace state set by the header button; the rule behind that, and the one about unmodeled sections, are in [`crates/outl-desktop/CLAUDE.md`](../crates/outl-desktop/CLAUDE.md) → "Settings".
`theme`, `theme_dark` and `theme_mode` carry the complete RFC 0022 pair and are owned by the modal.
Live preview goes through the shared `installTheme`, Save installs the persisted reply, and Cancel or a backdrop click reinstalls the configuration captured on open.

The device's actor id is not part of this DTO: `workspace_stats` reports it as `actor`, a plain ULID, and switching workspaces does not rotate it.
The crash-reporting switch is not part of it either: it saves on its own, through `getTelemetryEnabled` / `setTelemetryEnabled`.
Field-by-field user documentation: [`desktop-settings.md`](desktop-settings.md).

## Paired devices

Paired devices live in `<workspace>/.outl/peers.json`, per graph, owned by `outl_sync_iroh::PeersStore`.
`commands/peers.rs` exposes two thin Tauri commands over it.
`outl_peer_list` → `Vec<PeerDto>` (`node_id`, `alias`, `added_at`) reads that file, or the default when it is absent.
`outl_peer_remove(id)` → `bool` removes every peer whose `node_id` starts with `id` as a prefix.

The path is resolved from `AppState::storage_root` via `outl_sync_iroh::workspace_peers_path` — the same per-graph location the CLI and the iroh transport read, **not** `~/.outl/` or the app config directory.
Each command runs `migrate_global_peers_if_absent` first, so a user with a legacy global list keeps their peers on first open.
Only `identity.key` stays global, under `~/.outl/`.

## Sync panel

`components/SyncPanel.tsx` is the "Sync" section of `SettingsModal`, and besides the always-on `<SyncIndicator />` dot it is the only place the desktop surfaces sync state.

The panel header shows the same dot as the capsule, from the same `peersOnline(statuses())` — states are listed once, under [Sync status dot](#sync-status-dot).
The **Refresh** button calls `forceSync()`: `syncNow()` to force a P2P pull, `reloadWorkspace()` to re-render, then `refresh()` to re-read the device list and health for the dots.
`syncNow` / `reloadWorkspace` failures land on `appState.lastError` but never block the status read.

`components/TrustSection.tsx` renders inside it, with two things.
Per-device op counts from `device_activity`, labelled "This device" or a short actor id and never a guessed name, since an actor is not a peer id.
And the one-click Markdown export (`export_markdown`, into a new folder next to the workspace).
Presentation is `@outl/shared/trust`.

## Motion, focus mode, first-run tips

`BlockRow` slides children in with `outl-unfold` only when `collapsed` flips to false (`createSettle`), so a page load never animates.
`SyncIndicator` pulses the dot once when a pass ends.

Focus mode is the capsule button after the sync dot, in the same slot and with the same glyph as mobile.
The capsules carry `outl-focus-hide`, and the outline column carries `outl-reading`.

`PageSections` renders `<FirstRunTips client="desktop" />` when `isBlankOutline(rootBlocks())`, and the empty-page fallback in `OutlineView` shows it too.

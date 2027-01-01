# Client parity

What each client does with each [`Action`](shortcuts.md) in the shared catalog.

## Why this table is generated

Before this file existed, "does mobile have undo?" had three answers in three places, and they disagreed:

- [`docs/shortcuts.md`](shortcuts.md) listed `y r` (copy block ref) and `:` (command palette) as desktop chords.
  Neither has a handler — the keys do nothing and log to a console the user never opens.
- The same doc listed mobile undo / redo as "toolbar".
  Mobile has neither ([#14](https://github.com/outlmd/outl/issues/14) is still open), and `Journal.tsx` says so in a comment.
- The desktop dispatcher's own comment called its `console.warn` something "the user sees".

Three hand-maintained copies of one fact, each stale in a different direction, and nothing that could fail.
So the fact moved into the code — `crates/outl-shortcuts/src/support.rs` — and this table is a projection of it.

**Do not edit the table below by hand.**
It is regenerated from `outl_shortcuts::support` and pinned by `the_parity_doc_matches_the_code`:

```sh
OUTL_UPDATE_PARITY_DOC=1 cargo test -p outl-shortcuts
```

## Why a `match`, and not a list

`support()` is an exhaustive `match` on `Action`.
A new variant **does not compile** until all three clients have declared what they do with it.

That is the whole mechanism.
The gap gets recorded when it is created, by the person creating it — instead of being discovered months later by a user pressing a key that does nothing.
It is [invariant 12](../CLAUDE.md): *when you add a capability, enumerate who does not have it.*

## How to read it

| Cell | Means |
|---|---|
| ✅ | The client performs the action. Chord, button or gesture — the user does not care which, so neither does this table. |
| ✅ _native_ | The platform performs it, not outl (`Backspace` in an empty textarea, the OS text clipboard). Reachable, but there is no handler to test for. |
| ⚠️ | Reachable, with less than the full semantics. The text is what the user is told. |
| ❌ | Not implemented here, and it should be. The text is what the user is told, so it says what to do instead — never "unimplemented". |
| — | Cannot exist on this client by construction. The text says why. |

The ⚠️ and ❌ text is not documentation.
It is the string the client shows when the user reaches for the action, so it is written for them and pinned by `nudges_are_written_for_the_user_not_the_developer`.

<!-- BEGIN GENERATED: client-parity -->

| Action | TUI | Desktop | Mobile |
|---|---|---|---|
| `OpenPicker` | ✅ | ✅ | ✅ |
| `OpenCommandPalette` | ✅ | ✅ | ✅ |
| `ToggleHelp` | ✅ | ✅ | ✅ |
| `ToggleSidebar` | ✅ | ✅ | — _Mobile is single-pane — the page switcher replaces the sidebar._ |
| `CycleRegionFocus` | ✅ | ✅ _native — The desktop handles F6 directly across all keyboard modes._ | — _Mobile is single-pane — the page switcher replaces the sidebar._ |
| `ToggleBacklinks` | ⚠️ The terminal hides the whole backlinks panel with `Ctrl+B` instead of folding it under its header, and it shows again the next time you open outl. A fold made in the desktop app does not hide the panel here. | ✅ | ❌ Backlinks can't be folded on the phone yet, so they always show below the page, even when you folded them in the desktop app. Scroll past them to reach nested pages. |
| `ToggleUnlinkedReferences` | ✅ | ✅ | ❌ The phone has no key for this: tap the Unlinked references header below the page. |
| `OpenSettings` | ✅ | ✅ | ✅ |
| `QuickCapture` | ❌ The terminal has no capture box yet; open today's journal and add a block. | ✅ | ✅ |
| `ExportMarkdown` | ❌ Export isn't in the terminal yet; the workspace `.md` files are already plain Markdown. | ✅ | ✅ |
| `ImportWorkspace` | ❌ Import runs from the terminal as `outl import`; the TUI has no import flow. | ✅ | ❌ Import is desktop-only for now; import on a computer and sync the workspace. |
| `ToggleFocusMode` | ✅ | ✅ | ✅ |
| `OpenGraphView` | ❌ The graph view isn't in the terminal yet — open the desktop app to see how your pages link together. | ✅ | ❌ The graph view isn't on mobile yet — open the desktop app to see it, or check a page's backlinks to see what links to it. |
| `OpenLocalGraph` | ❌ The graph view isn't in the terminal yet — open the desktop app to see how your pages link together. | ✅ | ❌ The graph view isn't on mobile yet — open the desktop app to see it, or check a page's backlinks to see what links to it. |
| `Quit` | ✅ | ✅ | — _Mobile apps are backgrounded by the OS, not quit from inside._ |
| `OpenToday` | ✅ | ✅ | ✅ |
| `OpenYesterday` | ✅ | ✅ | ✅ |
| `OpenTomorrow` | ✅ | ✅ | ✅ |
| `PrevDay` | ✅ | ✅ | ✅ |
| `NextDay` | ✅ | ✅ | ✅ |
| `NavigateBack` | ✅ | ✅ | ✅ |
| `NavigateForward` | ✅ | ✅ | ✅ |
| `SelectionDown` | ✅ | ✅ | — _Not on mobile — tap the block you want instead of moving a selection._ |
| `SelectionUp` | ✅ | ✅ | — _Not on mobile — tap the block you want instead of moving a selection._ |
| `OpenRefUnderCursor` | ✅ | ✅ | ✅ |
| `EnterInsert` | ✅ | ✅ | ✅ |
| `EnterInsertAtStart` | ✅ | ✅ | ✅ |
| `EnterInsertAfter` | ✅ | ⚠️ No character cursor on the desktop, so `a` behaves like `i`. | — _Mobile has no vim modes — it edits directly on tap._ |
| `EnterInsertAtEnd` | ✅ | ✅ | ✅ |
| `DeleteCharUnderCursor` | ✅ | ❌ This vim op needs a character cursor inside the block, which only the TUI has. Edit the block and use the arrow keys, or run it from the TUI. | — _Mobile has no vim modes — it edits directly on tap._ |
| `DeleteCharBeforeCursor` | ✅ | ❌ This vim op needs a character cursor inside the block, which only the TUI has. Edit the block and use the arrow keys, or run it from the TUI. | — _Mobile has no vim modes — it edits directly on tap._ |
| `DeleteToEndOfBlock` | ✅ | ❌ This vim op needs a character cursor inside the block, which only the TUI has. Edit the block and use the arrow keys, or run it from the TUI. | — _Mobile has no vim modes — it edits directly on tap._ |
| `ChangeToEndOfBlock` | ✅ | ❌ This vim op needs a character cursor inside the block, which only the TUI has. Edit the block and use the arrow keys, or run it from the TUI. | — _Mobile has no vim modes — it edits directly on tap._ |
| `SubstituteBlock` | ✅ | ✅ | — _Mobile has no vim modes — it edits directly on tap._ |
| `SubstituteChar` | ✅ | ❌ This vim op needs a character cursor inside the block, which only the TUI has. Edit the block and use the arrow keys, or run it from the TUI. | — _Mobile has no vim modes — it edits directly on tap._ |
| `ReplaceChar` | ✅ | ❌ This vim op needs a character cursor inside the block, which only the TUI has. Edit the block and use the arrow keys, or run it from the TUI. | — _Mobile has no vim modes — it edits directly on tap._ |
| `FindCharForward` | ✅ | ❌ This vim op needs a character cursor inside the block, which only the TUI has. Edit the block and use the arrow keys, or run it from the TUI. | — _Mobile has no vim modes — it edits directly on tap._ |
| `FindCharBackward` | ✅ | ❌ This vim op needs a character cursor inside the block, which only the TUI has. Edit the block and use the arrow keys, or run it from the TUI. | — _Mobile has no vim modes — it edits directly on tap._ |
| `ToggleCharCase` | ✅ | ❌ This vim op needs a character cursor inside the block, which only the TUI has. Edit the block and use the arrow keys, or run it from the TUI. | — _Mobile has no vim modes — it edits directly on tap._ |
| `CursorWordEnd` | ✅ | ❌ This vim op needs a character cursor inside the block, which only the TUI has. Edit the block and use the arrow keys, or run it from the TUI. | — _Mobile has no vim modes — it edits directly on tap._ |
| `UnfoldAll` | ✅ | ✅ | ✅ |
| `FoldAll` | ✅ | ✅ | ✅ |
| `CenterViewport` | ✅ | ✅ | — _Mobile scrolls by touch — there is no cursor to centre on._ |
| `ZoomIn` | ✅ | ✅ | ✅ |
| `ZoomOut` | ✅ | ✅ | ✅ |
| `SearchWordForward` | ✅ | ⚠️ The desktop seeds the quick switcher instead of jumping between hits. | ⚠️ Mobile has no word-under-cursor to search from and no forward/backward stepping between hits — open the page switcher's Blocks tab (issue #19) and type the word instead. |
| `SearchWordBackward` | ✅ | ⚠️ The desktop seeds the quick switcher instead of jumping between hits. | ⚠️ Mobile has no word-under-cursor to search from and no forward/backward stepping between hits — open the page switcher's Blocks tab (issue #19) and type the word instead. |
| `FindInPage` | ✅ | ✅ | ❌ Find in page isn't on mobile yet — the Search tab finds blocks by their text, across every page. |
| `ReselectLastVisual` | ✅ | ✅ | ✅ |
| `IndentVisualRange` | ✅ | ✅ | ✅ |
| `OutdentVisualRange` | ✅ | ✅ | ✅ |
| `SelectAllBlocks` | ❌ The TUI has no select-all for blocks. Press `g g` to reach the first block, `V` to start a range, then `j` until the last block is in it. | ✅ | ❌ Mobile has no select-all for blocks. Long-press the first block, choose "Select blocks", then tap the last block to take everything between them. |
| `NewBlockBelow` | ✅ | ✅ | ✅ |
| `NewBlockAbove` | ✅ | ✅ | ✅ |
| `IndentBlock` | ✅ | ✅ | ✅ |
| `OutdentBlock` | ✅ | ✅ | ✅ |
| `MoveBlockUp` | ✅ | ✅ | ✅ |
| `MoveBlockDown` | ✅ | ✅ | ✅ |
| `DeleteBlock` | ✅ | ✅ | ✅ |
| `ToggleCollapsed` | ✅ | ✅ | ✅ |
| `ToggleTodo` | ✅ | ✅ | ✅ |
| `MarkDone` | ✅ | ✅ | ❌ A one-tap finish isn't wired on mobile yet — tap the checkbox through to DONE instead. |
| `CopyBlockRef` | ✅ | ✅ | ✅ |
| `CopyBlockEmbed` | ✅ | ✅ | ✅ |
| `DeletePage` | ✅ | ✅ | ✅ |
| `OpenBacklinkContext` | ✅ | ✅ | ❌ Tap the breadcrumb above the backlink row to open its page at that block. |
| `OpenBlockRefs` | ✅ | ✅ | ❌ Tap the count at the end of the block to see what references it. |
| `InsertRemind` | ✅ | ✅ | ✅ |
| `InsertRemindNag` | ✅ | ✅ | ❌ The nag preset isn't on mobile — add a reminder, then edit the rule. |
| `OpenReminders` | ✅ | ✅ | ✅ |
| `OpenTaskList` | ❌ There's no task list here yet. Add a `query` code block with `status: open` to any page and it lists every open task in the workspace. | ✅ | ✅ |
| `SnoozeReminder` | ✅ | ✅ | ✅ |
| `AddProperty` | ✅ | ✅ | ✅ |
| `OpenProperties` | ✅ | ✅ | ✅ |
| `TogglePin` | ✅ | ❌ Pinning a page isn't on the desktop yet — pin it from the TUI with `g P`. | ✅ |
| `TogglePluginPageView` | ✅ | — _The plugin's page view is a button in the page header, not a key — use it to switch between the view and the outline._ | — _The plugin's page view is a button in the page header, not a key — use it to switch between the view and the outline._ |
| `CutBlock` | ❌ Cutting a whole block isn't in the TUI yet — use `d d`, then paste. | ✅ | ⚠️ Mobile's cut duplicates the block with a fresh id instead of moving it, so any ((blk-…)) refs pointing at it go stale — copy the ref first (long-press → "Copy block ref") if something else links to it. |
| `CopyBlock` | ❌ Copying a whole block + subtree isn't in the TUI yet — use `y y` for the block alone. | ✅ | ✅ |
| `PasteBlock` | ❌ Block-clipboard paste isn't in the TUI yet — `p` pastes the OS clipboard. | ✅ | ✅ |
| `PasteClipboard` | ✅ | ✅ | ⚠️ Mobile pastes at the caret, not after a selected block — tap a block, then use the system paste. |
| `ExitInsert` | ✅ | ✅ | ✅ |
| `CommitAndContinue` | ✅ | ✅ | ✅ |
| `DeleteEmptyBlock` | ✅ | ✅ _native — Backspace in an empty textarea is handled by the editor itself._ | ✅ |
| `EnterVisual` | ✅ | ⚠️ The desktop enters a range selection rather than a full modal Visual state. | ⚠️ Mobile enters a touch-native block selection (long-press a block, then "Select blocks") rather than a modal Visual state. |
| `YankCurrentBlock` | ✅ | ✅ | ✅ |
| `YankRange` | ✅ | ✅ | ✅ |
| `DeleteRange` | ✅ | ✅ | ✅ |
| `SelectRangeDown` | ✅ | ✅ | ✅ |
| `SelectRangeUp` | ✅ | ✅ | ✅ |
| `MoveVisualRangeUp` | ✅ | ✅ | ✅ |
| `MoveVisualRangeDown` | ✅ | ✅ | ✅ |
| `RunCodeBlock` | ✅ | ✅ | ✅ |
| `WrapBold` | ❌ The TUI has no chord for inline markdown — edit the block and type the markers around the text yourself: `**bold**`, `_italic_`, `` `code` ``, `~~strike~~`. | ✅ | ✅ |
| `WrapItalic` | ❌ The TUI has no chord for inline markdown — edit the block and type the markers around the text yourself: `**bold**`, `_italic_`, `` `code` ``, `~~strike~~`. | ✅ | ✅ |
| `WrapCode` | ❌ The TUI has no chord for inline markdown — edit the block and type the markers around the text yourself: `**bold**`, `_italic_`, `` `code` ``, `~~strike~~`. | ✅ | ✅ |
| `WrapStrike` | ❌ The TUI has no chord for inline markdown — edit the block and type the markers around the text yourself: `**bold**`, `_italic_`, `` `code` ``, `~~strike~~`. | ✅ | ❌ Strikethrough isn't on the mobile toolbar — type `~~` on each side of the text instead (the bold, italic and code buttons are there). |
| `InsertLink` | ❌ The TUI has no link chord — edit the block and type `[label](url)`, or `[[page]]` to link another page in the workspace. | ✅ | ❌ There's no link button on the mobile toolbar — type `[label](url)` by hand, or use the `[[` button to link another page in the workspace. |
| `Undo` | ✅ | ✅ | ✅ |
| `Redo` | ✅ | ✅ | ✅ |
<!-- END GENERATED: client-parity -->

## Capability parity

The table above covers only actions in the chord catalog — a chord fires a
handler, and `support()` is exhaustive over it.
Page history, the plugin marketplace, a calendar grid, templates, attaching a
file, and pairing a new device have no chord anywhere: they're a button, a
sheet, or a slash command, not a key.
That used to mean "not tracked anywhere" — [RFC 0253](rfcs/0253-client-capability-catalog.md)
closed it with a second exhaustive `match`, over `Capability` instead of
`Action`, reusing the same `Support` states and generated-table mechanism.

**Do not edit the table below by hand** — same rule, same regeneration
command:

```sh
OUTL_UPDATE_PARITY_DOC=1 cargo test -p outl-shortcuts
```

A capability already covered by an `Action` — backlinks (`ToggleBacklinks`),
block properties (`OpenProperties` / `AddProperty`), reminders
(`OpenReminders` / `InsertRemind`) — stays in the table above and is
deliberately **not** duplicated here; a second entry for the same fact is
the drift this RFC exists to prevent.

<!-- BEGIN GENERATED: capability-parity -->

| Capability | TUI | Desktop | Mobile |
|---|---|---|---|
| `PageHistory` | ❌ Page history isn't in the TUI — open the same page in the desktop app and use the ⏱ button to see what the op log recorded. | ✅ | ✅ |
| `PageRename` | ✅ | ✅ | ✅ |
| `PageMerge` | ✅ | ✅ | ✅ |
| `PluginMarketplace` | ❌ Browsing and installing plugins from a marketplace isn't in the TUI — install by id from a terminal with `outl plugin install <id>`, or use the desktop or mobile app. | ✅ | ✅ |
| `Calendar` | ⚠️ The TUI's month grid shows which days have journals but can't open one — press `g [` / `g ]` to step a day, or open the quick switcher (Ctrl+P) and type the date (YYYY-MM-DD) to jump straight there. | ✅ | ✅ |
| `Templates` | ✅ | ✅ | ✅ |
| `Assets` | ✅ | ✅ | ✅ |
| `PeerPairing` | ❌ Pairing a new device isn't in the TUI — run `outl peer pair` or `outl peer qr` from a terminal, or pair from the desktop or mobile app. | ⚠️ The desktop can host a pairing (show the QR / ticket) but has no camera to scan one — to join an existing workspace from a desktop, run `outl peer pair` in a terminal. | ✅ |
| `ReminderNotificationActions` | ❌ Reminder banners can't carry buttons here — open the reminders list (g n in the TUI, Cmd/Ctrl+Shift+R on desktop) to snooze or tick off what came due. | ❌ Reminder banners can't carry buttons here — open the reminders list (g n in the TUI, Cmd/Ctrl+Shift+R on desktop) to snooze or tick off what came due. | ✅ |
| `NestedPages` | ⚠️ The TUI lists nested pages but can't open one from that list — press Ctrl+P and type the page name (`os/linux`) to jump there. The list can't be folded in the terminal either; it always shows. | ✅ | ✅ |
| `ToolbarOrderLock` | — _There's no on-screen toolbar to pin here — these actions have fixed keyboard shortcuts, so they never move._ | — _There's no on-screen toolbar to pin here — these actions have fixed keyboard shortcuts, so they never move._ | ✅ |
| `ToolbarCustomization` | — _There's no on-screen toolbar to customize here. These actions are reached from the keyboard._ | — _There's no on-screen toolbar to customize here. These actions are reached from the keyboard._ | ✅ |
| `OpenExternalFile` | — _A file manager has no terminal client to hand a file to — open the file in the desktop app, or paste its text into a block._ | ✅ | ❌ Opening a file into outl from another app isn't wired up on mobile yet — send it to a computer and open it there, or paste the text into a block. |
| `TableRendering` | ⚠️ A table wider than the pane wraps instead of scrolling sideways — every row is still there, the columns just stop lining up. Widen the terminal, or open the page in the desktop app. | ✅ | ✅ |
| `Trash` | ✅ | ✅ | ✅ |
| `AutomaticBackups` | ✅ | ✅ | ❌ Automatic backups need `git`, which phones don't have — a computer syncing this workspace snapshots it for you. Your notes are still safe here: deleting is never permanent, and every edit syncs to your other devices. |
| `QuickCapture` | ⚠️ There's no one-key capture here. Press `t` to jump to today's journal, then add the block there. The quick switcher (`Ctrl+P`) takes you back. | ⚠️ There's no one-click capture here. Press Cmd+J to open today's journal, then add the block at the end. The quick switcher (Cmd+P) takes you back. | ✅ |
| `CaptureOutsideTheApp` | ⚠️ A line captured with `outl capture` lands the next time you start outl here — the desktop and phone apps pick one up while they're running. | ⚠️ Capturing from outside the app runs `outl capture "your line"` — wire it to a Shortcut, a macOS Service or a hotkey and it lands here on the next window focus. | ✅ |
| `TaskList` | ❌ There's no task list here yet. Add a `query` code block with `status: open` to any page and it lists every open task in the workspace. | ✅ | ✅ |
| `TaskSubtasks` | ❌ There's no task list here to expand. A task's subtasks are its children in the page, so open the page and unfold the task. | ❌ The task list doesn't expand subtasks here. Open the task to see its subtasks in the page. | ✅ |
| `DiagramRendering` | ❌ The terminal keeps a mermaid fence as source. Open the page in the desktop or mobile app to see the diagram. | ✅ | ✅ |
| `SlashCommandMenu` | ✅ | ✅ | ⚠️ The `/` menu opens in a page's own blocks. In a block you edit from "Linked from", it isn't there yet — open the block's page to use `/` on it. |
| `SlashDatePicker` | ✅ | ✅ | ⚠️ `/date` opens the calendar in a page's own blocks. In a block you edit from "Linked from", open the block's page first, or type the day as `[[YYYY-MM-DD]]`. |
| `CrashReportingOptOut` | ❌ Crash reporting is switched from the terminal here — run `outl telemetry off` to stop sending reports, or `outl telemetry status` to see where it stands. | ✅ | ✅ |
| `CrashReportingDisclosure` | ❌ Crash reporting is on, and the terminal does not announce it the way the apps do — run `outl telemetry status` to see where it stands, or read the full list of what a report carries at outl.app/privacy. | ✅ | ✅ |
| `AboutAndSupport` | ❌ The terminal has no About screen. Run `outl --version` for the build you are running, and the project, its issue tracker and its sponsor page are at github.com/outlmd/outl. | ✅ | ❌ The phone app doesn't show its version or link out yet. Check the build in the App Store or TestFlight, and open github.com/outlmd/outl in a browser to report something or support the project. |
| `PageEmbed` | ✅ | ✅ | ✅ |
| `BacklinkInlineEdit` | ✅ | ✅ | ✅ |
| `BacklinkOpenContext` | ✅ | ✅ | ✅ |
| `BacklinkFilter` | ❌ The terminal lists every backlink to the page, even when the desktop app saved a filter for it. The desktop app can narrow them, and the phone shows that filter. | ✅ | ⚠️ The phone shows the filter saved for this page and lets you remove a part of it with ×. Adding one is in the desktop app. |
| `UnlinkedReferences` | ✅ | ✅ | ✅ |
| `BlockquoteToggle` | ❌ There's no one-gesture blockquote here yet. Type `> ` at the front of a block to quote it, and delete those two characters to unquote it. On a task block it goes after the marker rather than before it, which is what keeps the checkbox. | ✅ | ✅ |
| `PasteUrlOverSelection` | ✅ | ✅ | ✅ |
| `DragToSelectBlocks` | ⚠️ Dragging across blocks selects them once `[tui] mouse_capture = true` is set in `outl.toml`. It is off by default because it replaces the terminal's own text selection. Without it, press `V` to start a range and `j` / `k` to grow it. | ✅ | ⚠️ On the phone a drag scrolls the page. Long-press a block, choose "Select blocks", then tap another block to grow the range. |
| `TextSize` | ✅ _native — The terminal sets the text size. Change the font size in your terminal's settings._ | ❌ Settings → Font size is saved but the desktop doesn't apply it yet (issue #631). The text stays at its default size until that lands. | ✅ |
| `CopyInlineTarget` | ❌ There's no copy for one link, ref or tag here. `yy` copies the whole block as markdown, and the terminal's own selection copies any part of it. | ✅ | ❌ Long-press acts on the whole block, so there's no copy for one link, ref or tag yet. Tap the block to edit it, then select the text and copy it. |
| `ImageViewer` | — _The terminal can't draw images, so a block shows a placeholder for one. Open the page in the desktop or mobile app to see it._ | ❌ Clicking an image doesn't open a viewer on the desktop yet. Open the file from the workspace's `assets/` folder in another app to see it larger. | ✅ |
| `JournalStream` | ⚠️ The TUI shows one day at a time; moving past the last block continues into the previous day that has something written. | ✅ | ✅ |
| `RecoverFailedWorkspaceOpen` | ⚠️ If the workspace can't be opened, outl prints why and exits. Fix the cause and run it again, or pass a different folder as the argument. | ✅ | ⚠️ If the workspace can't be opened, outl shows why. Quit and reopen outl to try again. There is no retry button here yet. |
| `PluginPageView` | ⚠️ The terminal shows a plugin's text views only. A rich view shows a note instead; open the page in the desktop or mobile app to see it. | ✅ | ✅ |
| `WritingAssistants` | — _A terminal shows the block as characters, not as a text field, so writing assistants cannot read or correct it. Edit the block in the desktop app._ | ✅ | ✅ _native — Corrections come from the phone's keyboard: its own spell check, or a keyboard app such as Grammarly's._ |
<!-- END GENERATED: capability-parity -->

## What this table does not cover

Both tables cover the three clients that render an outline — TUI, desktop,
mobile.
The CLI and the MCP server are deliberately out of scope: they expose
operations (`outl search`, `outl_batch`, …), not user-facing capabilities, so
the gap between them and the GUI clients is a vocabulary mismatch rather than
a missing feature.
That is sub-project D of the client convergence effort
([#255](https://github.com/outlmd/outl/issues/255)), not a closed gap and not
this document's job.

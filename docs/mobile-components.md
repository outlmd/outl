# Which mobile component owns what

`Journal.tsx` and `BlockRow.tsx` were the two largest files in the repo, and most of each is now a sibling module.
This is the map: what came out, what each piece owns, and which shape of new code belongs where.

Moved out of [`crates/outl-mobile/CLAUDE.md`](../crates/outl-mobile/CLAUDE.md), which is loaded into the model's context on every session in that crate.
These sections are reference: you read one when you touch that component.
The rules that hold whatever you are editing stayed in `CLAUDE.md`.

What the user experiences, feature by feature, is [`docs/mobile-ux.md`](mobile-ux.md).
The user guide is [`docs/mobile.md`](mobile.md).

## Surface index: what a user touches, and where it lives

A lookup from the thing on screen to the file that owns it and the page that explains it.
User-facing behaviour lives in [`mobile.md`](mobile.md); the rules a contributor must keep live in the pages in the last column.

| What the user sees | Component or module (`crates/outl-mobile/src/`) | Contributor page |
|---|---|---|
| Header, title, sync dot, gear | `components/JournalChrome.tsx`, `JournalHeader.tsx` | [mobile-internals.md → Sync dot](mobile-internals.md#sync-dot--refresh-iroh-driven) |
| Week strip, calendar | `WeekStrip.tsx`, `Calendar.tsx`, `lib/day-swipe.ts`, `lib/week.ts` | this page |
| Bottom bar | `BottomBar.tsx` | [mobile-ux.md → Bottom bar](mobile-ux.md#bottom-bar) |
| Search, new page, rename, merge | `PageSwitcher.tsx`, `PageSwitcher.page-actions.tsx`, `PageNameSheet.tsx` | [mobile-ux.md](mobile-ux.md#search-sheet--what-one-box-lists-and-when-it-asks-the-backend) |
| `+` quick capture sheet | `CaptureSheet.tsx`, `Journal.capture.ts` | [mobile-ux.md → Capturing](mobile-ux.md#capturing-without-opening-the-app) |
| Tasks list, with inline subtasks (spread / pinch, disclosure button, progress) | `TasksSheet.tsx` (the sheet), `TasksSheet.row.tsx` (a row, its subtasks and the sheet-local expansion), `lib/pinch-spread.ts` (the recogniser, which only dispatches `outlpinch` and keeps the `fingersDown()` count long-press asks), wording from `@outl/shared/tasks` | [mobile-ux.md → Two-finger spread](mobile-ux.md#two-finger-spread--pinch-expand-a-tasks-subtasks) |
| Count at the end of a cited block, and the sheet of what cites it | `BlockBody.tsx` (the count), `BlockRefsSheet.tsx`, `Journal.blockRefs.ts`, `Journal.embeds.ts` (`refCounts`) | this page |
| Reminders list and authoring | `RemindersSheet.tsx`, `RemindSheet.tsx`, `lib/remind-fields.ts`, `lib/quiet-hours.ts`, `lib/reminder-actions.ts` | [mobile-internals.md → Reminders](mobile-internals.md#reminders-remind) |
| Block row, bullet, checkbox, swipe-to-delete | `BlockRow.tsx`, `BlockBody.tsx`, `BlockMarkers.tsx`, `SwipeRow.tsx`, `lib/long-press.ts` (both ignore a second finger); a task with children also folds on spread / pinch, see [mobile-ux.md](mobile-ux.md#two-finger-spread--pinch-expand-a-tasks-subtasks) | below |
| Long-press menu | `BlockContextMenu.tsx`, `Journal.context-actions.ts` | this page |
| Full-screen image viewer | `ImageViewer.tsx` (gesture plumbing), `lib/pinch-zoom.ts` (where the image ends up), opened by `BlockReadBody` through `MarkdownInline`'s `onImageOpen` | [mobile-ux.md → Images](mobile-ux.md#images-tap-to-view-pinch-inside-the-viewer) |
| `/` menu, emoji and ref chips above the keyboard, the `/date` sheet | `Journal.suggester.ts`, `Journal.slash.ts`, `Journal.slash-actions.ts`, `Journal.date-pick.ts`, `Calendar.tsx`, `lib/native-suggester.ts`, the iOS strip in `swift/OutlKit/Suggester` | [mobile-ux.md → Slash menu](mobile-ux.md#slash-menu) |
| Range selection and its bar | `SelectionToolbar.tsx`, `lib/block-selection.ts`, `Journal.selection-ops.ts` | this page |
| Keyboard toolbar | iOS: `swift/OutlKit/Toolbar`, `gen/apple/Sources/outl-mobile/{OutlToolbar,OutlFadingStrip}.swift`; Android: `KeyboardAccessory.tsx`, `KeyboardToolbar.tsx`, `FadingScrollRow.tsx`, `ToolbarGlyph.tsx`, `lib/toolbar-strip.ts`; settings: `components/settings/{ToolbarSettingsPage,ToolbarPreview,ToolbarItemRow,ToolbarCommandPicker}.tsx`, `toolbar-reorder.ts`; also `Journal.toolbar.ts`, `lib/{toolbar-commands,fence-edit,table-edit}.ts`; catalog and layout rules in `@outl/shared/toolbar` | [mobile-ux.md → Keyboard accessory bar](mobile-ux.md#keyboard-accessory-bar-android-web-bar--ios-native-bar) |
| Properties and page history | `PropertiesSheet.tsx`, `HistorySheet.tsx` | [mobile-internals.md](mobile-internals.md#properties-key-value--the-sheet-issue-13) |
| Trash, restore a deleted block | `TrashSheet.tsx`, `commands/trash.rs` | [client-page-lifecycle.md](client-page-lifecycle.md) |
| Pairing, devices, export | `DevicesSheet.tsx`, `commands/peers.rs` | [mobile-internals.md → Peer / device management](mobile-internals.md#peer--device-management-outl_peer_list--outl_peer_remove) |
| Settings (full-screen page, pushed subpages; primitives in `settings/ios-list.tsx`) | `SettingsSheet.tsx` | [mobile-internals.md → Settings](mobile-internals.md#settings-settingssheettsx--the-first-preferences-surface) |
| First run | `Onboarding.tsx`, `GuideSheet.tsx`, `lib/chrome-tour.ts` | [mobile-internals.md → First-run onboarding](mobile-internals.md#first-run-onboarding) |
| Plugins | `PluginSheet.tsx`, `PluginViewOverlay.tsx`, `PluginFence.tsx` | [mobile-internals.md → Plugins](mobile-internals.md#plugins) |
| Templates | `TemplateSheet.tsx` | [mobile-ux.md → Insert template](mobile-ux.md#insert-template-structural-templates) |
| Pull to refresh | `PullToRefresh.tsx` | [mobile-internals.md → Sync dot](mobile-internals.md#sync-dot--refresh-iroh-driven) |
| Widget, Control Center control, share extension, App Intent | `src-tauri/gen/apple/OutlWidget`, `OutlShare`, `Sources/outl-mobile/OutlAddToTodayIntent.swift` | [`IOS-EXTENSIONS.md`](../crates/outl-mobile/IOS-EXTENSIONS.md), [ios-platform.md](ios-platform.md) |
| Android widget, quick settings tile, share target | `src-tauri/gen/android/.../OutlCaptureWidget.kt`, `OutlCaptureTile.kt`, `OutlShareActivity.kt` | [android-platform.md → Capture](android-platform.md#capture-from-outside-the-app) |

A new user-visible surface needs a row here and a section in [`mobile.md`](mobile.md).

## `Journal.tsx` and what has been split out of it

`Journal.tsx` is the mobile app's one large component and the single biggest file in the repo.
It reached 3,212 lines because the frontend sat outside `file-size-guard.sh`, which only read `.rs` until 2026-09 — so nothing ever warned.

Ten pieces are now siblings, and new code of any of those shapes belongs there rather than back in the parent:

- **`JournalHeader.tsx`** — `JournalHeader`, `PageHeader`, `ChevronLeft`, `ChevronRight`.
  Pure render: props in, markup out, no state and no commands.
  `PageHeader`'s rename affordance is held to that: the pencil and the tap are props, and the sheet state and the command live in `Journal.rename.tsx`.
  A `createSignal` in here would be the first exception, and the props stay read lazily, because a destructured prop freezes at first render in Solid.
- **`Journal.rename.tsx`** — the page title's rename door: the sheet state, `armKeyboard()` before it renders, and the `@outl/shared/pages/rename-merge` flow behind it.
  It owns no wording and no order of events; both belong to that shared module, so the phone and the desktop cannot ask the merge question differently.
- **`Journal.toast.ts`** — which tone a message gets.
  A rename or merge summary is a success and a failure is destructive, and the toast had one tone (red, with a warning glyph) until it carried both.
- **`Journal.context-actions.ts`** — `buildContextActions` plus its only helper `locateSiblings`.
  A pure function from (block id, page view, handlers) to the typed row list `<BlockContextMenu>` renders.
  It has no Solid import at all, which is why it is `.ts` and not `.tsx`.
  `Journal.buildContextActions.test.ts` drives it directly.
- **`Journal.toolbar-dispatch.ts`** — `dispatchToolbarAction(action, handlers)`, the switch both keyboard bars fire through, plus the tap counting that feeds MFU and the settings sheet.
  Same shape as `Journal.context-actions.ts`: a pure function from (action, handlers) to effects, no Solid import, so it is `.ts` and `Journal.toolbar-dispatch.test.ts` drives it directly.
  It counts the tap **before** routing it, so a button pressed with nothing focused still registers — the user pressed it, which is what MFU measures.
- **`Journal.block-ops.ts`** — `createBlockOps(deps)`, every operation on **one** block: toggle TODO, delete (and its prompt), copy / paste / cut / copy-ref, indent, outdent, move, and the external-clipboard `pasteMarkdownAt`.
  Each structural op is the same four-step shape (page id → one command through `withError` → fold the `PageView` back in → haptic), which is why they belong together and why the shape is the module's contract. The clipboard ops are the exception: `copyBlock` and `copyBlockRef` resolve no page id and buzz for nothing, because neither mutates the workspace.
  Handed accessors, never values: `Journal` passes `pageId` / `view` / `editingId` as functions, because a destructured prop (or dep) freezes at first render in Solid.
  **No handler reads `this`**, which is what lets `Journal` hand every one of them to `<BlockRow />` as a prop: they are always called detached from the object, and a `this.` would break there silently. Most are method shorthand on the returned literal, which is fine for exactly that reason; `performDelete` is a named function because `requestDelete` calls it internally. `Journal.block-ops.test.ts` pins the detached case rather than the spelling.

- **`Journal.landing.ts`** — `createBacklinkLanding(deps).jump(link)`, what a tap on a backlink's breadcrumb does: open the source page through `onOpenPage`'s route (`openJournalFor` for a journal), pick the target with `landingTarget`, call `unfoldAncestors` only when `needsUnfold` says a fold is in the way, paint the view **once**, then scroll to centre and mark the block landed (`lib/landed.ts`).
  A sibling module because `Journal.tsx` sits at its size baseline; `Journal.tsx` holds a single instance.
  It drops the jump when a newer one started or the page changed during an await, and an unfold that rejects still lands, with the error on the status line.
  Contract: [`client-backlinks.md` → The breadcrumb opens the page at its parent](client-backlinks.md#the-breadcrumb-opens-the-page-at-its-parent).
- **`Journal.selection-ops.ts`** — `createSelectionOps(deps)`, the touch-native range selection (RFC 0254 phase 3) and every op over N blocks.
  Extends `JournalBlockDeps` because a range op is N single-block commands plus a range.
  Split from `Journal.block-ops.ts` on the **question** ("what is selected, and what happens to N blocks" vs "what happens to one"), not the line count — the standard `backlinks_index.rs` → `backlinks_keys.rs` set.
  The walk order is the subtle part and is pinned by test, not comment: indent walks top-down, **delete walks bottom-up** (a delete has to take children before parents or the parent trashes the subtree and the follow-up fails).
  The two moves do not walk the raw slice: they walk `rangeMoveTargets`, the selection's roots, behind `createMoveGate()`, so a parent selected with its children moves as one unit and a held press cannot read edges the last one has not repainted (a move-down still goes bottom-up, because it has to clear the block below the range first; a delete has to take children before parents or the parent trashes the subtree and the follow-up fails).
  *What* the range contains is not decided here at all — `visibleRangeSlice` in `@outl/shared/outline` owns it (and `rangeMoveTargets` narrows it for a move), so this client and the desktop cannot disagree about it. The first version of this module carried a comment claiming it "mirrors the desktop's `applyVisualBlockOp` exactly", which is a parity invariant nothing could fail.

- **`Journal.listeners.ts`** — the four listeners the journal installs, over four backend events and one webview event, plus `navigateDeepLink` which the cold-start path calls directly.
  The backend events are `deep-link://navigate`, `ref-projection-failed`, and `projection-write-failed` + `workspace-ready` together.
  The fifth subscription is `installFileDrop`, a webview drag-and-drop event rather than a backend one — it breaks in the webview and is debugged there, not in the Rust bridge.
  **`installJournalListeners` is the one entry point the component calls**, the shape `installJournalPolls` already has, so which listeners exist is one fact in one place.
  Four call sites in `Journal.tsx` was four chances to add a listener here and never reach it, which is how `ref-projection-failed` had a subscriber on the desktop and nothing at all here.
  They must still be **called from inside the component body**: `onCleanup` needs a Solid owner, and there is deliberately no `runWithOwner` wrapper hiding that.
  The ordering rule they exist to hold in one place — arm `onCleanup` **synchronously**, before the dynamic `import()` resolves, then dispose a late-arriving handle — has exactly one implementation, `armCleanup()`. Registering cleanup inside the `.then()` instead leaks the listener on a fast unmount, invisibly; `Journal.listeners.test.ts` holds the import open, unmounts, and releases it, so that window is covered rather than described.
  Its `listen` mock **keeps the callback**, which is what makes the listener bodies testable: the deep-link mid-edit guard, the `workspace-ready` branch and the on-page / off-page routing of a refusal are each pinned by a test that fails when the branch is inverted. A mock that drops the callback leaves all three deletable with a green suite.

- **`JournalDeleteDialogs.tsx`** — both delete confirmations (single block, and range) plus the copy that goes in them.
  `Journal` keeps the pending-delete signals and the `performDelete*` calls; this only renders and reports back.
  The **wording** is what made the pair worth extracting together — pluralising a count, warning about children, "can't be undone" — since two copies of that drift into saying different things about the same action.
  The markup is one `<ConfirmDialog />` each and would not have earned a file on its own.

- **`PageSections.tsx`** — everything below the outline, in order: the backlinks card (`<BacklinksSection />`) and the nested-pages list (`<NestedPages />` from `@outl/shared/namespace`, issue #275).
  **It draws nothing while the outline is zoomed into a block** (`zoomed`, handed down from `Journal`'s `focusView()`), and `Journal` hides the page's own `key:: value` row on the same condition: the header is a *block* there, so the page's backlinks under it are a wrong answer rather than a noisy one.
  Both facts live in `Journal.tsx`'s JSX, so `PageSections.test.tsx` pins them by reading the source, the way the `backlinks` prop's own contract already is.
  The twin of the desktop's `PageSections.tsx`, and the reason the two sections live in one component rather than one inside the other: they look alike and answer different questions — backlinks point *at* this page, nested pages live *under* its namespace.
  `Journal` keeps the navigation, passing a single `onOpenPage(slug, kind)` that both sections route through, so the journal-vs-page opener choice has one owner instead of one per section.
  **A backlink's ancestor breadcrumb is `<CrumbTrail />` (`@outl/shared/markdown`), never a `join` of `crumb.text`** — a crumb carries inline tokens, so the trail renders like any other block. A tap on the line opens the source page (`Journal.landing.ts`); a tap on a ref or tag inside it navigates instead.
  The desktop's `InlineBacklinks` wraps the same component, which is what stops one client drawing markdown source while the other renders it; `BacklinksSection.test.tsx` is this side of that net.
That opener is `openView` (`Journal.navigation.ts`), not `applyView` — see that module's entry above.
  **Nothing here draws until the scan answers for the page on screen** (`lateSectionVisible`, `@outl/shared/outline`).
  `Journal` is what makes that true: `createResource` keeps its last value through a source change, so the raw accessor left the page the user just left answering for the one they opened, while the card said "No backlinks yet" over a scan still running.

- **A backlink row is a place you can work, not just a destination.**
  Tapping it opens `<BacklinkRowEditor />` over this client's own `EditableTextarea`; the card header is what still opens the source page, and the checkbox toggles the task there.
  `BacklinkCheckbox` **drew task state and performed nothing** until this landed — its own doc said so, and the way out it named was to leave for the source page.
  Which `(page, block)` a gesture targets is `@outl/shared/backlink-edit`'s — an orphan row has no page to address, so it is **inert**: no editor, no sheet, no jump.
  Three rules with a failure mode each.
  **`editBacklinkBlock` / `backlinkRowOp` / `createBacklinkSibling`, never the `block.rs` twin**, which tolerates a stale id — as a backlink's routinely is.
  The twin appends to a page the user cannot see, or re-parents a peer-trashed block *inside* the trash and reports success.
  **Commit on blur**, because the commit projects and then rescans `O(blocks-in-workspace)` (invariant 15).
  And **a refusal keeps the editor up on its draft**, since nothing was written.

  **The section reports, the host decides.**
  `onEditCommitted({ sourcePageId, view })` is the whole upward surface: this card never learns the open page's id, because `backlinkCommitPlan` needs *both* ids and only `Journal.backlinks.ts` holds them.
  A section taking `openPageId` plus an `onApplySourceView` was one question split four ways, with `PageSections` threading props it never read.

- **Children are rows of their own.**
  Each child of a citing block is a separate tap / long-press target (44 pt minimum) outside the parent's container, so a tap on a child edits the child, and the long-press sheet is built per node.
  `@outl/shared/backlink-edit`'s `flattenBacklinkRows` gives the draw order and `backlinkEditTargetFor(link, node)` the target.

- **`BacklinksSection.row-ops.ts`** — `createBacklinkRowOps`: every mutation a row can perform,
  and all of the section's state (editing, pending, the sheet's row, the delete prompt), so the component carries no signals of its own — the arrangement `Journal.remind.ts` and `Journal.embeds.ts` already use.
  **Mobile has no chord surface at all**, so where the desktop binds a key, a long press offers a row in the same `<BlockContextMenu>` the outline uses:
  task state, create below / above, indent, outdent, both moves, delete, each routed to the source page.
  The list is `buildBacklinkContextActions` in `Journal.context-actions.ts`, beside the outline's,
  and the eight rows it draws take their label and glyph from the same `SHARED_ROWS` table the outline's sheet reads — two icon literals is how one action comes to look like two.
  **There is no mark-done row**, here or anywhere on this client: `Action::MarkDone` is `Missing` on mobile, and row one cycles task state through to DONE instead.
  `Capability::BacklinkInlineEdit` covers the other nine operations for exactly that reason — a capability row may not claim an operation this client has nowhere.
  Three decisions in it, each written down because the honest answer is not the obvious one:

  - **Indent / outdent / move ship with no nudge and no `enabled` guard.**
    On the citing block's row they have no visible result (its siblings are not drawn), which was weighed and accepted; on a child row they do — the capability row says `Full` for this client, and the TUI's `Partial` on it is about a missing source-page gesture rather than about these three.
    The outline's builder hides a move at the ends by resolving a sibling index, and a backlink row has no sibling list on screen, so guessing that position is worse than offering both.
  - **Create below / above ship, with the row editor on the new block.**
    Below a citing block is its first child (`outl_actions::backlinks_create`), so the row appears once the backlinks refetch and `createBeside` opens the `BacklinkRowEditor` on it.
    Those rows set `armsKeyboard`, so the keyboard is raised inside the tap, where iOS allows it.
    Above a citing block is a sibling that cites nothing and no row draws, so the user is told where it went; that row alone omits `armsKeyboard`, which would raise the keyboard over a textarea that never mounts.
    The verdict is `backlinkCreatedElsewhere(...) === null`, the same function that words the notice, so the two cannot disagree.
    `createBacklinkSibling` is passed the row's depth, because the rule needs it.
    The sentence is `@outl/shared/backlink-edit`'s `backlinkCreatedElsewhere`, which is `null` for below at any depth and for a descendant row, and `Journal.backlinks.ts` passes it the open page id, because it returns `null` when the source page *is* the one on screen.
  - **Delete asks when the block has children**, through `<BlockDeleteConfirm />` — the same prompt and wording the outline raises (`JournalDeleteDialogs.tsx` owns both).
    The citing block's children are drawn under it now, so the count is real, where it used to be always zero and the prompt never appeared.

  **The card takes one write at a time**, and the guard is card-wide rather than per-row because the re-ask replaces every row.
  Every op is a cross-page mutation plus an `O(blocks-in-workspace)` scan, so the window is long enough for a second gesture to land in it —
  a tap back into a blurred-but-mounted editor, a double tap on a checkbox, a long press that was still reachable — and **none of these ops is idempotent from the user's seat**: a second toggle flips the task back.
  **A timeout is not the guard** and would be worse than none: fire one while the write still lands and the user retries, so the task flips twice.
  The row is dimmed and `aria-busy` while pending; only the **acting** row shows it, so a gesture refused on another row of the card is silently dropped — recorded, not claimed fixed.
  **The direction toggle is behind the same guard**, wrapped in this component rather than in the host: a reorder is a write too, and the host holds `onToggleOrder` but not `pending`.

- **`Journal.backlinks.ts`** — `createBacklinkCard`: the card's direction (issue #142) and what happens after a mutation through one of its rows.
  Both go through **`mutate`, never the resource's `refetch`** — a refetch flips `loading`, and the rule above hands `undefined` down while that is true, so it would unmount the card the user just typed into for the length of the scan.
  This is also where `backlinkCommitPlan` runs, read **before** `applyView` replaces `view()`: `applyView` happens only when the mutated page *is* the page on screen (a page can cite itself), and the re-ask is unconditional.
  **`committed` resolves only once the fresh rows are in**, and the section awaits it before closing its editor —
  close on the write's own reply and the row renders the pre-edit tokens it still holds, so the user watches their edit revert and then reappear.

- **`Journal.boot.ts`** — `createJournalBoot`: the two workspace-open paths (`loadTodayWithRetry`, `pullAndReload`).
  Every await in here is capped. The open is the one the journal's skeleton waits on, so an uncapped call there is not a slow page, it is a page that never comes back.
- **`Journal.polls.ts`** — `installJournalPolls`: the connectivity listeners and every ticker (peers 3s, reminders 30s).
  Armed in the body so `onCleanup` owns the right scope, started only after the boot load settles.
- **`Journal.navigation.ts`** — `createNavigation(deps)`: `openView` (a page the user asked for) and the `resetForNavigation` behind it.
  Its own module because `applyView` cannot answer the question it asks. `applyView` compares slugs, which is the right net for "the page changed however it happened" and blind to the case that bit: **asking for the page you are already on.**
  Today's journal is usually the open page, so the Today button, the week strip's current day, a `[[ref]]` pointing back here and a deep link to this page all resolved to the same slug, and the zoom they were supposed to leave stayed up with nothing on screen moving.
  `Journal.day-nav.ts` and the deep-link listener take `openView` rather than `applyView` for that reason; a commit, a background poll, a peer reload and a capture into today keep `applyView` and keep the zoom.
- **`Journal.caret-nav.ts`** — `createCaretNav(deps)`: an arrow key that walks out of the block being edited, with a hardware keyboard.
  The decision is `@outl/shared/caret-nav`'s, so what is here is the ordering, and both halves of it have a failure mode.
  **The answer is synchronous and the work is not**: the textarea decides whether to swallow the key from the return value, while the commit is a backend round-trip — so the target is resolved up front and the commit runs behind it.
  **The commit lands before the neighbour is opened**, because `commitEdit` ends with `setEditingId(null)`; opening first would drop the user straight back out of Insert.
  A commit that fails moves nothing, since `commitEdit` keeps the editor open on the draft and walking away from that would strand text the user can no longer see.
  `commitEdit` **resolves `false`** on that path rather than rejecting, so the step reads its answer; catching a rejection alone let `startEdit` overwrite the unsaved draft.
  A key repeat landing while a step is in flight is swallowed, so a held arrow never commits the same draft twice.
  The caret is handed over through a pending offset applied in `onTextareaMount` rather than a prop threaded down three components: the element is what has to be written to, `Journal` already receives it there, and `parkCaret` survives the Solid `value=` re-binding that a raw `setSelectionRange` loses on iOS.
  `openAt(id, text, caretChars)` is the other way in: it sets the pending caret at a **codepoint** offset and runs `startEdit`, with no commit, so the caller must already be out of Insert.
  The `/date` sheet reopens the block through it.
- **`Journal.suggester.ts`** — `createNativeSuggester(deps)`, the chip strip above the keyboard (iOS native, Android `SuggesterStrip`): one ordered list of branches, `...leading`, then emoji, then ref.
  The first branch whose `detect` answers publishes.
  A key equal to the last one is not fetched again, and a reply a newer query overtook is dropped.
  A pick is offered to each branch's `pick` in order, and the first that claims it stops the walk.
  Ref is the catch-all for every kind but `emoji`, so a new chip kind must be claimed by a leading branch.
  It must be called **synchronously inside the component owner**, after `selectionOps`, since the slash branch needs `blockOps`, `caretNav` and `newBlock`, which are declared later.
  `applyCompletion` is the one splice (`spliceText`, `parkCaret`, `setDraft`) every pick goes through.
- **`Journal.slash.ts`** — `createSlashBranch(deps)`, the `/` menu as the suggester's leading branch, and `spliceSlash`.
  The list and its rank are `@outl/shared/slash`'s (`buildSlashUniverse` with `datePicker: true`, `rankSlashCommands`, 20 chips at most).
  A row is a `kind: "command"` chip whose slug is `JSON.stringify([plugin_id, command_id])`, which `parseCommandChip` reads back.
  The universe is fetched once per `editingId` (invariant 15), and each source falls back to empty with a `console.warn`, so a plugin host that is down does not take the inserts with it.
  An insert is spliced with no commit, and `/date` goes to `pickDate`.
  Every other row captures the block id, removes the token, `await`s `commitEdit()` and runs only if that resolved `true`.
- **`Journal.date-pick.ts`** — `createDatePick(deps)` and `calendarRoute(pick, nav)`, the `/date` sheet.
  The token is removed and the block **committed before the sheet opens**, because an iOS sheet does not blur the textarea.
  The caret is kept in codepoints of the committed text.
  A tap on a day calls `armKeyboard()` before its first await, resolves the text through `resolveInsertCommand`, splices it into the persisted text and reopens the block with `caretNav.openAt`.
  Anything typed during the round-trip (`takeArmedText`) goes after the link.
  Every path that does not reach `openAt` calls `releaseKeyboard()`, or the user is left typing into an invisible field.
  `calendarRoute` points the one mounted `<Calendar>` at either day navigation or this pick: in pick mode it is titled "Insert a date", opens on today (`selectedSlug = null`), and its close is `cancel()`.
- **`Journal.slash-actions.ts`** — `buildSlashActionHandlers(deps)` and `slashActionRows(...)`, the phone's own actions as `/` rows.
  A row is listed when `listActionSupport()` says mobile is `full` **and** a handler exists, the desktop's rule.
  The name is `ActionSupport.command`.
  Absent on purpose: `EnterInsert*`, `ExitInsert`, `Yank*`, `SelectRange*`, `OpenPicker`, `OpenCommandPalette`, and `NewBlockAbove` / `NewBlockBelow`, whose textarea would mount too late to raise the keyboard.
  `Journal.slash-actions.test.ts` holds every handler key to a plain `✅` in the mobile column of `client-parity.md`.
- **`lib/plugin-reply.ts`** — `applyPluginReply(reply, sink)`, what the user is told about a plugin run: notifications, errors and `ctx.ui.render` overlays.
  `<PluginSheet />`, a plugin's header button and the `/` menu all go through it, so an error reads the same from each.
- **`Journal.remind.ts`** — `createRemindAuthoring(deps)`: which block the "Remind me…" sheet is open on, the rule it opened with, and the write back.
  It owns the signal, like `Journal.embeds.ts`, so the component holds no state for the feature.
  The order is the part with a failure mode.
  The current rule is read **before** the sheet opens and carried as *text*, because a rule that does not parse still has to reach the user: opening a picker on a default would show them a time their block never said.
- **`Journal.embeds.ts`** — `createEmbedResolver(slug)`: the `((blk-…))` / `!((blk-…))` and `![[page]]` resolves for the visible page, called from `applyView`.
  It owns both signals too, so the component holds no state for either.
  The skip rule is the part with a failure mode: a resolve is skipped only when the page **and** that kind's key both match the last one.
  A third kind, `refCounts`, asks `blockRefCounts` once per outline for the count at the end of a cited block; its key is the block ids plus the ref handles, so typing a citation on the page itself refreshes it.
  A resolver whose rows never draw a count passes `{ refCounts: false }` (the backlinks panel, the stream's read-only days).
- **`Journal.blockRefs.ts`**: `createBlockRefs(deps)`: the open block id, the lazy `blockRefBacklinks` load with its race token, and the props `BlockRefsSheet.tsx` takes.
  A tap on a row closes the sheet and calls `createBacklinkLanding(...).jump`, the same landing a backlink breadcrumb uses.
  Keyed on the slug alone, a newly typed ref keeps printing its raw handle until the user navigates away ([#16](https://github.com/outlmd/outl/issues/16)).
  **The two kinds keep separate keys and separate generation counters**, which is the same bug one door along.
  Share them and a newly typed `((blk-…))` cancels the page-embed reply already in flight; the key was recorded before the fetch, so nothing re-asks and the embed renders its literal `![[name]]` until the user navigates away.
  `createMapResolver` is the one implementation of that rule, generic over the kind, so there is no second copy to get wrong.

What is left is ~1,650 lines, almost all of it one `Journal()` function.
That is real debt, not a finished job: what is left is a state/effects question (edit lifecycle, sync signals, the native bridges, the sheet stack), not a "move these functions" question — phases 1-3 were the movable half — and it wants its own plan.
`.github/file-size-baseline.txt` holds the current number, and the CI ratchet means it can go down but not up.

## `BlockRow.tsx` is four files

Same treatment, same reason (846 lines).
`BlockRow` is the **recursion** now: it knows a row has an id and children, so it is where `(id)` is bound onto each callback before it goes down, and where the swipe affordance wraps the row.
The haptics stay on that side on purpose — a buzz is feedback for a *decision* (this delete happened, this TODO flipped), and the decision is made there; `BlockBody` only reports the gesture.

- **`BlockBody.tsx`** — the row's own content: the touch-gesture layer plus the read / edit branch, and the `rowPadLeft(depth)` the parent's guide line is positioned against.
  Three of its rules answer one question — *who already handled this touch?* — and they do not collapse into one.
  A press that starts on a ref must not arm the long-press timer.
  A click a child already consumed must not fall through to "start editing".
  And while a range selection is active, every touch means "extend the range to here".
- **`BlockMarkers.tsx`** — `CollapseTriangle` + `BulletOrCheckbox`.
  Together because they are one column: both reserve their slot even with nothing to draw, so a change to one's width is a change to the other's offset.
  Presentational only — neither knows what a tap means.
- **`BlockTextarea.tsx`** — `EditableTextarea`.
  Its own file because the rules in it are about iOS text input, not about outlines: `beforeinput` rather than `keydown` (WKWebView emits no reliable per-character key events) and `parkCaret` twice around every programmatic `value =`.
  **Its one `keydown` branch is the arrow keys**, and that is not a contradiction of the rule above: cross-block caret nav only ever fires from a *hardware* keyboard (an iPad, or an Android phone with one attached), which does emit reliable key events — the soft keyboard the `beforeinput` rules exist for has no arrow keys at all.
  The contract is **when the key is swallowed**: `onCaretExit` answers synchronously whether the step was taken, and only then does the handler `preventDefault`, so at the outline's edge the webview's own caret motion still happens.
  `@outl/shared/caret-nav` owns the decision and `Journal.caret-nav.ts` owns this client's walk; the desktop wraps the same pair.
  **The third rule is that nothing writes `ta.value` while an IME composes** ([#399](https://github.com/outlmd/outl/issues/399)).
  WebKit reports `selectionStart` at the start of the marked run, so pair completion read `[[` plus the pinyin as an unclosed ref and appended a second `]]`.
  Writing a different string then commits that run as plain text, which is how `nihao` typed inside `[[]]` became `[[]]nihao]]niha]]nih]]ni]]n]]`.
  `BlockTextarea.test.tsx` pins all three handlers, including the one that needs no guard, and the handlers carry the reasoning and what the guard costs.

**A prop this component accepts must reach the recursive call, and `BlockRow.recursion.test.ts` is what makes that fail.**
Two were declared and never forwarded, and both were invisible: optional props, so omitting them compiles.
`BlockRow` withheld `onSetProperty` from `<BlockBody />`, so tapping a `key:: value` chip edited nothing on **every** block; and the recursive `<BlockRow />` dropped `onSetProperty` *and* `onPasteMarkdown`, so a nested block fell back to the browser's literal splice — pasting a spreadsheet range or a markdown table into anything but a root block produced a wall of tabs instead of a table (found while closing [#329](https://github.com/outlmd/outl/issues/329)).
Both are fixed.
The test reads the JSX rather than rendering it (rendering needs haptics, a Tauri bridge and a WKWebView-shaped textarea — mocking all three would pin the mocks, and the defect is in the JSX), and a prop the children legitimately must not have goes in its `NOT_FORWARDED` table with a reason.
Same "declare the gap, don't discover it" shape as `outl_shortcuts::support` and `wire_types.rs`.

### A paste rewrites the block being edited

`pasteMarkdownAt` (in `Journal.block-ops.ts`) is three steps, and the last two are the ones easy to skip: flush the in-flight draft, fold the fresh view in, **then put the host block's new text back into the textarea**.

That third step is the fix for [issue #488](https://github.com/outlmd/outl/issues/488).
`draft` is seeded once by `startEdit`, so stopping at the view left the editor on the pre-paste string and `commitEdit` wrote it back over the paste on the next blur — a link copied out of an email gone from the block and from the `.md`, silently.
The text and the caret come off `PasteReply` (`pasteEditorUpdate`, `@outl/shared/paste`), never recomputed as "where I pasted plus what I sent": the backend built the string and may have inserted a separating space.
Writing it uses the `spliceText` + double `parkCaret` pattern `lib/textarea.ts` owns, and bails when `editingId()` moved during the round-trip.
Regression net: `Journal.block-ops.test.ts` → "pasteMarkdownAt — #488".

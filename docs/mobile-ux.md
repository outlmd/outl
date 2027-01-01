# Mobile UX behaviour

How `outl-mobile` behaves, feature by feature.

Moved out of `crates/outl-mobile/CLAUDE.md`, which is loaded into the model's context on every session in that crate and had grown past the point where that is useful.
These sections are reference: you read one when you touch that feature, not every time you open the crate.
The rules a contributor must not break stayed in `CLAUDE.md`.

Platform plumbing has its own homes: [`docs/ios-platform.md`](ios-platform.md), [`docs/android-platform.md`](android-platform.md).
Anything visual — colours, tokens, spacing, components — is specified in [`DESIGN.md`](../DESIGN.md).
The behaviour rules these sections are instances of — the interaction patterns, the voice a nudge has to pass, which state converges — are in [`UX.md`](../UX.md).

## Bottom bar

Four places and a capture button: Journal, Search, Tasks, Reminders.

- **Journal** jumps to today.
- **Search** opens the one search box over pages, tasks and blocks (issue #364). There is no separate Pages tab.
- **Tasks** opens the task list.
- **Reminders** opens the reminders sheet.
- **+** in the middle writes to today's journal, wherever you are.

Reminders is a tab because it had only a header glyph and a palette entry, and a glyph is not a name.
Tapping a tab closes the other sheets.
The sheets cover the bar, so the lit tab is only visible for Journal.
The bar hides while a block is edited or a range is selected, because the keyboard toolbar owns that space.

## What's what — the first-run walkthrough

One sheet naming the bottom bar, the `+`, the week strip, the month label and the block long-press ([issue #574](https://github.com/outlmd/outl/issues/574)).
It opens once per device on a first launch and is re-openable from **Settings → What's what**.

It is not the 30-second tour (`firstRunTips`, `@outl/shared/polish`), and the split is the point.
That one teaches the **outline** (every line is a block, `[[` links a page) and only ever appears on an empty page, so a user whose journal already has content never sees it — and it names no chrome in any case.
Hence a key of its own (`CHROME_TOUR_KEY`); sharing `TIPS_KEY` would hide this from exactly the person who has been tapping unlabelled buttons for a week.

Two rules it keeps:

- **Nothing in it has to be completed before writing.** No steps, no next, no progress. The backdrop, the drag handle and the button all close it.
- **Any way out counts as read.** Someone who swiped it away has read as much of it as they intend to, and showing it again next launch would be the app not listening.

The copy is mobile-only (`lib/chrome-tour.ts`) because every row names a control that exists on this client; what is shared is the "show it once, then remember" mechanism, which never becomes an Op.

## Opening a ref that may not exist yet

`[[avelino/outl]]`, `[[2026-06-04]]`, `#code-review`, picker entries — every "tap a ref → see a page" path on the frontend goes through **one** Tauri command, `open_ref(target)`, which wraps `outl_actions::page::open_or_create_by_ref`.
The single decision tree (date → journal, else literal/slugified/title match → existing page, else create as page) lives in the shared crate so a frontend regex cannot drift from a backend parser the way it did before `open_ref` existed.

What used to be wrong: the frontend split the journal-vs-page decision with `/^\d{4}-\d{2}-\d{2}$/` and routed to one of two strict-validating commands (`open_journal_for` / `open_page_by_slug`).
`[[2026-13-01]]` matched the regex, hit `open_journal_for`, and surfaced an `invalid date slug` toast — even though falling through to "create a regular page" was clearly the right behaviour.

`open_page_by_slug` is kept for the picker (the picker already hands the command a clean slug from a known page).
`open_journal_for` stays for date-navigation commands (`previousDay` / `nextDay`) whose input is derived from controlled state, not from a user tap.
Every **ref-click** code path on the frontend (`handleRefClick`, `handleTagClick`) must call `openRef` so the decision tree is single-sourced.

`resolve_ref` survives for autocomplete previews ("this ref will land on `<page>`") but is **not** the navigation entry point — for that, always call `openRef`.

## What a `((blk-…))` ref shows

A ref renders the source block's text, and an embed renders it with its subtree.
`MarkdownInline` decides that purely from its `embeds` prop, so the question is only ever *who filled the map*.
`Journal.embeds.ts` owns the answer here: it collects the handles the open outline carries and asks `resolve_embeds` for them.

It is not asked on every commit.
Resolving rebuilds the workspace index, and `applyView` runs after every mutation, so a resolve happens only when the page or the handle set changed — typing a new ref grows the set, navigating changes the page, and both still resolve.
An older answer that lands after a newer one is dropped, since two resolves genuinely race (no workspace lock, a blocking pool) and the skip key already names the newer page, so letting the stale map win would leave the new refs raw until the next edit.

Two places still show the raw handle, on the desktop too:

- a ref inside a **backlink** row, because the handle collection walks the outline and a backlink's source block is not in it (it still navigates when tapped);
- a ref whose source block you are editing **on the page you are looking at**, because that changes neither the slug nor the handle set.
  It settles when you navigate away and back.

A failed resolve is silent on purpose.
The fallback is the raw handle, and a toast here would fire on every commit while a peer is mid-sync.

## Tag autocomplete (`#`)

Typing `#` plus a word opens the same chip strip `[[` opens, listing pages, because a tag is a page.
Tapping a chip inserts the page's **slug**, not its title: `#` has no closing delimiter, so the first space ends the tag and a title like "Deep Work" would tag `#Deep` and leave "Work" in the block as prose.
The chip still shows the human title.

`((` is deliberately absent from this trigger.
The native bridge speaks `PageMeta`, and a block hit is a handle plus a snippet, which is a different shape ([#15](https://github.com/outlmd/outl/issues/15)).

## Slash menu

Typing `/` at the start of a word in a block fills the same chip strip with commands, one chip per row, shown as `/name`.
Word-initial is `detectSlashContext`'s rule, the one the desktop and the TUI use, so `nota /` opens the menu and the `/` inside `[[foo/bar` stays a ref.
The `/` branch is asked before emoji and ref, the desktop's order.

What is listed is not decided in this client.
`buildSlashUniverse` and `rankSlashCommands` (`@outl/shared/slash`) build and rank the rows, so the phone lists the desktop's rows under the desktop's names.
Those are the date and time inserters, `/upload`, `/quote`, each `template: <name>`, every plugin command, and the phone's own actions.
An action row is listed only when the catalog says the phone does it in full **and** `Journal.slash-actions.ts` has a handler for it.
The list is fetched once per edit session, not per keystroke, so coming back into a block sees a template made in between.
A source that fails (the plugin host, say) drops its own rows and leaves the rest, and that list is not kept: the next `/` asks again.
A `/` inside an open `[[` or `((` is part of the title, so `[[Read /` keeps the page chips.
A pick that commits first (`/quote`, a template, a plugin) makes the field read-only while it saves, so a letter typed then is refused rather than lost.

What a tap does depends on the row:

| Row | What happens |
|---|---|
| A text inserter (`/date-today`, `/time-now`, …) | The catalog's text replaces the `/token` at the caret. No commit, so the keyboard stays up. |
| `/date` | The date sheet below. |
| `/quote`, `/upload`, a template, a plugin, an action | The token is removed, the block is committed, then the row runs on that block. |

The block id is captured before the commit, because the commit leaves Insert and there is no block left to ask.
A commit that fails runs nothing.

**`/date` reuses the calendar sheet**, titled "Insert a date" and opened on today.
Before the app knows which day today is, `/date` refuses with a message instead of opening on a guessed month, the same as the desktop.
The sheet's grid is `@outl/shared/date-picker`'s `monthGrid`, the one the desktop and the TUI draw.
The block is committed before the sheet opens, explicitly: on iOS a sheet over the page does not blur the textarea.
A tap on a day raises the keyboard inside the tap (`armKeyboard`, before the first await), asks the catalog for the day's text (`resolveInsertCommand`), and reopens the block with `[[YYYY-MM-DD]]` where the token was and the caret after it.
Anything typed during that round-trip lands after the link.
The backdrop or a drag down cancels: the block reopens at the caret with the token gone.
If the block is gone or the catalog refuses, the keyboard is released and the error goes on the status line.
A typed offset (`+3d`) is TUI-only.

**Backlink rows have no `/` menu.**
Their editor has no suggester, so `[[`, `#`, `:` and `/` open nothing there.
The catalog records it: `SlashCommandMenu` and `SlashDatePicker` are `Partial` on mobile, with the sentence in [`client-parity.md`](client-parity.md).

## Search sheet — what one box lists, and when it asks the backend

Pages, Tasks, Blocks and Actions in one pass, ordered by `@outl/shared/palette`; a leading `>` narrows to Actions.
Each section opens at three rows with the rest behind its "N more", **except Pages with an empty query**, which opens at 25.
With no query that list is the whole graph in slug order rather than a ranking, so three rows showed three pages from whatever sorts first.
ISO journal days sort last, so a journal-heavy workspace opened on 2019 and nothing recent was reachable without typing.
25 is the cap the ranked path already uses.

Both backends are debounced at 150 ms off one timer: `search_blocks` rebuilds the workspace index from disk per call, and `search_pages` rebuilds every `PageMeta` under the workspace lock before it scores anything.
An empty query loads immediately, since there are no keystrokes behind it to coalesce.
Blocks additionally wait for the query to reach `BLOCK_QUERY_MIN`.

## Search sheet — starting a page that is not a daily note

The `+` beside the search box opens a name sheet and `openRef`s whatever is typed.

It exists because there was no "New page" control at all ([issue #573](https://github.com/outlmd/outl/issues/573)).
Named pages have always worked.
The only way to *start* one was to type `[[` into a block and tap the link, which a phone-only user has no reason to know.
So writing in the journal every day led to the reasonable conclusion that every note has to live on a day.

Three things it does not do, each deliberate:

- **It does not decide what the name means.**
  `openRef` runs the canonical tree — a date → that journal, an existing literal / slugified / title match → that page, otherwise a new page titled with what was typed.
  So **a name that already exists opens that page** rather than making a second one.
  Branching on the shape in TypeScript first is the regex-vs-parser drift that command exists to remove.
- **It does not leave a `[[link]]` on today.** Opening the page is the whole v1; a page reachable only by search is a real concern, and it is the one `[[` already answers for anyone who wants the backlink.
- **It is hidden while the list is picking a merge target.** There is nothing to merge a page into that does not exist yet.

The sheet is `PageNameSheet` with `submitUnchanged`, the one prop this flow added.
A rename refuses a name equal to what it opened with, because that write does nothing; a create prefilled from the search box is exactly the case where submitting it unchanged is the point.

## Long-press: one recogniser, and the system callout loses

Every hold on this client goes through `createLongPress` (`src/lib/long-press.ts`): a block row, a backlink row, the page title, the sync dot and a page row in the switcher.
A hold lands at **450 ms**, inside iOS's own ~500 ms, so ours never feels slower than the system's, and a finger may drift 8 px before it counts as a scroll.
The page switcher used to carry a second detector at 500 ms and 10 px, so the same gesture felt slower there than on a block for no reason the user could name.

The recogniser owns everything a hold is, and a caller says only what the hold opens:

- **The buzz.** A completed hold fires `haptic("medium")` from the recogniser, once. A caller whose `onLongPress` returns `false` (there is nothing to open, such as the title before a page loads) gets no buzz, because a haptic says something opened.
- **The click it leaves behind.** `bind()` eats it in the capture phase, so no child sees it. That is what keeps a hold on the bullet from also zooming, a hold on a page row from also opening the page, and a hold on the journal title from also jumping back to today.
- **The system callout.** `bind()` refuses `contextmenu` over the element, except inside a field.

A press the caller does not own (a ref, a link, a row in edit) is skipped with `ignore`, and `disabled` turns the gesture off entirely while a range selection is active.

`src/lib/native-touch.ts`, installed at boot beside the safe area, is the document-wide half.
It refuses the system callout everywhere but a text field, so a long-press on chrome opens nothing of the OS's, and it adds a passive `touchstart` listener so iOS paints `:active` press states.
**Fields are the exception on purpose:** inside the editing textarea a long-press is select, the loupe and Paste, and taking that away would make the editor worse than a plain notes app.
The CSS baseline (`@outl/shared/native/styles`) stops the selection itself; this stops the callout, which the selection rules do not reach on Android.

The shell carries the rest:

- `touch-action: manipulation` on `html` turns off double-tap zoom, and the 300 ms the browser waits to tell a double tap apart. Page pinch is off too (the viewport sets `user-scalable=no`): text size follows the system setting, and the only pinches left are the image viewer's and the task spread below.
- `"allowLinkPreview": false` on the main window in `tauri.conf.json`, so a hold on a link does not open WKWebView's preview.
- `MainActivity.onWebViewCreate` sets `OVER_SCROLL_NEVER` on the root WebView, which never scrolls. No long-click listener there, because it would take select and Paste away from the editor.

What only a device proves (the iOS simulator through argent is enough): a hold on the journal title and on a block opens the app's menu with no selection, loupe or callout, a hold inside the textarea in edit still selects and offers Paste, and a double tap does not zoom.

## Two-finger spread / pinch: expand a task's subtasks

The image viewer is not the only pinch.
A **vertical** two-finger spread opens a task's subtasks and a pinch closes them, in the Tasks sheet and in the outline.
One recogniser owns it, `installPinchSpread` (`src/lib/pinch-spread.ts`), installed once at boot beside `installNativeTouch`.
It knows nothing about tasks: it dispatches a non-bubbling `outlpinch` event (`detail.direction` is `"spread"` or `"pinch"`) on the element marked `data-pinch-target`, and that element decides what it means.

- **The target comes from the midpoint.**
  When the second finger lands, the recogniser hit-tests the midpoint of the two touches and takes `closest("[data-pinch-target]")`.
  Fingers do not need to start on the row: a pinch-in anywhere over an expanded task's subtree resolves to the innermost task with children under that point, because the outline's wrapper spans its subtree.
  No target means the gesture is ignored.
- **The measure is the vertical gap** between the fingers, `classifySpread(startGap, gap)`.
  A change of 40 px (`SPREAD_MIN_PX`) either way counts, and it fires **once**, as soon as it is crossed, not on lift.
  A third finger ends the gesture until every finger is up.
- **Touch events, not pointer events.**
  Rows carry `touch-action: pan-y`, and once WebKit starts a pan it cancels the pointers, while touch events keep flowing.
- **Every listener is passive, and nothing calls `preventDefault`.**
  A non-passive `touchmove` on the document makes the browser wait on script before it moves any scroll in the app, to serve a gesture used a few times a day ([invariant 15](../CLAUDE.md#critical-invariants-never-violate)).
  Nothing needs stopping anyway: a two-finger pan scrolls by the midpoint, and a vertical spread or pinch keeps the midpoint roughly still.
- **The target buzzes, the recogniser does not.**
  `haptic("light")` fires only when the state actually changes, so a spread on an open task is silent.

The single-finger recognisers had to learn that a second finger exists, or every pinch started with a misfire:

- `createLongPress` tracks the ids of the pointers down.
  A second `pointerdown` cancels the hold and does not re-arm it until every pointer is up.
  Ids, not a count: a touch fires `pointerleave` right after `pointerup`, so a count read zero with a finger still down.
  A primary `pointerdown` starts afresh, so a lost `pointerup` cannot refuse every later hold.
  The fingers of a spread usually land on two different rows, and a touch pointer stays with the element it started on, so the row under the first finger never hears the second.
  The hold therefore also asks `fingersDown()` when its timer fires: the document-wide count the pinch recogniser keeps from its own `touchstart` / `touchend`, `0` when no recogniser is installed.
- `SwipeRow` remembers its first `pointerId`.
  A second, non-primary `pointerdown` aborts the swipe and snaps the row back to 0, and moves from other pointers are ignored.

**Where the state lives differs, on purpose.**
In the **Tasks sheet** the expansion is view state of the sheet (a set of task ids), never an op and never written anywhere, so it dies when the sheet closes.
In the **outline** the pinch is the existing fold: spread calls the same path as the triangle (`onToggleCollapse(id, false)`), which is the synced `Op::SetCollapsed` and never touches the `.md`.
The triangle stays the one-handed fallback.
In the Tasks sheet the summary line ("4 subtasks") is the disclosure button: it carries `aria-expanded`, a fixed name (`Subtasks of “…”`, the state is the attribute's job) and `aria-controls` only while the list exists.
The `▸` beside it toggles too, as a pointer target hidden from assistive tech, so a screen reader meets one toggle and the task button, whose name ends with the progress.
Each subtask button speaks its state ("Done: …") instead of leaving it to the strikethrough.
On a page the pinch is refused on the row being edited, as it is in selection mode.

Two questions the issue left open, answered:

- **Which task gets the pinch** when tasks nest: the innermost one under the midpoint.
- **What a collapsed parent shows:** the child count, plus the done count once any is done ("3 subtasks · 1 done"), and "1/3 done" while expanded.
  Wording is `subtaskSummary` in `@outl/shared/tasks`, and the counting rule belongs to `outl_actions::tasks`.

The desktop's task panel does not expand subtasks yet, and the TUI does not either: the verdict is `Capability::TaskSubtasks` in [`client-parity.md`](client-parity.md).

## The long-press menu is the OS's

A hold on a block, a backlink row or a page in the switcher opens the system's own menu.
On iOS and iPad that is the context menu: the held row lifts over a blurred page, and the rows come in sections with SF Symbols, a Copy submenu and Delete last, in red.
On Android it is a popup menu at the finger, with a divider between sections.
All three mount `<BlockContextMenu>`, and that component makes the choice once for all of them.

**JS stays the owner of the actions.**
The rows are built exactly as before (`Journal.context-actions.ts`, `buildBacklinkContextActions`, `PageSwitcher.page-actions.tsx`), with labels from `@outl/shared/context-actions`.
`onSelect` never crosses the bridge, so a new row needs no Swift or Kotlin.
`setNativeMenuBackend` is the test seam, as on the desktop.

**Where a row sits is decided once, in `@outl/shared/context-actions`.**
Every action carries a `section` and an SF Symbol name (`symbol`), and `layoutContextMenu` draws the bands in `CONTEXT_SECTIONS` order: Toggle TODO and Select blocks, then the inserts (New block above, Remind me, Properties, Insert template, Attach file), then the clipboard (a Copy submenu with Copy text, Copy block, Copy block ref and Copy block embed, then Cut block), then the structure rows (Indent, Outdent, Move up / down), then Delete.
A group with one row present is drawn as that row.
A row the catalog has no spec for (mobile's "Run js") says its own section and glyph.
The HTML fallback sheet keeps the caller's order and its own SVG glyphs.
The desktop's menus are two to four rows, already end on a separated Delete, and are not sectioned.

**iOS recognises the hold itself** (`OutlContextMenu.swift`, a `UIContextMenuInteraction` on the webview).
Its delegate has to answer synchronously whether a point gets a menu, before any message from that touch could reach it: a trackpad's secondary click on an iPad asks at mouse-down, and a touch asks while WebKit is still delivering the `pointerdown`.
So the page keeps native told where the targets are, ahead of any touch.
Every `createLongPress({ menu })` registers its element (`registerNativeMenuTarget`, through the binding's `ref`) for as long as its owner lives, and the page posts `{ targets: [{ id, kind, x, y, width, height }] }` in document CSS px.
Only targets that are on screen, enabled and not covered are listed: a row being edited is `disabled`, so a hold in its textarea returns `nil` and WebKit keeps selection and Paste; a row under a sheet fails an `elementFromPoint` at its centre; a row half scrolled out of its `.ios-scroll` container is clipped to it.
The list is re-sent 80 ms after a mutation, a scroll or a resize settles, only once the shell announced the interaction, and only when it changed.
Rows the `IntersectionObserver` reported off screen are not measured, so one publish reads the rects of what is visible, not of the page.

When the menu opens, a `UIDeferredMenuElement` asks `window.__outlContextMenuRows(id, x, y)` for the rows, with the held point in document px.
The page hit-tests that point again and takes the target under it, because the list may be one layout old: a hold on a row disposed mid-hold (a peer edit re-keying the backlinks), covered or now in edit answers `null`, and the menu closes.
A hold on a link or a ref inside a row opens that row's menu, because the interaction decides per row.
Otherwise it runs the target's `onLongPress`, which opens `<BlockContextMenu>` exactly as the JS hold does, and `openNativeMenu` hands its rows back as sections instead of posting them.
`BlockContextMenu.native-chain.test.tsx` drives that whole chain through the real component, so an open path that stops being synchronous fails there.
The configuration sets `preferredMenuElementOrder = .fixed`, so the order the page sent is the order drawn even when the menu opens above the row, and Delete stays last.
Rows that come back after the menu already ended are answered "dismissed" instead of shown, so the caller's menu state does not stay open.
The preview is a snapshot of the target's rect with rounded corners, so the row is what lifts.

Native announces the interaction through the bridge handshake (`{ interaction: true }`).
While it is on, the JS hold of a menu target starts no timer and fires no haptic, since the interaction gives its own timing and buzz.
The click a hold leaves behind is still eaten: the request marks the recogniser fired when the menu opens.
Without it (a browser, Vitest, Android, an older iOS shell) the JS hold opens the menu as before.
The holds that open a sheet rather than a menu (the journal title, the sync dot) keep the JS recogniser everywhere.

- **Android** (`OutlContextMenu.kt`): the JS hold, then a `PopupMenu` on a transparent anchor view placed over the block's bullet (or the finger on a page row), one group per section, flat (no submenu).
- **Both**: rows hidden by `enabled()` are never sent.

**The pick runs inside native's answer, synchronously.**
`window.__outlApplyContextMenu` is evaluated script, which WKWebView runs as a user gesture, and the rows that end in a text field (New block above, Rename page) still call `armKeyboard()` from there.
A promise in between would move the pick out of that window.
UIKit may report the menu ending before it calls the chosen action, so a dismissal is not final: a pick that lands after it still runs, once.

**Anywhere native is not, the HTML sheet is.**
A browser, Vitest, a bridge not registered yet, or one that throws makes `openNativeMenu` answer `false` and the sheet renders as before, so no action becomes unreachable.
On a shell with the interaction, a menu opened outside native's request also gets the sheet, because that shell draws no menu on request.
`BlockContextMenu.native.test.tsx` and `lib/native-menu.test.ts` pin both halves.
The choice is a `createComputed`, so the sheet never flashes on its way to the OS menu, and the rows are read once per opening, so a refresh while the menu is up does not present it twice.

What only a device proves: the row lifts and the menu shows its sections and the Copy submenu, a hold inside the textarea in edit still selects and offers Paste, a hold on a row behind an open sheet opens none, a right-click on an iPad row opens its menu on the first click, a hold on a bullet or a checkbox neither zooms nor toggles when the finger lifts, the menu opens with no loading row on a quiet main thread, and a pick of New block above raises the keyboard.

On Android, only a device proves the popup over the bullet (at the finger on a page row), that dismissing it by tapping outside closes the menu state, and that New block above and Rename page still bring the keyboard up when picked from it.

## Page switcher — long-press for page actions

`PageSwitcher.tsx` renders each page as a row button and spreads `longPressHandlers(p, openActions)` onto it, which is the shared recogniser above, bound.
On fire it opens the page's actions sheet (rename, merge, delete); delete still asks before it writes.
Journals are excluded — only regular pages can be deleted from the switcher.
The backend command is the shared `outl_tauri_shared::commands::page::delete_page` body — no mobile-specific logic.
`Action::DeletePage` carries a `g d` chord in the shared catalog (Normal mode), but mobile has no keyboard surface — long-press in the page switcher remains the only trigger on touch devices.

`BacklinksSection.tsx`'s `order`/`onToggleOrder` flips order via `setBacklinksOrder` (returns `PageBacklinks`); backlinks are lazy in `Journal.tsx` via `createResource(slug, pageBacklinks)` since `PageView.backlinks` is empty.

The card also shows the page's synced backlinks filter ([RFC 0683](rfcs/0683-synced-backlinks-view.md)).
A chips row sits under the header (`FilterChips`, a × per chip with a 44 px target), and the count reads "3 of 12" while a filter hides rows.
A filter that hides every row keeps the header and chips and shows `NO_BACKLINKS_MATCH`, so the way to clear it stays on screen.
Tapping × removes the clause and raises a toast with Undo, which re-sends the previous filter through the same three-way merge, so a clause a peer added meanwhile survives.
There is no popover: adding a clause is desktop-only.
The Nested pages and Mentions headers fold with the workspace-wide value the desktop shares, and the Backlinks fold is not drawn here, so a synced fold of that section is ignored ([`client-backlinks.md`](client-backlinks.md)).
On the 3 s poll, `pullAndReload` reopens the page and the card compares the reopened view's filter and order with the reply on screen.
Only a difference triggers one quiet refetch (no `onError(null)`, no haptic, rows stay on failure), so ten unchanged polls refetch nothing.
The order toggle writes the workspace key, so it follows the user to the desktop.

**Every section below the outline stays blank until the scan answers for the page on screen.**
The backlinks card used to mount immediately on a regular page and say "Linked from 0" / "No backlinks yet" while the scan ran, then contradict itself — `0` is a wrong answer, not a pending one.
A navigation showed the page the user just left answering for the one they opened, because Solid's `createResource` keeps its last value through a source change; `Journal.tsx` blanks it while `loading` for that reason.
Once the scan replies, a regular page keeps the empty box (a newcomer discovers that pages can cite each other) and a journal stays hidden.
`lateSectionVisible` (`@outl/shared/outline`) owns the rule; `PageSections.test.tsx` is the net.

## Backlink rows — a place you can work

A backlink row shows a block that lives on another page, and tapping it **edits that block in place** rather than navigating.
The editor is this client's own `EditableTextarea`, through `<BacklinkRowEditor />`, so the iOS text-input rules (`beforeinput`, `parkCaret`, no write while an IME composes) come with it.
**The commit is on blur**, never per keystroke: it writes to another page and then re-asks an `O(blocks-in-workspace)` scan.
The row keeps showing the editor until the fresh rows are in, so you never watch your edit revert and reappear.

The **checkbox** toggles the task on the source page — it used to draw the state and do nothing, and the way out it offered was to leave for that page.
The **card header** is what still opens the source page.

A **long press** opens the same `<BlockContextMenu>` the outline raises, with task state, indent, outdent, move up / down, create below / above, and delete.
Seven of those rows take their label and glyph from one shared table, so an action cannot look like two things depending on which sheet you are in.
New block below on a citing block adds its first child, which is drawn as a row under it (a folded block is unfolded).
New block above adds the sibling before the reference: nothing here draws it, so you are told which page it landed on.
New block below opens the row editor on the new block once the backlinks refetch, and the menu arms the keyboard for it in the tap itself (`armsKeyboard`), because a `.focus()` outside the tap's gesture window would raise it over nothing.
New block above on a citing block does not arm it, since no editor opens.
Delete asks when the block has children, in the same prompt the outline uses; a citing block's children are drawn under it, so the count is real.
Each child is its own tap and long-press target (44 pt minimum) with its own sheet.

The row is drawn by `<BlockReadBody>`, the read-mode half of the outline's `<BlockBody>`, so code fences (including `call:`), tables, quotes, images and properties look as they do on the block's own page, and line breaks are kept.
Property chips are read-only here.
The disclosure control on a row with children folds the **source** block (`Op::SetCollapsed` on its own page), and a collapsed citing block hides its children.
Contract: [`client-backlinks.md` → A row is drawn by the outline's renderer](client-backlinks.md#a-row-is-drawn-by-the-outlines-renderer).

**The card takes one write at a time.**
The acting row dims and goes `aria-busy` while its write is in flight, and a gesture on another row of the card is dropped in that window.
None of these is idempotent from your seat — a second toggle flips the task back — and a timeout would be worse than no guard, since firing one while the write still lands means the task flips twice on the retry.

A row whose citing block lives outside any page is **inert**: no editor, no sheet, no jump, because there is no page to address.

Contract, including why a cross-page edit refuses rather than keeping your text somewhere else: [`client-backlinks.md` → Editing a backlink where it is cited](client-backlinks.md#editing-a-backlink-where-it-is-cited).

## Page title - tap to rename

**Tapping the title of a page opens a name sheet**, prefilled with the current name and selected so one keystroke replaces it.
A small pencil glyph sits beside the title so the gesture is findable; it never appears on a journal or on the launch placeholder, so it cannot shift the title after the fact.
Submitting the name unchanged, or empty, does nothing: the Rename button stays disabled and no command is sent.

**A journal title still means "back to today".**
Its slug is its date, so the rename is refused by the backend, and an affordance that exists only to be refused is the defect rather than the guard.
Press-and-hold on the title still opens page properties on both kinds, unchanged, and a completed hold no longer also opens the rename sheet.

**The field is a sheet, not an input in the header, and that is load-bearing.**
`document-scroll-lock.ts` stands down for a focused `INPUT`, because there the keyboard owns the scroll.
That is right for the outline's textareas and wrong for a field in the chrome: WKWebView scrolls the document to keep the caret above the keyboard, and what it scrolls away is the header the field is in.
That is the journal header riding up.
`PageNameSheet` is `position: fixed` against `bottom-0` with `keyboardInset()` padding, outside the document flow, so it cannot reproduce it.
The tap handler also calls `armKeyboard()` **before** the sheet renders, the pattern [the keyboard handoff](#making-a-block-and-typing-in-it-the-keyboard-handoff) records.
The sheet focuses inside `requestAnimationFrame`, one frame past the gesture window, so from a cold keyboard WKWebView would otherwise raise nothing.

When the name is taken, the app's own alert asks whether to merge this page into the one that holds it, in the same words the page switcher's rename uses.
Accepting merges the page you were looking at **into** the existing one and opens that page; declining writes nothing and goes nowhere.

## Page switcher - rename and merge

The long-press sheet that offers delete also offers **Rename page** and **Merge into...**, for regular pages only: journals are excluded, because a journal's slug is its date.
The commands are the shared `rename_page` / `merge_pages` bodies, so every link to the page is rewritten in the same batch ([RFC 0557](rfcs/0557-page-merge-and-rename.md)).

- **Rename** opens a text prompt prefilled with the current title.
  When the new name already belongs to another page, nothing is written and a confirm asks "A page named X already exists. Merge this page into X?".
  Accepting runs the merge, cancelling leaves both pages as they were.
- **Merge into...** opens a page picker without the source page, and always asks for a confirmation before writing.
- **Afterwards** the app opens the resulting page (renamed, or the merge target) and shows a summary with blocks moved, links updated and any property conflicts (the target's value is kept, the dropped one is named).

There is no undo for either action, and a merge does not come apart: see [RFC 0557 → The opposite direction](rfcs/0557-page-merge-and-rename.md#the-opposite-direction).
Neither has a keyboard chord.
A rename has a second door, the [page title](#page-title---tap-to-rename); a merge picked from the target side is reached only here, because the header has no list to turn into a picker.
`Capability::PageRename` and `Capability::PageMerge` record the verdicts in [client-parity.md](client-parity.md).

## Opening an external `[label](url)` link

Tapping an external link opens it in the system browser via **`tauri-plugin-opener`** (registered in `lib.rs`, capability `opener:allow-open-url` for `http(s)`/`mailto`).
`Journal.tsx`'s `handleLinkClick` calls the shared `openExternalUrl` — same as desktop, so the allow-list (`http(s)`/`mailto`; `file:`/`javascript:` rejected) lives in one place.
`<MarkdownInline />` gets `onLinkClick` threaded from `Journal.tsx` → `BlockRow` → the renderer.
A URL typed as plain text (`https://x.com`) arrives as the same `link` token and opens the same way ([Typed URLs](markdown-format.md#typed-urls)).
An `assets/…` link routes instead (via `isAssetLink`) to `openAsset` — `open_asset` opens the file in the OS viewer.
The block long-press **Attach file** action picks a file (`@tauri-apps/plugin-dialog`) → `attachAsset` (shared `commands::asset`).
On iPad, dragging a file onto a block imports it the same way via the shared `installFileDrop` + `importAssetFile` (`@outl/shared/drag-drop`), best-effort — iPhone rarely delivers a webview drop, so long-press stays the only import path there.
`[[ref]]`/`#tag` taps in the outline still route through `openRef`.
A **backlink** row's tokens navigate too: the row draws through `<BlockReadBody>`, which gets the same `onRefClick` / `onLinkClick`, so a tap on a ref, tag or link opens it and only a tap on the rest of the row opens the editor.

## Properties (`key:: value`) on a block

A block's properties render as **one attribute line** under its text: key in a dim grey, value a step darker, `·` between fields, truncated, never more than a line.
Past two fields the rest reads `+N more`.

Tapping anywhere on the line opens the properties sheet for that block; the page's own properties sit in the same kind of line above the outline and open the sheet on its Page side.
There is no inline editing in the outline — the sheet is a two-column field list, and a row that looks like a form row is the one that opens a form.

**Only a field that acts on you gets colour.**
Today that is `remind::`, which shows a bell and the accent and drops its key, since the icon already says what it is.
`auto-run::` runs code and still renders quiet: the criterion is whether it will interrupt you, not whether it matters.

**An importer's stamps do not render here at all.**
`created`, `edited` and `roam-uid` arrive from `outl import` and are on essentially every block of a migrated graph.
They are still in the `.md` and still listed in the sheet — dimmer, and below what you wrote — because deleting one means seeing it first.
A `created:: by Roberta` you typed yourself is not a stamp and renders normally; only an ISO-8601 value counts.

## Remind me — authoring a `remind::` rule

A long-press offers **Remind me…**, which opens `<RemindSheet />` rather than the `window.prompt` it used to ([issue #572](https://github.com/outlmd/outl/issues/572)).
Time, repeat, an "until" that only appears for a rule that repeats, and an **Edit as text** field holding the rule verbatim.
Why both halves exist, and why the text field is what keeps the picker honest: [`docs/reminders.md` → Mobile](reminders.md#mobile-outl-mobile).

What is decided in this client, and nowhere else:

- **The rule text is never written here.** `parseRemindRule` on open, `formatRemindRule` on save, both over `outl_md::remind`. Two round-trips per session, not per keystroke.
- **A rule that does not parse opens in the text field**, carrying what the block actually says. Dropping the user into the controls would show them a 09:00 that has nothing to do with their rule.
- **An interval the list does not offer keeps its own label** (`Every 45min`), because a list with nothing selected reads as "Once" and silently drops the repeat on the next save.
- **Switching the "until" clause seeds it** — a time one hour past the anchor (a stop at or before it is a clause the parser drops), or today's date — so Save is never a button that fails on a half-filled field.
- **Remove is a button**, not an empty value the user has to discover. It is the only way to stop a block nagging without deleting it.

The Reminders tab's empty state names this gesture, so opening the tab with nothing scheduled is not a dead end.

## Blockquote chrome

A `"> "`-prefixed block gets a left border + ~5% tint, right-rounded, body full-colour (refs / bold / tags keep their palette).
The outline bullet and `<CollapseTriangle />` stay outside the quote chrome; a non-quoted block degrades to a plain flex container (byte-identical).
Detection is `splitQuote` + `stripQuoteFromTokens` (`@outl/shared/markdown`, mirror of `outl_actions::quote::split_quote`) so the `> ` isn't rendered twice; it composes with the task checkbox.
The checkbox has three filled states: DONE is a solid accent circle with a tick, **DOING is an accent ring with a small filled centre**, TODO is a neutral empty ring.
One tap walks one stop of `TODO → DOING → DONE → none`.
**`/quote` toggles it**, from the [slash menu](#slash-menu), on the block the slash was typed in.
The route is `createNativeSlashOps` (`@outl/shared/slash`) → `toggleQuote` → the registered `toggle_quote` command → `outl_actions::block::toggle_quote`, the same one the desktop runs.
Typing `> ` at the front of the block still works, and the long-press sheet has no quote row.
Recorded as `Capability::BlockquoteToggle` in [`client-parity.md`](client-parity.md).
Convention (three-surface parity): [`docs/client-editing.md` → Blockquote convention](client-editing.md#blockquote-convention).

**Tap the breadcrumb above a row to open its page at the parent block.**
The line is a 44 pt tap target (`min-h-11`, borrowing the row's top padding so it never overlaps the row's own tap area) with the text still at 12 px.
The page opens through the same route as the card header (`onOpenPage`, `openJournalFor` for a journal), folds on the path are opened (that writes ops and syncs), the view is painted once, and the parent is scrolled to the centre with a short highlight (`lib/landed.ts`, `Journal.landing.ts`).
A tap on a `[[ref]]` or `#tag` inside the line navigates to it instead; an orphan row's line is inert.
Contract: [`client-backlinks.md` → The breadcrumb opens the page at its parent](client-backlinks.md#the-breadcrumb-opens-the-page-at-its-parent).

## Zoom / focus on a block

Tap a block's plain bullet dot to zoom in — it becomes the outline root (Roam/Workflowy focus); `← Back` + breadcrumb zoom out.
Local view state (`focusBlockId` in `Journal.tsx`), never a Tauri round-trip; the shared `focusSubtree` (`@outl/shared/outline`) does the subtree + breadcrumb.
Mobile owns only the touch chrome: the bullet tap moves mark-as-TODO to the long-press menu; checkbox + `<CollapseTriangle>` untouched.

**Nothing that belongs to the page is on screen while zoomed**: the backlinks card, the nested-pages list, the namespace mentions and the page's own `key:: value` row all go, because the header is a *block* there.
**Opening a page leaves the zoom, including the page already open** — Today, the week strip, the calendar, a tap on a `[[ref]]`, the page switcher, a deep link and wake-to-today.
A commit, a background poll, a peer reload and a capture into today keep it: none of those is the user asking to go somewhere.

Convention: [`docs/client-editing.md` → Zoom / focus on a block](client-editing.md#zoom--focus-on-a-block-roamworkflowy).

## Images: tap to view, pinch inside the viewer

The page does not pinch-zoom (`index.html`: `maximum-scale=1, user-scalable=no`).
Text size is Dynamic Type's job on iOS and font scale's on Android (`src/lib/text-scale.ts`), so a pinch that also zoomed the chrome off screen had nothing left to do except show an image's detail.
That moved into `ImageViewer`: a tap on a block image opens it full screen.
Two fingers zoom around their midpoint, from 1x to 5x, one finger pans a zoomed image, and double tap toggles between fit and 2.5x.
It closes from the Close button or Escape, never from a single tap, so a slow double tap cannot close the image the user meant to zoom into.
While a range selection is active the tap extends the range instead, like a tap on a ref.
`viewport.html.test.ts` pins the lock and the viewer together, because a lock without the viewer is a lost feature.
The math lives in `src/lib/pinch-zoom.ts`.
Which image is open is `src/lib/image-viewer.tsx`'s, drawn by a root of its own, not by the row: a background reload (the peer poll, a plugin reply, a capture drain) remounts every row, and a viewer owned by the row closed mid-pinch whenever a peer edited the page.
Text inside a block body, inline code, refs, embeds, tables and the property line included, multiplies by the same `--outl-type-scale`, so nothing in a block is left at a size only the old page pinch could reach.
The viewer stops every event it receives, because Solid's delegated events climb out of a `<Portal>` back to the block row and would start an edit underneath.
A diagram cannot be opened in the viewer yet, so on the phone it is drawn at the row's width and not magnified.

## The bullet opens the menu too

A **hold on the bullet** (or on a task's checkbox) raises the same `<BlockContextMenu>` a hold on the row's text does.
It did not, for a reason nothing on screen explained: `BlockBody.pressedInteractive` refuses to arm the hold inside any `a` / `button` / `[role=button]` / `code` / `textarea`, and the bullet is a `<button>`.
So the one place a finger reaches for "act on this block" was the one place the gesture died.

The exemption is that control alone — `[data-block-bullet]`, set in `BlockMarkers.tsx` on both the dot and the checkbox — rather than a looser predicate.
A ref, a tag, a link, inline `code`, the fold triangle and the textarea each still handle their own touch, and a hold on any of them still opens nothing.

**A tap is unchanged**: the dot zooms (or marks TODO where zoom is not wired), the checkbox cycles task state.
Those two buttons `stopPropagation` unconditionally, so the row's `onClick` never sees their click and cannot swallow the one a completed hold produces.
Without a swallow, holding the bullet opened the menu *and* zoomed on the way out.
The recogniser's `bind()` eats that click in the capture phase on the row, before the bullet is reached, so no per-control reader is needed.

## Copy block ref / Copy block embed

Two adjacent rows in the long-press menu, and the difference is what a reader sees after pasting.
**Copy block ref** writes `((blk-XXXXXX))` — a link to the block.
**Copy block embed** writes `!((blk-XXXXXX))` — the block expanded in place.
Both read the handle the workspace index already assigned, and both refuse with "no ref handle yet — save and retry" on a block with no sidecar entry.

The `!` is added by `outl_md::inline::block_embed_token`, never by prefixing the ref's result in a client: the GUI pair is the TUI's `/refer` and `/refer-embed`, and a second owner of the syntax is the one that drifts.

## Paste from external apps

The textarea in `BlockRow.tsx` intercepts paste (with formatting only — mobile has no `Cmd+Shift+V`).
Rich `text/html` converts via `htmlToOutlMarkdown` (`@outl/shared/paste`); plain text routes to `paste_markdown_at` when `looksLikeOutline` **or** `hasMultipleParagraphs`, splitting multi-paragraph into one block each (else native splice).

A URL pasted over selected text becomes `[selection](url)` before any of that, in the block textarea and in the editor of a backlink row (`BlockTextarea.tsx`, through `linkOverSelection` from `@outl/shared/paste`).
It is applied in the webview with no round trip, then committed like typing.
The rule and its exceptions: [Paste](paste.md#paste-a-url-over-selected-text).
Android's Gboard clipboard chip sends no `paste` event, so use long-press and Paste to get the link.

A paste that merges into the block being edited comes back carrying that block's new text (`PasteReply`), and `pasteMarkdownAt` in `Journal.block-ops.ts` writes it into the live textarea before the user keeps typing.
Skipping that was [issue #488](https://github.com/outlmd/outl/issues/488): `draft` is seeded once, so the editor kept the pre-paste string and `commitEdit` wrote it back over the paste on the next blur, losing a pasted link from the block and from the `.md` with nothing said.

`create_block` has a **stale-anchor fallback**: if `after_id` is not in the tree (`NotInTree`), the block is appended at the end of the page instead of returning an error (mirrors the desktop fix).

The long-press context menu's "Copy" action calls `copy_markdown` (`commands/block.rs` → `outl_actions::copy_markdown`), serialising the block and its full subtree as clean outl markdown to the iOS clipboard.

## Making a block and typing in it (the keyboard handoff)

Tapping "+" has to leave the user typing, not looking at an empty bullet.

WKWebView raises the software keyboard for a programmatic `.focus()` only while the user-gesture window opened by the tap is still open, and creating a block is two awaits deep: commit whatever draft is open, then `create_block` over IPC.
So `<EditableTextarea>`'s `onMount` focus always landed too late — the block appeared, the textarea really was focused (the accessibility tree reported `AXTextField [focused]`), and no keyboard came up.
Neither did the native accessory bar, which is the same signal one layer up.

`lib/keyboard-keeper.ts` is the fix and the single owner of it: a 1×1, `opacity: 0` textarea appended to `document.body` once at first paint.
A tap focuses it **synchronously**, which raises the keyboard; the awaits then run with the keyboard already up; and when the new block's textarea mounts and focuses, iOS sees a move between two text inputs and leaves the keyboard alone.

Three things about it are load-bearing, and each is a way a later "let's hide that properly" breaks it:

- It must stay laid out. iOS raises no keyboard for a `display: none`, `visibility: hidden`, `disabled` or `readonly` field, so `opacity: 0` is the most hiding the trick survives.
- It must live outside the outline, because applying the new `PageView` unmounts the empty state the tap came from and a keeper inside that subtree would be destroyed mid-handoff.
- `font-size: 16px`, or iOS zooms the page when it takes focus.

**Anything typed during the round-trip is carried, not dropped.**
The keeper holds those characters and `takeArmedText()` seeds the new block's draft with them, which reaches the op log as an ordinary edit against the id `create_block` returned.
There is no block id before the backend replies, and the keystrokes are never held against an invented one.
If the create fails, the keyboard is given back rather than left up over an invisible field.

Which paths arm it, and which do not need to:

| Path | Keyboard before the tap | Arms |
|---|---|---|
| "+" on today's journal, "Add a block", "Tap to start writing", "Start writing" in the first-run tips | down | yes, in `appendBlock` |
| Long-press → "New block above" | down | yes — the menu arms it synchronously via `armsKeyboard` on the action, because `BlockContextMenu` defers `onSelect` past the gesture |
| Long-press on a backlink row → "New block below", or either create on a child row | down | yes, through the same `armsKeyboard`; set only when `backlinkCreatedElsewhere` is `null`, i.e. when a row will draw the block and the row editor opens on it |
| "+" anywhere else → `<CaptureSheet />` | down | yes, before the sheet opens (the sheet's own focus is one frame later, already outside the gesture) |
| Return inside a block, the accessory bar's "New line" (`handleCreateAfter`) | up | no — `armKeyboard()` would be a no-op anyway, and stealing focus from the open textarea would commit its draft |
| Tapping a block to edit it | down | no — that path mounts and focuses in the same task as the tap, which is why it always worked |

## Capturing without opening the app

Three OS-level surfaces per platform, and none of them needs the app running.
Each writes one file into an inbox, and the app lands it on launch and on every return to the foreground.

| | iOS | Android |
|---|---|---|
| Home screen | widget → opens the capture sheet | widget → opens the capture sheet |
| Share sheet | share extension → writes the line | share target → writes the line |
| One-tap | "Add to today" App Intent (Shortcuts, Back Tap, Action button) | quick settings tile → opens the capture sheet |

The widgets and the tile write **nothing**: they fire `outl://capture`, which opens the in-app `<CaptureSheet />`.
Only the share surfaces write a file, which is why they are the ones that work with the app closed.

What lands is always **one block**, at the end of the journal for the day the capture was *made*.
Sharing a multi-line selection from a browser gives you those lines joined by spaces, not a block with newlines in it.

**Nothing is lost if you never open the app** — the captures wait in the inbox on that one device, unsynced, until a drain picks them up.
A file that cannot be read stays there and is counted in what the app reports after a drain.

The in-app quick capture (`+` → `<CaptureSheet />`) is a different thing and is unchanged: it writes through the op log directly, because the app is already open.

Full behaviour and the per-client table: [`client-outside-the-app.md` → Capturing from outside the app](client-outside-the-app.md#capturing-from-outside-the-app).
Android's components, the JNI boundary and why they need no "a capture arrived" notification: [`android-platform.md`](android-platform.md#capture-from-outside-the-app).

## Arrow keys walk between blocks (hardware keyboard)

With a keyboard attached — an iPad, or an Android phone with one — the arrows do not stop at the edge of the block being edited: the outline reads as one continuous document, the same way it does on the desktop and in the TUI.

| Keystroke | Where the caret goes |
|---|---|
| `←` with the caret at offset 0 | end of the block above |
| `→` with the caret at the end | start of the block below |
| `↑` on the block's first line | block above, same column |
| `↓` on the block's last line | block below, same column |

The draft is saved on the way out, and the step waits for that save: a failed write leaves the user on their text with the error, rather than walking away from it.
At the top or bottom of the outline the key is handed back to the webview, so it still moves the caret inside the block instead of doing nothing.
A modified arrow never walks, and an arrow with text selected collapses the selection.

The soft keyboard has no arrow keys, so on a bare phone none of this is reachable — which is why it is not in the accessory bar either (that catalog is the `window.__outlToolbar` wire contract shared with Swift, and adding a row to it is a change to both).
Decision shared with the desktop in `@outl/shared/caret-nav`, including the one limit: a *line* is a logical `\n` line, not a soft-wrapped visual one.

## Sheets with a text field, and how the keyboard is configured

A sheet that holds a text field bounds its height with `keyboardAwareMaxHeight` (`src/lib/sheet-bounds.ts`), never a plain `max-h-[Nvh]`.
The card pads its bottom by the keyboard inset, and that padding counts inside its max-height, so a `vh` cap lost the whole keyboard from the rows: in landscape the keyboard is taller than the cap and the field had no height left.
The bound adds the inset back and stops the card's top at the status bar.
`sheets.bounded.test.ts` pins it as the `keyboard-dvh` bound for `PageNameSheet`, `RemindSheet` and `PluginSheet`.

The soft keyboard is configured on the field, and `components/input-attributes.test.ts` pins each choice.
The block textarea says `enterkeyhint="enter"` and keeps autocorrect on, because QuickType is the bar the user types with and `OutlSwizzle` already kills smart punctuation.
Search fields are `type="search"` with `enterkeyhint="search"`, and autocorrect, autocapitalize and spellcheck off.
The page switcher hides WebKit's clear button, because it draws its own.
The page name field says `done`, and the property key field is never corrected and says `next`.

## Typing a delimiter over selected text

Typing `*`, `_`, `~`, `` ` `` or `[` over selected text wraps it instead of replacing it.
The text stays selected, so a second keystroke gives `**text**` or `[[text]]`.

## Keyboard accessory bar (Android web bar / iOS native bar)

The keyboard toolbar + suggester strip have two renderings.
iOS is native (`OutlToolbarView` swizzled onto `WKContentView`).
Android is web: `KeyboardAccessory.tsx` → `<SuggesterStrip />` + `<KeyboardToolbar />`, gated in `Journal.tsx` on `isAndroid && editingId()`.
Catalog, MFU, lock and layout rules are shared in `@outl/shared/toolbar` (mirrored by `swift/OutlKit/Toolbar/*`); the action ids are the `window.__outlToolbar(action)` wire contract, so the Swift and TS catalogs stay byte-identical until the native bar retires.
Convention (shared `dispatchToolbarAction`, the two invariants): [`docs/client-editing.md` → Keyboard accessory bar](client-editing.md#keyboard-accessory-bar-mobile).

### What shows behind the pill (iOS): the page

The pill is the keyboard's `inputAccessoryView`, and the strip around the capsule is clear, so what shows there is whatever is behind the keyboard: the app's window and the webview's scroll view.
`OutlBrandChrome` paints those `#0c0814` at launch so the LaunchScreen handoff has no white flash, and it used to keep that fill for the whole session.
In light mode that was the black band around the white pill, and the black wedges in the keyboard's rounded top corners.

Once the document has loaded (4 s failsafe), `OutlBrandChrome.settle` swaps the window, the root view, the webview and its scroll view to `OutlChrome.pageBackground`: white in light mode, `#0c0814` in dark.
The colour is dynamic, so a light/dark flip re-resolves it with no repaint code.
There is deliberately no trait handler: the barcode scanner clears the webview to show the camera behind it and restores the colour it found, and a repaint on a flip mid-scan would cover the camera.
`underPageBackgroundColor` stays at WebKit's default, which follows the page's CSS background.
The swap waits for the load because the webview is non-opaque until then: a white window under the dark LaunchScreen would bring the white flash back.
Neither colour follows an in-app theme preset (mobile has none today, see [theming](theming.md)); they are the `bg` of the `outl-light` / `outl` pair.

A floating overlay in the key window was tried instead of the accessory and dropped.
The keyboard frame then stopped including the pill, so WebKit's caret reveal parked the caret under it, the iPad floating keyboard left it at the bottom of the screen, and it could cover a sheet's buttons.
None of that happens with the accessory, and the band was never the accessory's.

### Customizing the toolbar

Settings > Keyboard Toolbar customizes the bar on iOS and Android.
There is one row per context, detected from the caret: **Text**, **Code** (inside a fence) and **Table** (inside a pipe table).
A table typed inside a fence counts as code.
Code and Table start from their own buttons (`CONTEXT_DEFAULTS` in `@outl/shared/toolbar`).

In each context you can show or hide a button, reorder (drag; move up / down for screen readers and keyboards, shown only while focused), and add any mobile command or plugin command, with a live preview of the row.
When the scrolling middle hides buttons, that edge cuts through the next one and fades it, on the web bar, the preview and the native iOS bar alike.
The gap moves around 4px (0 to 8px, buttons keep their size) so that 55% to 75% of the cut button shows at the start and the end of the row.
The fade is one continuous 32px ramp, only on a side that hides content.
Scrolling is free, with no snapping.
A tap on a button that is more than a fifth outside the strip scrolls it into view instead of firing it.
Keyboard and screen reader activation always fires.
A row that fits has no fade and the 4px gap.
The preview is as wide as the bar above the keyboard.
The maths is `lib/toolbar-strip.ts`, mirrored by `OutlKit/Toolbar/ToolbarStrip.swift`, and both test suites read `toolbar-strip-cases.json`.
The iOS bar draws the code and table icons from the same paths as `ToolbarGlyph.tsx` (`OutlKit/Toolbar/ToolbarDrawing.swift`), and the other buttons stay SF Symbols.
`+` (new line) is always pinned first and hide keyboard last.
A button from an uninstalled plugin is skipped in the bar but kept in the layout, so it returns with the plugin.

Reordering the Text row locks it.
While Text is unlocked, usage still orders the built-in buttons even on a customized row, and added commands follow them.
"Lock Button Order" applies to Text only.
"Restore Default" asks for confirmation and brings back the shipped row for that context.
On Text it also restarts the usage counts, and a locked row stays locked on the default order.

### The row only changes shape between editing sessions

MFU reorders the middle range, and both bars used to reorder it **on every tap** (`rebuildButtons()` in Swift, a re-read signal in `KeyboardToolbar.tsx`).
That moved the button the user had just hit out from under their finger before they could hit it again, so indent-indent-indent landed on three different buttons ([#269](https://github.com/outlmd/outl/issues/269)).
Now the order is resolved once per editing session and held: the web bar reads it at mount (its parent gates it on `editingId()`, so a mount *is* a session), and the native bar reads it when the keyboard **appears** — `OutlSwizzle` keeps one `OutlToolbarView` for the whole app lifetime, so a keyboard notification is the only thing that marks a session boundary there.

`keyboardWillShowNotification` is not one-per-session, which is the trap: iOS re-posts it while the keyboard is already up (input-mode switch, emoji, the QuickType bar appearing — which this app keeps on).
Acting on every post puts the mid-session reshuffle straight back, so `OutlToolbarView` tracks `keyboardVisible` and rebuilds only on the rising edge.
`OutlSuggestOverlay` already kept the same flag for the same reason.
Taps are still counted the moment they happen; MFU just gets to act on the count at the next session rather than mid-gesture.

### Locking the order (Settings > Keyboard Toolbar)

The header's gear opens `components/SettingsSheet.tsx`, mobile's **preferences** screen (every sheet beside it shows workspace content).
It is a full-screen page whose first group is **Sync & Workspace**, with **Devices & Sync** on top, which is how pairing is reached by name: the sync dot's press-and-hold does the same thing faster, and a gesture alone left the feature looking absent to anyone who went looking for it.
The toolbar controls sit on its **Keyboard Toolbar** page, among them "Lock Button Order", which freezes the Text row the user has today, and "Restore Default".
Restoring Text re-freezes on the cold-start order when the bar is locked — a locked bar renders its snapshot, so wiping the counts alone would change nothing on screen, and the user asked for the default back, not to be unlocked.

The lock, the tap counts and the layout are **per-device UI state in `localStorage`**, never the op log: two devices disagreeing about their own toolbar layout is not a conflict to reconcile (root `CLAUDE.md` invariant 7).

**None of the three lives in `UserDefaults`, and that is what makes these controls work on iOS.**
The bar there is native, but the screen that locks and restores it is web.
While the counts sat in `UserDefaults`, the sheet read an always-empty store: "Lock button order" froze the *cold-start* row rather than the user's own — reintroducing the very reshuffle it exists to stop — and "Reset button order" did nothing at all.
So `localStorage` is the single home for all three, `Journal.toolbar-dispatch.ts`'s `dispatchToolbarAction` is the single counter (every tap from either bar passes through it), and `OutlToolbar.swift` reads them back with one `evaluateJavaScript` when the keyboard appears.
A failed read keeps the previous values rather than silently unlocking a bar the user locked.

The three storage keys are `outl.toolbar.mfu.v1`, `outl.toolbar.lock.v1` and `outl.toolbar.config.v1` (`{version: 1, contexts: {<context>: {order, hidden}}}`).
They are pinned on both sides — `ToolbarStoreTests` and `ToolbarConfigTests` in Swift, `keys.test.ts` in TypeScript — because nothing fails at build time when one language renames one: the bar just stops seeing the user's taps, lock or layout, silently.

## Code execution (`run_code_block`)

Long-press a `` ```lang …``` `` block → "Run `<lang>`" fires `runCodeBlock`.
Mobile's `src-tauri/src/exec.rs` is a **thin adapter** over `outl_actions::exec::run_code_block` (shared with desktop), wrapping the outcome with a refreshed `PageView`.
The action only shows when `detectFence` matches; the backend re-validates in `run_block_at_index`, so a false-positive is a toast, not damage.
Runtimes on iOS: **JS, Python, Lua**. `lang-rust` is off in `Cargo.toml`, and `lang-lisp` is off everywhere by default (see [`docs/client-editing.md`](client-editing.md#running-code-blocks)).
Flow + runtime-catalog rationale: [`docs/client-editing.md` → Running code blocks](client-editing.md#running-code-blocks).

## Insert template (structural templates)

The block long-press menu's "Insert template" action opens `TemplateSheet` (bottom sheet listing `listTemplates()`); picking one calls `instantiateTemplateAt(name, blockId)` and applies the returned `PageView`.
The [`/` menu](#slash-menu) lists the same templates as `template: <name>` rows and runs them on the block the slash was typed in.
Wire commands are the shared `list_templates_cmd` / `instantiate_template_at` bodies — no mobile logic; contract in [`docs/client-editing.md` → Structural templates](client-editing.md#structural-templates).

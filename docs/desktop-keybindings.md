# How the desktop resolves a keystroke

The desktop fetches the chord catalog once and resolves every keystroke in TypeScript.
This is where each group of chords is decided: the handler assembly, keyboard reach for the chrome, undo / redo, inline markdown, paste, the block editor, vim parity, and `Enter` outside a textarea.

The chord list itself is [`docs/shortcuts.md`](shortcuts.md), which is generated from `outl-shortcuts`.
Nothing here duplicates it.
If you want to know what to press rather than how the keystroke is resolved, read [Using outl on the desktop](desktop.md) and the `?` help overlay, which lists every binding for the mode you are in.

**What a user needs from this page, in five lines:**

- Nothing focused means Normal mode, and single keys act on the selected block.
- A focused block means Insert mode, where keys type, and `Esc` saves.
- `Enter` splits the block at the caret, `Shift+Enter` breaks the line, `Tab` and `Shift+Tab` indent and outdent, and `Alt+Up/Down` moves the block, all without leaving the block.
- `Cmd/Ctrl+X`, `C` and `V` mean text inside a block and whole blocks outside one.
- The `Vim mode` setting changes none of this ([desktop settings](desktop-settings.md#vim-mode)).
- On a non-Latin layout (Cyrillic, Greek, Hebrew, …) a letter chord is the same physical key as on a US keyboard, and so are `[` and `]`: `вв` runs `d d`.
  Other symbols are where your layout prints them.

Before the dispatcher runs, `lib/browser-guard.ts` calls `preventDefault` on keys the embedded browser would act on (`F5`, `Ctrl+R`, `Ctrl+P`, `F12`, `Alt+←`, …).
It never stops propagation, so every chord in the catalog still resolves here exactly as before.

Moved out of [`crates/outl-desktop/CLAUDE.md`](../crates/outl-desktop/CLAUDE.md), which is loaded into the model's context on every session in that crate.
These sections are reference: you read one when you touch that part of the client.
The rules that hold whatever you are editing stayed in `CLAUDE.md`.

## `action-handlers.ts` is eight files

It was 1,038 lines, and it sat at its recorded size baseline, so nothing could be added to it.
It is the **assembly** now: build the context, spread the groups, carry the "deliberately absent" note.

The split axis is **what a keystroke changes**, not what kind of code the handler is.
A new handler goes in the sibling that owns its answer to that question, never back in the parent.
The siblings and the one-line responsibility of each are in the [layout tree](development.md#desktop-crate-layout); each file's header doc carries the reasoning for its own boundary.

Three things the split decided on purpose:

- **Only `buildHandlers` is exported from the parent.**
  `AppShell` and every test that reaches the map import it and nothing else, so there were no import paths to update.
- **The split moved declarations, and a pass after it deduplicated the bodies.**
  Two passes on purpose: a declaration move is reviewable on sight, a body change is not.
  Same net for both: `shortcuts.support.test.ts` pins the **presence** of all 66 keys in both directions, and nothing about what one does.
  That is why `clipboard-handlers.test.ts` exists for the ones it never reached, `YankCurrentBlock`, `YankRange` and `PasteClipboard`.
  `clipboard-handlers.refer.test.ts` is the same gap for `CopyBlockRef` and `CopyBlockEmbed`.
  Both take one block id and answer one string, so a handler calling the other's command copies something that looks right and silently is not.
  The dedup collapsed eight inline copies of `ctx.runOn`, three copies of one batch loop (`ctx.runEach` owns it now), the `Esc` cascade's second list of panels, and seven toggles written two ways.
  `store.togglePanel` owns that flip now, including the chrome buttons, which were a list of their own.
- **`exitVisual` still writes `mode: "vim-normal"` and nothing writes it back.**
  Left alone deliberately.
  `detectMode` (`lib/mode.ts`) is what resolves the stale mode, by letting a focused textarea outrank it (issue #489).
  Changing what `exitVisual` writes would be a behaviour change wearing a refactor's clothes.

## Shortcuts

Catalog: **`crates/outl-shortcuts`**, the single source of truth, also consumed by the TUI.
The desktop fetches it via `list_shortcut_bindings` on boot, then **resolves every keystroke in TypeScript** against that cached catalog, in `installShortcuts` (`lib/shortcuts.ts`), into the handler map `lib/action-handlers.ts` builds.
No Rust resolver sits on this path: `commands/shortcuts.rs` ships every binding and states that mode filtering is the frontend's job, since the active mode shifts as the user clicks into a textarea or opens the picker.
**A mode-specific match wins over Global, and that precedence is load-bearing.**
`Cmd+Shift+X` is `WrapStrike` in Insert and `RunCodeBlock` in Global, and `defaults.rs` lists the Global chrome rows first for help-overlay readability.
So a single-pass match fires `RunCodeBlock` inside a textarea, executing the fence instead of striking the user's selection; `cmd_shift_x_splits_between_insert_and_global` (`outl-shortcuts/src/lib.rs`) pins the split.
Chord tables are [`docs/shortcuts.md`](shortcuts.md); which client performs which action is `outl_shortcuts::support`, rendered in [`docs/client-parity.md`](client-parity.md).

The chrome buttons mirror chords, and quick capture is its own surface: [`docs/desktop-ux.md`](desktop-ux.md#chrome-capsules-status-bar-help-and-quick-capture).
An affordance carries no business logic — clicking flips the same store signal the dispatcher flips, so button and keyboard cannot drift.
`Cmd/Ctrl+Shift+B` (`ToggleBacklinks`, "Fold or unfold backlinks") and `Cmd/Ctrl+Shift+E` (`ToggleSidebar`) each have a META row and a CTRL row in `defaults/panels.rs`.
The backlinks chord had only the META spelling, and `shortcuts.ts` keeps `ctrlKey` and `metaKey` as distinct bits, so it never fired on Linux or Windows.
The backlinks chord folds the section through `toggleBacklinksFold` rather than removing it ([`client-backlinks.md` → Section fold](client-backlinks.md#section-fold-issue-683)).


### Keys in the journal stream — `lib/stream-nav.ts`

On a journal with no zoom (and the preference on) the desktop shows a stream of days, and only the **focused** day takes keys.

- **`j` / `k`** walk `visibleRoots()`, the focused day. `j` on its last block moves focus to the first block of the older day, and `k` on the first block to the last block of the newer day (`stepInStream` with a landing), so the keyboard walks the stream like the scroll does. They stop on the anchor (nothing newer) and at the start of the journal.
- **`[` / `]`** move focus to the older / newer neighbour in the spine Rust sent (`stepInStream`).
  A day not loaded yet is loaded first, and the new day is scrolled to the top.
  Focus moves under `navRecorder().suppress`, so it is **not** navigation and adds no history entry.
  `]` on the anchor has no newer day in the stream and keeps the calendar step; `[` past the first day of the journal does nothing.
- **`g [` / `g ]`** stay calendar steps and **re-anchor** the stream, like the quick switcher, the calendar pickers and a `[[date]]` click: any arrival at a journal day that is not the focused one starts a new stream there (`installStreamNav`).
- **A key that writes** (every group in `blockHandlers`, `pageHandlers`, `visualHandlers`, `clipboardHandlers`) first calls `ensureFocusedVisible()`, so `dd`, `o` or `p` never edit a block the reader scrolled away from.
  Undo / redo act on the focused day's page id and nothing else.
- **Back / forward** record the **anchor**, not the focused day (`streamLocationSlug`).
  Leaving for `[[X]]` and pressing back reopens the anchor, and the stream loads until the day that had focus and focuses it again.
  That resume only happens for a history reopen (`markHistoryArrival`); asking for the same day afresh starts clean.

- **Where crossing stops.** Past the last row means past the last linked-reference row too: `j` walks the day's blocks, then its backlinks, then crosses.
  An empty day is crossed to (focus moves, no caret, nothing written) so the walk never skips it, and going newer it ends at the anchor, which is always reachable even when empty.
  Only Normal mode crosses.
  Insert crosses only from the caret at the first or last row's edge, and not at all while zoomed; the wheel and Visual never cross.
  Every await re-checks that the focused day is still the one the step started from, so a stale step is dropped (`stepInStream` answers `"stale"`).

### Keyboard reach for the chrome — `lib/keyboard-reach.ts`

Everything the mouse can hit, the keyboard reaches without a chord to memorise.
`rovingKeydown` is the roving-focus handler every toolbar and panel list wires as `onKeyDown` (Sidebar, ChromeToggleBar, the Settings sidebar and pane body, and the Reminders / Tasks / Timeline / Trash / Marketplace panels).
`cycleRegion` is what `F6` / `Shift+F6` walk, over the elements marked `data-outl-region`.
The catalog does carry `F6` / `Shift+F6` as `CycleRegionFocus` (Normal mode, `defaults/panels.rs`), because the TUI moves focus between its outline and sidebar with them.
The desktop's row is `Native`: this listener does the work in every mode, the dispatcher resolves the chord to an action with no handler on purpose, and `nudgeFor` stays quiet for `native` (`shortcuts.native.test.ts`).

Three rules a contributor will trip on, each bought by a regression:

- **`items` is the container saying what its stops are, and that question is only the container's.**
  `FOCUSABLE` is a selector *list*, so a row holding a button is two stops and arrowing off row 0 lands on row 0's own button.
  `tabindex="-1"` removes nothing, because `button` still matches on its tag.
- **Focus is resolved *up* to its item before the index is taken** (`activeItem`), and not with `closest`.
  Clicking a button focuses it on WebKitGTK, and a mutation that then refuses leaves focus there, outside the narrowed stops.
  `indexOf` answered `-1`, `(-1 + 1) % len` is `0`, so ArrowDown jumped to row 0 and ArrowUp to row n-2.
  `closest` does not cover it either: `TrashPanel`'s Restore button is the row's *sibling*, so the walk has to accept an ancestor that **is, or holds,** an item.
  Focus genuinely outside every item keeps `-1`, which is what lets an arrow from the container still enter at the top.
- **`focusFirstRowOnOpen` fires once per open, never per fetch, and never while loading.**
  Every panel mutation refetches, so a rule keyed on the data throws the user back to the top each time; and on a reopen the resource still holds the previous open's rows, so focus landed on one of those is lost when the fresh fetch replaces them.

`followSelection` is the fourth export and answers a different question: it keeps the selected block on screen (`block: "nearest"`, so it is inert while the row is visible).
It is keyed on the selected id rather than wired into the two movement handlers, so `g g`, `G`, a search hit and a jump out of a panel all inherit it.
`<AppShell />` calls it twice, once per cursor region: the outline's `selectedBlockId` against `data-block-id`, and `backlinkCursor()` against `data-backlink-row`.
Following only the first left the page still while `j` walked the backlinks below the fold.
The id goes through a memo before the effect, so a backlinks refetch (which re-evaluates `backlinkCursor()`) does not re-scroll to a row the user scrolled away from.

The Backlinks header is a region of its own (`data-outl-region="backlinks"`), and the fold toggle, the chip × buttons, the filter button and the order toggle are its stops (`BACKLINKS_STOP`, `backlinksHeaderKeydown`).
`Enter` / `Space` on a stop stop propagating without `preventDefault`, so the native button press runs and the window dispatcher never reads `Enter` as `OpenRefUnderCursor`.
`cycleRegion` picks the **innermost** region that holds focus, so `F6` out of the header moves on instead of re-entering it, and `Esc` from the header returns to the outline.

### OS-standard chrome and undo / redo

Desktop-specific: `Cmd/Ctrl+Shift+X` runs the focused / selected code block, since plain `Cmd/Ctrl+X` is OS cut / view-mode block cut.

`Cmd+F` / `Ctrl+F` open find in page (`FindInPage` → `openFind` in `lib/chrome-handlers.ts`); the bar's keys and behaviour are [`desktop-ux.md` → Find in page](desktop-ux.md#find-in-page).
Both rows are `Global`, so the chord fires from inside a block too.
A plain `/` with nothing focused (Normal) opens the same bar, vim's search key, through the catalog's `Normal` row like any other chord.
Inside a block `/` is text, and at the start of a word the inline slash menu: the dispatcher never resolves a plain char in Insert.
`Ctrl+F` is `Global` because on Windows a `Ctrl+F` nobody `preventDefault`s opens WebView2's own find box, and a `Normal`-only row would leave every block's editor opening the browser's search instead of ours.
The cost is macOS forward-char (`Ctrl+F` in a textarea), the same trade `Ctrl+P` makes with previous-line.
While a modal is up (the picker, Settings, a panel, quick capture, a confirm dialog) `openFind` does nothing: the dispatcher still prevents the default, and a bar opened under the modal's backdrop would take its focus.
Inside the bar every key is `stopPropagation`ed before the window dispatcher sees it (the `<ConfirmDialog />` pattern), so `↓` does not also move the selection.
That also keeps the dispatcher from preventing the default, so a second `Cmd/Ctrl+F` in the bar is kept from WebView2 by the bar's own `preventDefault`, and it selects the query instead.

### Select all blocks (Normal and Visual)

`Cmd+A` / `Ctrl+A` with no textarea focused selects every visible block as one Visual range (`SelectAllBlocks`), the way the chord selects every item in a native list.
The rows are `Normal` and `Visual` only, never `Insert`, so inside a block the chord still reaches the textarea and selects its text.
It selects every row `j` / `k` can reach, from the first visible block to the last, which is the range `V` then `G` builds, so `y`, `d`, `>` and `<` act on it unchanged.
A zoom limits it to the zoomed subtree, and the children of a collapsed block stay out.
The catalog rows live in `crates/outl-shortcuts/src/defaults/visual.rs`; the handler belongs in `lib/visual-handlers.ts`.
The TUI and mobile have no select-all, and their sentence is the catalog's ([`client-parity.md`](client-parity.md)).

### Undo / redo (Normal mode — fire when no textarea is focused)

Deliberately **Normal**, not Global: with a textarea focused the chord falls through to the webview (the in-flight draft is the textarea's own undo domain), and a Global binding would `preventDefault` it away.
History is **block-level**: every mutation that goes through `finish_in_page` pushes the page's pre-mutation `.md` render onto a bounded per-page stack (`outl_actions::history::HistoryStacks`).
Undo restores that snapshot through `outl_md::reconcile_md`, so the restore is itself ops in the log — nothing is rewritten.
Fold toggles bypass `finish_in_page` and are not undoable, matching their "view state, not content" semantics.
Invalidation is **surgical**: a workspace **switch** clears every stack, but a peer-driven **reload** drops only the stacks of pages whose projection actually changed across it.
Restoring one of those would silently revert the peer's edits; pages the peer did not touch keep their full depth.

### Inline markdown (Insert mode — fire when a textarea is focused)

`lib/markdown-wrap.ts` owns these: each handler reads `document.activeElement`, splices the value, dispatches an `input` event so the Solid signal stays in sync, then repositions the caret / selection.

Typing `*`, `_`, `~`, `` ` `` or `[` over a selection wraps it too (`wrapSelectionWithTyped`, `components/block-before-input.ts`).
The text stays selected, so a second keystroke gives `**text**` or `[[text]]`, and no autocomplete popup opens while it is selected.

### Paste (with and without formatting)

Behaviour + routing: [`docs/paste.md`](paste.md).
A URL pasted over selected text becomes `[selection](url)` ([rule](paste.md#paste-a-url-over-selected-text)).
`<BlockEditor />`'s `handlePaste` runs `linkOverSelection` (`@outl/shared/paste`) after the code-fence guard and before `choosePasteRoute`.
That order keeps a link copied as `<a href>` HTML from taking the `rich` route, and it covers the backlink row editor, which has no `onPasteMarkdown`.
It reads only `text/plain`, calls `preventDefault()` only when it applies the link, and goes through `applyPaste` like any other paste.
`Cmd/Ctrl+Shift+V` is a separate handler and still splices the raw text.
Regression net: `BlockEditor.paste-link.test.tsx` and `BacklinkRowEditor.test.tsx`.

Three guards, which mobile mirrors.
A code-fence host bails `Cmd/Ctrl+V` to the native splice (`detectFence` early-return) so it stays literal.
Every clipboard read and write, the copy chords included, goes through `lib/os-clipboard.ts` and `tauri-plugin-clipboard-manager`, which dodges the macOS webview "Paste" gate and its silent write refusal.
In Normal mode `p` and `Cmd/Ctrl+V` paste after the selected block (`PasteClipboard`), and `Cmd/Ctrl+V` moves a pending cut first.
And both pass `textarea.value`, so the draft commits first.

`components/outline-paste.ts` (`createPasteOps(deps)`) owns the three steps between the route decision and the workspace: flush the draft, run the command, fold the reply back in.
Its own module, not two closures in `<OutlineView />`, like mobile's `Journal.block-ops.ts` — so the sequence has `outline-paste.test.ts`, which no component test replaces.

**The third step is not optional.**
Applying the view alone left the editor on the pre-paste string, which `commit()` wrote straight back on the next Esc or blur.
That lost the paste from the block *and* the `.md`, with nothing on screen ([#488](https://github.com/outlmd/outl/issues/488)).
`@outl/shared/paste`'s `pasteEditorUpdate` owns that decision.
`<BlockEditor />`'s `applyPaste` writes `ta.value` as well as calling `setText`, because the caret has to move in the same frame.
Solid's `value` binding lands in a later effect, and `setSelectionRange` against the stale value clamps to the old length.
Regression net: `outline-paste.test.ts` plus `BlockRow.test.tsx` → "BlockRow paste into the block being edited — #488".

`create_block`: stale `after_id` (`NotInTree`) → append at page end (fixes `o`-key crash after peer reload).

### Block-editor chords (inside a block's textarea)

Load-bearing notes a contributor needs:

- **Plain `Enter` → splits the block at the caret** (`onEnter`, issue #184).
  `Shift+Enter` → literal `\n` soft break (issue #119), handled in `BlockEditor`'s `handleKeydown` (not the catalog; see the code comment).
- **A bare arrow key at the block's edge walks into the neighbour without leaving Insert.**
  The outline reads as one continuous document, which the TUI has shipped all along; `components/outline-caret-nav.ts` is this client's half.
  `@outl/shared/caret-nav` owns the whole decision, so the three clients cannot disagree about when a keystroke leaves a block or where the caret lands in the next one.
  Three things here are load-bearing, and the editor's own comments carry the mechanism:
  **the target is resolved before anything is awaited** (a `preventDefault` only counts during the synchronous dispatch, so a handler that commits first and looks for a neighbour after has already let the browser move the caret);
  **nothing is committed when the keystroke goes nowhere**, because `commit()` writes `editingBlockId = null`, so a `←` in the page's first block would otherwise drop the user out of Insert instead of doing nothing;
  and **`stopImmediatePropagation` is what stops a double move** — `↑` / `↓` are the catalog's Normal `SelectionUp` / `SelectionDown`.
  The commit unmounts the textarea mid-dispatch, so the `window` listener would resolve the same keystroke a second time.
  Removing that line moves the caret two blocks and leaves the cursor and the editor disagreeing about where it went.
  `BlockRow.caret-nav.test.tsx` is the net, verified to fail without it, and it also pins that a modified arrow (`Alt+↑` moves the block) never walks.
  **A held arrow's repeat is swallowed while a step's commit is in flight** (`caretStepping`): a changed draft keeps the textarea mounted for a backend round-trip, and every repeat in that window would otherwise commit the same draft again.
  The walk is `visibleRoots()`, so a zoom is honoured, and it stops at the outline's edges rather than stepping into the backlinks below —
  those rows are editable now, so walking into one would open *another page* for editing from a keystroke aimed at this one.
- **`Tab` / `Shift+Tab` indent / outdent the block and keep it in edit mode, on itself** (issue #477).
  `commit()` (called first, so the backend sees the latest draft) flips `editingBlockId` to `null`, and the moved block's row remounts a fresh `<BlockEditor />` elsewhere in the tree.
  `onIndent` / `onOutdent` (`components/outline-structure.ts`'s `createStructureOps`) re-select and re-edit the block's own id once the move settles.
  That holds whether the move landed, was a backend no-op (`indent_block` / `outdent_block` swallow `NoPreviousSibling` / `AlreadyAtRoot`), or the command rejected outright.
  The caret survives the remount through `appState.caretIntent`, widened from the `"end"` / `"start"` sentinels to also carry a codepoint offset.
  The Tab handler captures it before `commit()` runs; the fresh `<BlockEditor />` applies it on mount and clears it, the same contract `EnterInsertAtEnd` already had.
  **The handler calls `stopImmediatePropagation`, and removing it moves the block twice** — the editor unmounts itself mid-dispatch, so `window` then resolves the same keystroke as the catalog's Normal row.
  The handler's comment carries the mechanism; `BlockRow.tab-dispatch.test.tsx` is the net, in both directions.
  **On Linux, WebKitGTK reports `Shift+Tab` as `key: "Unidentified"`, `code: "Tab"`** (GTK sends `ISO_Left_Tab`, which `keyValueStringForGdkKeyval` does not map), so a raw `e.key === "Tab"` never sees it.
  `lib/key-normalize.ts` (`isTabKey` / `normalizedKey`) is the one place that maps it back; every Tab check and `eventToChord` go through it.
  `eventToChord` calls it through `shortcutKey`, which also reads a non-Latin letter from `event.code` (issue #628).
- **`Cmd/Ctrl+Shift+↑/↓` and `Alt+↑/↓` move the block and keep it in edit mode, on itself.**
  The catalog has three Insert rows per direction, so the editor asks `insertMoveFor(e)` instead of spelling the chord.
  The letter chords (`Shift+K` / `Shift+J`) are Normal and Visual only, because in Insert they would eat typing.
  **The branch sits above `suggest.handleKey`**: an open `[[` popup would otherwise take the arrow as "next item", and the chord means "move the block".
  The textarea owns the move, not the window dispatcher.
  The dispatcher returns early for these rows in Insert (and for any other input, such as the title, a property value or search, which keeps the native key), and the textarea calls `stopImmediatePropagation` for the reason the `Tab` bullet gives.
  The caret goes through `caretIntent` and the move through `moveOnce`, the one gate shared with the Normal and Visual handlers.
  A held chord repeats faster than a move round-trip, and a move reads edges the previous one has not repainted, so repeats that arrive while one is in flight are dropped.
  `caretIntent` is written inside the gate, or a dropped repeat would leave a stale intent for the next block that mounts.
  A backlink row's editor unmounts on the commit, so repeats then reach the dispatcher with nothing focused.
  `editorOwnsHold` is the flag that makes it swallow them until the next fresh press.
  There the chord only finishes the edit (`onMoveUp` / `onMoveDown` just clear the intent); the move itself is Normal-mode work on the focused row.
  `BlockRow.move-dispatch.test.tsx` is the net.
- `Cmd/Ctrl+X` (cut) and `Cmd/Ctrl+Z` (undo) deliberately fall through to the webview — no catalog binding matches inside a textarea.
  Native per-keystroke undo is still broken: the controlled `value={draft()}` binding resets the textarea's undo stack on every keystroke (issue #80).
- Bracket auto-pairing lives in `@outl/shared/autocomplete` (`autoPairBracket` / `autoDeletePair`, TUI parity), never here.
  Wrapping a selection lives beside it (`wrapSelectionWithTyped`).
- The five inline autocomplete popups share one keyboard contract via `handlePopupNav` (`lib/popup-nav.ts`, unit-tested): arrows cycle, `Enter`/`Tab` with no modifiers accept, `Esc` closes.
  `Shift+Tab` outdents on every popup now (the page-ref one used to accept it).
- What each popup is triggered by and inserts: [`docs/desktop-ux.md`](desktop-ux.md#inline-autocomplete-popups).
  How a clicked `[label](url)` or `assets/…` link is routed (scheme guard, OS default app, the two import paths): [same page](desktop-ux.md#opening-an-external-labelurl-link).
- **The `/` menu lists this client's own actions, plus `/upload`, the workspace's templates and every plugin command.**
  Without the native half it was only those last three, so a workspace with no templates and no plugins opened a **one-row** popup while the TUI's `/` listed 31 built-ins.
  The rows come from `paletteActions` (`lib/palette-results.ts`) — the `Cmd+K` palette's own list, so "what can this client run" is answered once.
  **The name on each row is `outl_shortcuts::command_name`, read off `ActionSupportDto.command`, never derived here.**
  This client kebab-cased the variant (`/open-today`) while the TUI carried its own literal (`today`); two of 66 names coincided.
  An action the catalog did not name is **dropped** rather than named locally — the variant is not typeable after a `/`, so a fallback row would be visible and unreachable.
  **A native pick runs through `runNativeSlashCommand` (`lib/shortcuts.ts`), never a dispatcher of its own**, so a command cannot mean one thing from a chord and another from the menu.
  `installShortcuts` publishes that list and drops it on teardown, for the reason `loadPluginBindings` is not module-cached: a workspace swap brings a new handler map.
  Only the backend half (plugins, templates, inserts) is cached in `block-suggest.ts` — an empty native list cached before the dispatcher installed would leave the menu short forever.
  Net: `BlockRow.slash-menu.test.tsx`, a real `<BlockRow />` against a real dispatcher.
- **The `/date` picker takes the keyboard before anything else in `BlockEditor`.**
  `datePick.handleKey(e)` is the first line of `handleKeydown`, ahead of `Cmd+Shift+V` and the move-block chord.
  The keys it owns (`←`/`→`/`↑`/`↓`, `PgUp`/`PgDn`, `t`, `Enter`, `Esc`, all unmodified) get `preventDefault` plus `stopImmediatePropagation`, so the `window` dispatcher never also reads the arrow.
  Any other key, a modified one included, closes the picker and falls through.
  A bare modifier press and IME composition leave it open.
  The key map is chrome, so it lives in `components/block-date-pick.ts`, never in `@outl/shared/date-picker`.
  What each key does: [`docs/desktop-ux.md`](desktop-ux.md#inline-autocomplete-popups).

### A blur from outside outl

A blur the user caused ends the edit, as it always has.
A blur from outside outl saves the draft through `onSaveDraft` and stays in the block.
`components/block-blur.ts` owns the call, and the save keeps the commit's `raw !== wire` rule (#213).

**Who caused it** is three questions, in order (`blurIsExternal`):

1. `document.hasFocus()` false: the window lost focus (`Cmd+Tab`), so it is external.
2. A `relatedTarget`: outl moved focus somewhere named, so it is the user's.
3. A pointer or key input **in the same task**: a click blurs inside its own `mousedown`, and `Esc` calls `blur()` inside its own `keydown` (`chrome-handlers.ts`), so it is the user's.
   Anything else is external.

The case that bought it was measured, not assumed.
Clicking a suggestion in LanguageTool for Desktop's card **does not** take focus from the window: `hasFocus()` stays true.
LanguageTool blurs the textarea through the Accessibility API, with no `relatedTarget` and no input in the page, puts focus back about 1 ms later, and types the correction as a key event.
Committing on that blur unmounted the textarea, so the typed text had nowhere to go.
A "did the window lose focus" check alone misses it, which is why rule 3 exists.

**The task, not a time window.**
The input flag clears on the next macrotask, so a blur caused by the input runs in the same task and an Accessibility-driven blur arrives in one of its own.
That holds on a slow machine, where a millisecond threshold would not.

**A misread blur cannot strand the editor.**
After an in-window external blur, focus has `REFOCUS_DEADLINE_MS` (1 s) to come back to the textarea.
If it does not, the edit ends the way it used to, so the keyboard is never somewhere else while a block sits in Insert.
`Cmd+Tab` arms no deadline: coming back hands the caret back on its own.

What changed for whoever stood on "a blur leaves the block":

- **The save does not apply the reply** (`components/outline-commit.ts`).
  Re-rendering the outline would remount the textarea under the assistant.
  `wire` stays stale as a result, so a second save sends the same text again, which `edit_text` answers with no op.
  Plugin `onOp` hooks wait for the commit, whose sweep picks up every op since the last.
- **A save that comes back with `dropped_edit` ends the edit.**
  The block left the tree meanwhile and the backend kept the text in a new block; staying would re-target the next commit and keep the text twice.
- **`onSaveDraft` is optional, and a host without it commits as before.**
  `BacklinkRowEditor` omits it: an external blur still saves there, it just leaves the row.
- **The foreground refresh waits for the user to leave the block** (`foregroundRefreshPending` in `AppShell.tsx`).
  It used to run on every return because the blur had already ended the edit; it now owes a page re-read on the edit → idle transition, never the full replay a peer reload pays for.

Nets: `BlockRow.window-blur.test.tsx` covers both external blurs, a click, `Esc` and a moved focus still leaving, the ghost-op rule, the deadline both ways and the host without `onSaveDraft`.
`outline-commit.test.ts` pins that the reply is not applied and that `dropped_edit` ends the edit.

### Vim parity (Normal + Visual)

Chord list: [`docs/shortcuts.md`](shortcuts.md) — don't duplicate it here.
This section captures only the **architectural decisions** a contributor needs before touching the handler modules.

- **Three categories of vim op**, by what each needs from the cursor model.
  **Block-level** ops work on `selectedBlockId` or a range of ids, and are implemented.
  **Char-cursor** ops need a character cursor inside the block, which the desktop does not have (only an id).
  **Pending-input** ops read a second character first, which the dispatcher cannot do, so they count as char-cursor — blocked either way.
  Which chord sits in which bucket is `outl_shortcuts::support`, never a list here.

- **The 10 char-cursor entries have no handler at all.**
  `support` marks them `Missing(why::NO_CHAR_CURSOR)` and the dispatcher shows the catalog's sentence, so the message can't drift (invariant 12).
  Their catalog entries stay, so the help overlay still lists them.

- **Visual mode is real, and reachable without vim (issue #23).**
  `Mode::"vim-visual"` in the store with `visualAnchorId` + `lastVisualRange`.
  `SelectRange{Down,Up}` is bound in **both** Normal and Visual and grows the range via the DOM "nothing focused" → Normal fallback, so one machinery serves vim and non-vim.
  `extendVisualRange` stays in the outline, never crossing into the backlinks — a range op would land on another page's blocks.
  Every exit funnels through one `exitVisual()`, which captures `lastVisualRange` for `g v`.
  Nothing writes `mode` back afterwards, so `detectMode` lets a focused textarea or input outrank a stale resting `vim-normal` (issue #489); `vim-visual` and open overlays stay ahead of focus.

- **`<BatchToolbar />`** (`src/components/BatchToolbar.tsx`) floats while `mode === "vim-visual"` and fires the **same** `handlers` the keyboard does, so button and chord can't drift.
  Its **Delete** confirms when a selected block has children; keyboard `d` does not (vim convention).

- **The block clipboard is Normal-mode only** (cut is an id, copy and paste go through the OS clipboard), and two neighbours are tried-and-rejected rather than merely true.
  `O` creates with `beforeId` → `create_before`; **never reintroduce** the old create-at-tail plus `moveBlockDown` loop.
  The Visual highlight is a memoised `visualSet` (`Set<id>`) at the parent, because a per-row predicate is O(N²) per keystroke.
  `isInVisualRange` survives in `@outl/shared/outline` for tests only, and mobile's `Journal.tsx` mirrors `visualSet` by that name.
  The rest are rules too — range-op walk order, the fold walks, `A`'s caret intent, the clipboard's tagged value — each with an obvious alternative that is wrong quietly.
  They live in [`docs/shortcuts.md` → Desktop internals](shortcuts.md#desktop-internals-the-range-and-fold-handlers); read one before changing it.

### `Enter` outside a textarea (Normal mode)

With a block selected and nothing focused (the DOM fallback puts the dispatcher in Normal even with `vim_mode == false`), `Enter` resolves to the shared `OpenRefUnderCursor` —
and the desktop handler **always enters Insert on the block under the cursor, with no exceptions**.
A **backlink row** used to be the one carve-out: `Enter` opened the source page, because the row was read-only.
It is not read-only any more, so the exception went with the thing that justified it, and both chords that can reach a row (`i` and `Enter`) go through the single `onBacklink.enterInsert()`.
That is also what the TUI answers, where `Focus::Backlink` means `enter_insert_backlink` — so the two clients agree on `Enter` for the same reason rather than by coincidence.
The source page stays reachable without a chord: the group header is a `<button>`, which `lib/keyboard-reach.ts` makes a keyboard stop.

Why diverge from the TUI on the *ref*: it has a char cursor, so "open the ref under cursor" is well-defined there; the desktop only has a selected block, so **following a ref is the click on the token** (`onRefClick`) and `Enter` means edit.

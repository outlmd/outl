# CLAUDE.md — outl-tui

The TUI.
**Journal-first** — when you open `outl-tui`, you land on today's journal.
That's the spec; don't change it.

## Scope

- **Read + write** outline (text editing inside blocks, block create / indent / outdent / delete).
- Two modes: `Normal` (navigate, block ops) and `Insert` (edit a single block's text).
- Quick switcher (`Ctrl+P`) for fuzzy page/journal jumping.
- Outline panel for current page with inline visible cursor.
- Inline backlinks rendered below the outline (`Ctrl+B` toggles, `j/k` crosses the separator, `Ctrl+O` flips the sort direction).
  **One row per citing block plus its children (capped at `outl_actions::SUBTREE_MAX_DEPTH`, always expanded), and every row is editable where it is cited** — `i` / `Enter` edits the text, and task state, `g D`, delete, indent, outdent, both moves and `o` / `O` all act on that block on its own page.
  Recorded as `Capability::BacklinkInlineEdit` → `Full` on every client.
  The exception is the row of a page-level property (its block is the page root): every write on it is refused (`BacklinkTarget::is_page_property_row`), and `g o` opens the page.
  `g o` on a row opens the page its block lives on, at the block above it (`actions/nav/backlink_context.rs`, `Capability::BacklinkOpenContext`).
  It flushes the pending save, writes `outl_actions::unfold_ancestors` from the citing block (its parent if that is gone), opens the source page **without creating it**, and only then selects the parent by id, because `index_for_path` ignores folds and a path taken before the unfold lands on a hidden row.
  A top-level citing block opens the page alone; a vanished one says the catalog's `refusal::stale_backlink_block_unchanged_refusal` sentence and still opens the page.
  Outside the panel the chord only explains itself in the status line.
  Neither the header (a styled `Line` with no `block_starts` entry), nor a click (refused below the outline), nor `Enter` (it enters Insert) opens the page; `g o` is the door.
  The mechanism for the edits themselves is under "The commit pipeline this crate does not use yet" below.
- Nested pages listed below the backlinks (`os` shows `os/linux`, `os/linux/debian`) — **read-only**: `j`/`k` stop at the backlinks section, so opening one goes through the picker (`Ctrl+P`).
  Recorded as `Capability::NestedPages` → `Partial` in `outl_shortcuts::capability_support`, and the section header says so rather than leaving the user guessing.
- Block references and embeds: `((blk-XXXXXX))` resolves to the source block's text + page icon.
  `!((blk-XXXXXX))` (when the block contains a single embed token) expands the source block **and its children** read-only below the carrying block.
  `![[page]]` is the page-level twin ([#190](https://github.com/outlmd/outl/issues/190)).
  Its chip shows the target page's `icon::` and `title::`; a block whose *whole* text is the token expands that page's **top-level blocks** read-only below it, under the same depth cap.
  Recorded as `Capability::PageEmbed` → `Full` on the TUI column (`outl_shortcuts::capability_support` owns the row for every client).
  `Enter` on either form opens the source page and lands the cursor on the referenced block.
  The `y r` chord plus `/refer` and `/refer-embed` slash commands copy the current block's handle to the **OS clipboard** (via `arboard`) and stash it in `App::last_yanked_ref` for in-app paste;
  the `((` autocomplete matches block text in Insert (`search_block_text`: every word, any order, case-insensitive, not fuzzy).
- Help popup.

## Modes

| State | What it does |
|-------|--------------|
| `Normal` | navigation + block-structure ops (no text typing) |
| `Insert { block_path, buffer, original_text }` | text edits go to the buffer; commit writes back to AST + disk |

`Esc` from Insert commits.
`EditBuffer` also carries an in-block text selection (`anchor`, in `edit_buffer/selection.rs`): `Shift+←/→/Home/End` extend it inside the block (`input/insert.rs`, never across blocks), a plain arrow collapses it, `Backspace` / `Delete` remove it.
A typed char replaces it, except `*` `_` `~` `` ` `` and `[`, which wrap it and keep the inner text selected.
`view/edit_line.rs` paints it with the selected-bullet palette token, so the theme means one thing for "selected" (invariant 13).
The buffer carries the working text; on commit we replace the AST node's `.text` and call `save()`, which writes the `.md` and runs `outl_md::reconcile_md` to update the op log + sidecar.

## Navigation (Normal)

The full chord catalog (TUI + desktop side-by-side) lives in [`docs/shortcuts.md`](../../docs/shortcuts.md).
This section captures only the **architectural / TUI-specific behaviour** a contributor needs before touching `input/normal.rs`:

- **`c` is fold, not vim's "change".**
  Bullet row shows `▼ `/`▶ ` for parents (two-space gap on leaves so columns stay flush).
  Hidden subtrees are skipped by `j`/`k`.
  Persisted as `Op::SetCollapsed` in the op log — converges across devices through the CRDT, no per-file last-write-wins.
- **`z i` / `z o` zoom (Roam/Workflowy) is a render + nav window, not op-log state.**
  Lives in `actions/zoom.rs` (an `impl App` block) and hangs off `App::zoom_stack: Vec<Vec<usize>>` — a stack of **DFS paths**, top = current render root, empty = whole page.
  Path-based (not id-based) because the TUI already navigates the in-flight AST by path via `outl_md::outline_ops`, so the breadcrumb is just a walk down the root path's ancestors (`zoom_breadcrumb`, rendered in `view::chrome::breadcrumb`).
  `selected` / `id_by_flat` stay **whole-page** flat indices; `render_outline` draws only the root subtree but keeps `cursor` counting from the root's whole-page index (`zoom_root_node`), so nothing re-indexes.
  Navigation is confined to `zoom_root_window()` — `step_forward`/`step_backward` in `actions/nav/selection.rs` clamp to `[start, end)` and don't cross into backlinks while zoomed.
  Zooming a leaf is allowed (Workflowy shows just that block); `z o` at the page root is a silent no-op.
  **`App::page_sections_visible()` is the one owner of "are the page's own sections on screen"** — the inline backlinks and the nested-pages list, which answer questions about the *page* and read as the focused block's when drawn under its title.
  Three callers ask it and must not disagree: both renderers in `view::`, and the selection walk in `actions::nav::selection` that used to read `zoom_stack` directly.
  `zoom_in_on_selected` also resets `focus` to `Focus::Outline`: it reads `selected` (an outline index) and so fires with the cursor parked on a backlink row, which the zoom then takes off screen.
  Net: `a_zoom_takes_the_pages_backlinks_off_screen`, `a_zoom_takes_the_nested_pages_off_screen`, `zooming_in_brings_the_cursor_back_from_the_backlinks`.
  **Pure local view state** — never an `Op`, per-device, cleared on every view switch (`load_current_no_autorun` empties `zoom_stack` alongside `focus`).
  A stale root path (block moved/deleted) degrades to the whole page instead of panicking.
- **`z M` / `z R` skip-leaves contract.**
  `z M` (fold-all) walks the AST in DFS and only emits `Op::SetCollapsed(true)` for blocks with `!children.is_empty()`.
  Foldar leaf é invisível hoje, mas o op fica no log: adicionar children embaixo depois faria eles aparecerem colapsados (future-surprise).
  `z R` (unfold-all) caminha todos os ids porque descolapsar leaf não tem efeito futuro.
  `outl_actions::set_block_collapsed` **sempre** escreve op no log (mesmo quando o valor já bate) — o `Ok(false)` retornado é só telemetria pra UI, não "log untouched".
  A CRDT precisa de cada flip pra convergir flips concorrentes via HLC.
- **`y r` clipboard fallback.**
  `y r` (chord) copies `((blk-XXXXXX))` to the OS clipboard via `arboard` **and** stashes it in `last_yanked_ref`.
  Status flips to `yanked … (clipboard unavailable)` on headless / no-display environments — the in-app yank register still works.
- **`yy` / `Y` / Visual `y` write to the OS clipboard.**
  Every yank writes clean canonical outl markdown to the OS clipboard via two paths in `actions/yank.rs`:
  1. `arboard` — direct X11 / macOS clipboard API (requires a display server).
     Built without its `wayland-data-control` feature, so a Wayland session goes through XWayland.
  2. OSC 52 escape sequence (`\x1b]52;c;<base64>\x07`) — works over SSH, inside tmux, and in Chrome OS Crostini where `arboard` has no display server to talk to.
  The `arboard` handle is one process-wide `static` (`CLIPBOARD` in `actions/yank.rs`), not a `Clipboard` per yank.
  On X11 the handle *is* the selection owner, so dropping it right after `set_text` lost the text on sessions without a clipboard manager.
  A failed `set_text` drops the cached handle so the next yank reconnects (dead display connection).
  `run_with_theme_override` calls `release_os_clipboard` when the event loop ends, because a `static` is never dropped and `arboard` hands the selection to a clipboard manager only in `Drop`.
  A panic or a fatal signal skips it; the panic hook must not take that lock, since the panic may have happened while it was held.
  The status line reads `yanked N block(s) → clipboard` on success and `yanked N block(s) (clipboard unavailable)` when both paths fail.
  The yank register is always populated regardless.
- **`p` / `P` are OS clipboard paste, not yank-register paste.**
  `p` = paste **with formatting**: reads OS clipboard via `arboard` (`actions/paste.rs`) and routes to `outl_actions::paste_markdown` when `looks_like_outline` or multi-paragraph; else native splice.
  `P` = paste **without formatting**: reads OS clipboard and calls `outl_actions::paste_plain` — raw text as one block, no normalisation.
  The old in-app yank-register paste (`p`/`P` → paste after/before) was removed; the yank register is now mirrored to the OS clipboard on every `yy`/`Y`/`y`, so `p` picks it up via the clipboard path.
- **Paste over a selection (`actions/paste.rs`).**
  In Insert mode a plain-text `paste_external` with a selection asks `outl_md::link_over_selection` first: `Some(link)` replaces the selection (`pasted link`), `None` replaces it with the pasted text.
  A structured paste clears the selection and takes the block-graft path.
  The rule is owned by `outl-md`, not here: do not add a second one.
  A selection made with the mouse in the terminal itself never reaches outl, so it pastes at the caret.
- **Visual range captures top-level roots only.**
  When yank (`y`), delete (`d`), or `Esc` exits Visual, `remember_visual_range` walks the selected ids and drops any id whose ancestor is also in the selection (it already comes inside the ancestor's subtree via `copy_markdown`).
  This prevents the same block appearing twice in the copied markdown when a parent and child are both in the Visual range.
- **`Ctrl+O` toggles the backlinks sort direction.**
  Flips `App::backlinks_newest_first` and writes it to the workspace through `outl_actions::view_prefs::set_backlinks_order`, so it converges between devices ([RFC 0683](../../docs/rfcs/0683-synced-backlinks-view.md)) and never calls `outl_config::save`; no index rebuild, since `sort_backlinks` runs on every read.
  `[display] backlinks_order` is only the default, kept as `App::backlinks_order_default`, and the order is re-read from the workspace after every peer reload.
  The panel header shows the current direction (`↓ newest (^O)` / `↑ oldest (^O)`).
  Read at boot in `runtime/mod.rs` (workspace value first, config default only when unset) and set post-construction on `App` (mirrors `mouse_capture`'s wiring).
  The TUI applies no backlinks filter and draws no section fold.
  Ordering itself runs through `outl_actions::sort_backlinks` in `App::backlinks_for_slug`, the same function the desktop and mobile clients call.
- **Mouse capture (opt-in).**
  Set `[tui] mouse_capture = true` in `~/.config/outl/config.toml` to enable `Event::Mouse` handling (`actions/mouse.rs`).
  When active: the scroll wheel moves the outline selection, a click selects the block under the pointer, and a drag selects a range — on button release the range is yanked as markdown to the OS clipboard (same arboard + OSC 52 dual path as `y`).
  Default is `false` because capturing the mouse **disables the terminal's own text-selection** (Shift-drag in most terminals).
  The keyboard yank paths work regardless of this flag.
- **`Enter` is overloaded.**
  Open `[[ref]]` / `#tag` / journal / block ref (`((blk-X))` / `!((blk-X))`) under cursor, else enter Insert.
  On a block ref it jumps to the source page and positions the cursor on the referenced block; orphan handles surface a status message and stay put.
  It deliberately does **not** follow markdown links `[text](url)` — that's `g x` (below).
- **`g x` is overloaded (code exec first, then link).**
  The decision is the pure `decide_gx(text, cursor_col)` in `actions/exec.rs`.
  A fenced code block always runs — `extract_fence` wins, so `call:` / `query` / any ` ```lang ` still executes.
  Only when the block is **not** code does it consult `link_at_cursor` and open the markdown link under the cursor (anchor or URL) in the system browser via `App::open_external_url` (the `open` crate).
  Scheme-guarded to `http` / `https` / `mailto`, mirroring the desktop frontend's `openExternalUrl`.
  Neither present → a status-line message, not the old `run failed` modal (issue #183).
- **Quit is chord-only.**
  `q q` arms + confirms (single `q` is too easy to hit by accident).
  `Z Z` is the vim "save and quit" alias — outl auto-commits on every Normal boundary, so it reduces to `q q`.
  `Ctrl+C` commits any in-flight Insert before quitting.
- **`r` / `f` / `F` use `state.pending_input_op`.**
  A one-shot enum (mutually exclusive with `pending_chord`) consumed by the next `Char(c)` keystroke.
  Any other keystroke cancels.
- **`*` / `#` reuse the workspace search.** `search_word_under_cursor` extracts the word the cursor sits on (whitespace-bounded), opens the `/` overlay machinery, accepts the first hit, persists the rest into `last_search` so `n` / `N` walk them.
- **`n` / `N` repeat whichever search ran last** (vim).
  `LastSearch` (`actions/nav/search.rs`) is `Workspace { hits, cursor }` or `Page { query, highlight }`; see "Find in page" below.
- **Sidebar intercept.** With the sidebar open (`Ctrl+E`), `j` / `k` move the row selection, `Tab` cycles the section (Today / Pinned / Recent / Calendar), and `Enter` opens the focused page. `d` on a **regular page** arms a `delete page '<title>'? y/n` confirmation in the status line (`App::pending_page_action: Option<PendingPageAction>`); `y` / `Y` confirms and runs `outl_actions::delete_page` + `remove_page_projection` + `spawn_index_rebuild`, navigates to today if the deleted page was current, and announces to peers. Any other key cancels (and is swallowed, matching the `pending_input_op` contract). The same prompt carries `/merge` and the name collision `/rename` can hit (see "Merge" and "Rename" below) — `App::confirm_pending_page_action` is the one fork between the three, and `crate::pending_page_action` owns why they share one slot. Calendar rows are a no-op, and journals pinned/recent are excluded, so only regular pages can be deleted from the sidebar. The `g d` chord (Normal mode) routes through the same confirmation flow via `App::delete_page_from_chord`: with the sidebar focused it delegates to `sidebar_delete_current`, otherwise it arms the confirmation against the current page (refusing journals).
  The tail the merge and the rename share once their ops are in the log — the projection order, the invalidated undo entries, the remembered paths, both summaries — is `actions/page_commit.rs`, not either feature's module.
- **Visual range capture.**
  Every Visual exit (`Esc`, `y`, `d`) routes through `remember_visual_range` so `g v` can restore the last range.
- **Block moves (`K` / `J`, `Alt+↑/↓`, `Ctrl+Shift+↑/↓`).**
  Normal, Visual and Insert share `is_move_chord` (`Alt` without `Ctrl`, or `Ctrl+Shift`), because a terminal that does not deliver `Ctrl+Shift+↑` still has `Alt+↑`.
  `actions/block/move_block.rs` owns the single-block move and `App::rotate_run` is the one place the outline half touches the AST, over `outl_md::outline_ops::rotate_siblings`.
  `rotate_run` owns three things a bare rotate does not: the zoom guard, the undo snapshot taken only once the move is known to be legal (`snapshot_for_undo` clears redo, so a press at the edge must not take one), and rotating `id_by_flat` in step with the AST, which is what keeps `c` folding the block under the cursor.
  `read_flat_ids` / `adopt_flat_ids` realign that map after a reconcile, since undo restores the AST without touching it.
  In Insert the move keeps the same `NodeId` and the unsaved text, and closes an open autocomplete popup.
- **Visual range reorder.**
  `move_{up,down}_visual_range` rotate the range as one unit through `rotate_run`, so a parent selected with its children moves whole.
  Roots with different parents, or a range at the edge, refuse instead of scrambling.
  Anchor and cursor are found again by path, so the same blocks stay selected.

### Undo / redo (`u` / `Ctrl+R`)

`actions/history.rs` keeps two bounded `Vec<HistorySnapshot>` stacks, each snapshot a whole-page `ParsedPage` clone plus the `view_path` it came from.

One contract, and it was the alternative:

- **Ask whether the top snapshot applies here *before* touching either stack.**
  `restore_snapshot` takes its snapshot by value and refuses one belonging to another view, so the pop that used to precede it destroyed the entry ([#430](https://github.com/outlmd/outl/issues/430)).
  `redo` had the same shape, and gained a snapshot of a page nothing had undone.
  Nothing clears these stacks on navigation, so repeated presses on the wrong page drained the user's history with a status line that said `skipped`.
  `top_applies_here` is the single owner of that question; both callers ask it, and the pop is `expect`-safe behind it.
  The regression net is `undo_on_another_page_keeps_the_snapshot`, `repeated_undo_on_another_page_never_drains_the_stack`, `redo_on_another_page_keeps_the_snapshot`, plus `undo_on_its_own_page_still_consumes_the_snapshot` so the guard cannot pass by blocking everything.

- **A cross-page op snapshots the page it changes, not the page on screen.**
  `snapshot_page_for_undo(path, page)` is the sibling of `snapshot_for_undo`, and **`App::commit_backlink_mutation` is the one caller**.
  Every chord reachable from the backlinks panel goes through it — the text edit, `Ctrl+T`, `g D`, and the seven structural ops — so recording it once covers all of them instead of each branch remembering to.
  The snapshot carries the *source* page's path, so `top_applies_here` only lets it be restored once the user opens that page — pressing `u` while still on the referencing page reports `no undo for this page` and keeps it.
  This is why the guard above had to land first ([#431](https://github.com/outlmd/outl/issues/431) depends on [#430](https://github.com/outlmd/outl/issues/430)).
  The `.md`-first `g D` used to document the opposite ("undo in this view shouldn't silently flip TODOs in a different file"), which was correct while a popped snapshot was applied blind.
  That is root `CLAUDE.md` invariant 10 item 4: the exemption outlived its premise.
  `selected` / `cursor_col` are zeroed, because they index a page the user was not looking at.
  It takes the snapshot itself rather than through `CommitHooks::record_undo`, because that hook hands over a rendered `String` keyed by `NodeId` while this stack is keyed by `view_path`.

- **The caller owes the "did anything change" question**, because the snapshot is unconditional and pushing one clears `redo`.
  A boundary no-op — moving the first sibling up — would otherwise bury the displayed page's history under a foreign entry.
  `commit_insert` gates on `new_text != original_text`; the structural branches in `actions/block/structural.rs` ask the **tree** (`has_previous_sibling` / `has_next_sibling` / `can_outdent`) before committing.
  `move_up` / `move_down` report a boundary as `Ok(())`, so without that they would snapshot; `indent` / `outdent` return an `Err` there, which is history-safe but names a `NodeId` in the status line, and no outl surface shows a user a block id.
  Net: `a_boundary_no_op_leaves_both_history_stacks_unchanged`, `outdenting_a_top_level_backlink_says_nothing_and_records_nothing`.

**Still not covered**: neither `undid` nor `redid` says *what* came back, which is [#438](https://github.com/outlmd/outl/issues/438).

### Trash (`/trash`)

`actions/trash/` lists what has been deleted and puts one back; `view/trash.rs` draws it.
Its own pair rather than arms in `view/overlays.rs` / `actions/overlay.rs`, both at their frozen size baselines.

Six contracts, each of which was the alternative:

- **Opened from the command registry, not a chord.** One `TrashCommand` registration serves `/trash` and `:trash`, the surface `:sync` and `/template` already use, so it shows up in the slash menu with a description. A chord needs an `Action` variant and `outl_shortcuts::support`'s exhaustive `match` is frozen at its baseline; the three per-client verdicts it would force are the mechanism invariant 12 exists for, never the reason to skip it.
- **Both halves flush first.** The listing reads the workspace **tree** and this client edits an in-memory AST, so without `flush_pending_save()` a block deleted a keystroke ago is missing from the trash the user is looking at — the same trap `open_properties` documents. The restore flushes for the other direction: a pending save renders the AST over the `.md` the re-projection is about to write.
- **`Enter` on a deleted *page* row refuses.** `open_page_by_slug` reads a missing `.md` as "new page", seeds `title:: <slug>` and reconciles it, and `ensure_page_root_in_tree` then lifts the root out of the trash while the sidecar-less matching orphan-trashes each child on its own — so a key documented as read-only undid the delete and turned one trash row into forty. Reviving a page deliberately belongs to `page::open_or_create` (`page/revive.rs`), reached by opening the page *by name*; the nudge names that route instead of performing it. `enter_on_a_deleted_page_row_never_brings_the_page_back` asserts on the workspace, so a reworded refusal cannot make it pass.
- **The restore runs the whole `commit_page` pipeline**, not step 5 alone (`RestoreCommit`, the sibling of `CaptureCommit`). The undo snapshot is keyed to the **landing** page's path, not the open view's, because a restore can land on a page the user is not looking at — the cross-page rule `snapshot_page_for_undo` owns. Skipping it meant `u` after a restore applied the landing page's previous snapshot, re-trashing the block and reverting an unrelated edit.
- **A withheld projection is classified, and only a *cross-page* one is announced here.** `ProjectionRefusal::from_error` splits it, the same classifier `loading.rs` asks: `Retryable` is a `tracing::warn!` and nothing else (toasting it put a permissions error in the same voice as a frozen page), and `AheadOfLog` reaches the user. For the page **on screen** that is the persistent banner below, re-derived by `load_current` — so this path stays quiet. Only a restore into a page the user is *not* looking at gets a toast, because the banner's surface cannot reach it, and every word in it is `refusal::ahead_of_log_notice`'s.
- **The refusal is the backend's sentence, and it can arrive twice.** The row's own `refusal` is a snapshot of a verdict that reads the live tree, so `r` can be declined on a row that looked restorable. `trash::restore` re-asks `refusal_for` and its answer is the *same* string, which lands on the overlay's status line while the list re-reads itself. Nothing here phrases a refusal.

Recorded as `Capability::Trash` → `Full` on the TUI column; mobile is the one client left without a surface.

### Date picker (`/date`)

`actions/date_picker/` owns the keys and the insert; `view/date_picker.rs` draws the grid.
Keys for users: [`docs/tui-overlays.md`](../../docs/tui-overlays.md).

- **`InsertTextCommand::needs_args()` is `needs_args() && !picks_date()`, never a `"date"` literal.**
  Both slash paths read the trait, so the frozen `autocomplete.rs` and `actions/overlay.rs` did not change.
  `execute` with empty args opens the picker in Insert; outside it (only `:date` reaches there) it falls through to `resolve` and prints `DATE_USAGE`.
  Side effect: no ` …` suffix on `/date`.
- **A `/` inside an open `[[` / `((` is part of the title, not a trigger.** `actions/slash_in_ref.rs` is the guard `detect_trigger` asks, mirroring `@outl/shared/autocomplete`'s `detectSlashContext`.
- **The token is gone before the picker opens, and `Esc` / `q` leave it gone.**
  Cancelling keeps Insert with the block as it was before the `/`.
- **No commit while it is open.** The Insert buffer lives under `Overlay::DatePicker`; the picker owns the keyboard, never the text.
- **The text is the catalog's.** Accept is `insert::resolve_named(command, journal_slug(cursor), now)`; moves are `outl_actions::date_picker::step`, the grid `month_grid`, today `clock::today()`.
- **An accept with no Insert buffer inserts nothing.** `Ctrl+S` commits Insert under an open overlay; `Enter` then reports it and closes.
- **`:` falls back to `Overlay::Command("date ")`**, so a typed offset (`+3d`) stays TUI-only and one keystroke away.

Mouse events, and a paste while the grid is up, bypass the overlay router and hit the buffer underneath.
A paste with a query field open (the `:` line included) lands in that field instead: `paste_external` asks `input::query_buffer_mut` before anything else.
Net: `actions/date_picker/tests.rs`.

### Merge (`/merge <page>`)

`actions/merge/` folds the open page into another and asks first; the merge itself is `outl_actions::merge_pages` (RFC 0557).
User-facing behaviour is in [`docs/tui.md`](../../docs/tui.md) under "Pages".

Four contracts, each of which was the alternative:

- **Opened from the command registry, not a chord, and recorded as `Capability::PageMerge`.** One `MergeCommand` registration serves `/merge` and `:merge`. All three columns are `Full`: the desktop and mobile apps reach the same `merge_pages` through their own merge picker.
- **The confirmation is the page delete's, not a second modal.** `PendingSidebarDelete` carries `merge_into: Option<String>`; `Some` makes the existing `y/n` intercept in `input/normal.rs` run `confirm_page_merge` instead of the delete. `state.rs` sits at its size baseline, so the struct gained a field rather than the `App` growing a second pending slot.
- **Projection is the CLI's order.** The mutation runs once, then `commit_page` (an empty mutation, for its guarded projection and announce) on every `touched_pages` slug through `CaptureCommit`, and the source's `.md` is removed only once the target itself projected. A withheld projection is classified like the trash restore's: `AheadOfLog` carries `refusal::ahead_of_log_notice`'s sentence, and a retryable one is said once too, because the source file stays behind in that case.
- **The undo and redo entries of every touched page are dropped, and that is the point.** A snapshot of the target from before the merge, restored by `u`, would render the merged blocks away and reconcile that as a delete. The status line says `can't be undone here` up front rather than leaving `u` to do something surprising.

The rename shares the prompt: `/rename` onto a taken name arms it with `PageAction::RenameCollision` and `rename_or_merge` behind the `y`, landing back in `App::finish_merge`.

### Rename (`/rename <new name>`)

`actions/page_rename/` renames the open page and respells every mention; the rename itself is `outl_actions::rename_page` (RFC 0557).
The slug is `slugify(new_name)` and the title is the trimmed input, the same split the Tauri command layer makes — including `slugify`'s `untitled` fallback for a name that folds to nothing, because a TUI-only refusal there would be this client declining what the GUIs accept.

**Only the collision asks.** A rename onto a free name runs on the keystroke (rename it back and you are where you were); `ActionError::PageExists` becomes the shared `y/n`.

Four contracts, and each one is a silent corruption rather than an error:

- **`flush_pending_save()` first, then the view moves.** `persist` renders `self.page` to `self.current_path()`, so a `View::Page` left on the old path recreates `pages/<old>.md` on the next keystroke and reconciles it back into a page — and `current_slug()` is the file stem, so every downstream reader is stale until the view moves. `land_on_page_or_today` never opens the page by slug, for the reason the merge gives.
- **`recent_paths` and `last_search` are repointed** (`App::repoint_remembered_path`). The sidebar's Recent rows open by path and the persisted hits carry one, and one `Enter` on a stale row is RFC 0557 known limit 5: `open_or_create` writes `page-slug = <old>` onto the renamed page and silently undoes the rename. The merge forgets the source's path through the same helper, which it also needed and did not have.
- **Undo and redo are dropped over `touched_pages` *plus* the old slug.** A `HistorySnapshot` is keyed by `view_path` and `restore_snapshot` refuses a mismatch, so a stale entry is inert *until the old path comes back* — at which point restoring it writes a pre-rename render to a file that reconciles the rename away.
- **The summary reports `skipped_namespace_refs`.** `rename_page` leaves `[[old/child]]` alone on purpose; a summary that drops the count leaves the user with mentions they cannot see were not updated.

**`title::` is a rename, not a property.** `App::write_page_property` is the single owner of that fork and both doors onto a page-level property go through it — the `g p` overlay's Page scope and `/prop-page <key> <value>`. Writing `title` into the AST changed the page's name and respelled no `[[mention]]` of it, which is the silent half-rename `page-slug`'s own refusal ("rename the page instead") already points away from. The slug does **not** move: `rename_page` takes the two names separately. Emptying it is refused rather than leaving the page nameless, because `rename_page` has no way to express a blank title.

Recorded as `Capability::PageRename` → `Full` on all three columns. `Full` on this client although there is no chord and no clickable title, because `PageMerge` reaches the same backend by the same mechanism (a slash command plus a `y/n`) and is `Full` — two rows disagreeing about whether a `/` command delivers a capability is the drift the catalog exists to remove.

### Properties (`g p`)

`g p` opens the property editor for the selected block (`actions/properties.rs` + `view/properties.rs`, keys routed by `input/overlay.rs::handle_properties_key`).
`j` / `k` move, `Enter` edits the highlighted **value**, `o` adds a pair (key first, `Enter` advances to the value, `Enter` again saves), `d d` deletes, `p` flips between block and page scope, `Esc` / `q` closes.

Three contracts worth knowing before touching it:

- **Rows come from the parsed AST, not the workspace tree.**
  `set_property_on_current_block` / `set_property_on_page` write the AST, and the two only meet at a save boundary — reading the tree would list a value the user cannot see in the outline and would drop the one they just typed.
  This is the same trap `actions/reminders.rs` documents for `g r`.
  `outl_actions::property::page_properties` is therefore **not** the reader here; the structural-key predicate it uses (`outl_actions::tree::is_page_model_key`) is, so `page-slug` / `page-kind` are filtered out of the list and refused on create.
  **`title` is not one of those keys and must not become one**: it is listed and editable, and the write goes through `App::write_page_property` → the rename, because changing the name without respelling every `[[mention]]` is the half-rename that refusal points away from. See "Rename" above.
- **Key completion is `outl_actions::known_keys`, snapshotted on open.**
  Frequency-ranked, one owner shared with the GUI clients.
  Snapshotted because the overlay owns the keyboard while it is up, so no key can appear mid-session; `open_properties` calls `flush_pending_save()` first so the catalogue isn't one coalesced edit behind.
  `key_completions` (pure, tested) is the prefix-then-substring ranking `Tab` walks.
- **The value field reuses Insert mode's autocomplete wholesale.**
  Same `detect_trigger`, same `candidates_for_pageref` / `candidates_for_tag`, same `App::autocomplete` slot, same popup renderer — only the accept differs (`apply_value_completion` writes a `String`, `accept_autocomplete` writes an `EditBuffer`).
  Only `[[` and `#` are honoured: `((`, `/`, `@` and `:` are ordinary characters in a property value.
  Because the popup renders off `App::autocomplete` independently of `App::overlay`, **anything that closes the overlay must clear it** (`close_properties`), or a dangling box paints over the outline with no keystream to dismiss it.

**`g p` used to be the `pinned::` toggle; that moved to `g P`.**
Both spellings now live in the shared catalog (`Action::OpenProperties` / `Action::TogglePin`) with drift-guard tests at the bottom of `input/normal.rs`, because a chord outside the catalog is a chord the duplicate-detection test cannot see — which is how the collision happened in the first place.

### Reminders (`remind::`)

`g r` attaches a starter rule (`remind:: 9am`) to the selected block; it **reports** an existing rule instead of overwriting, so the chord can't discard a carefully typed schedule.
`g R` writes the "nag me" preset (`now every 1h until DONE`) and **does** overwrite — escalating is an explicit act.
`g n` opens the reminders overlay (`Enter` opens the page, `s` snoozes 1h, `Esc` / `q` closes).

The issue's original sketch put the overlay on `Ctrl+R`; that is already Redo in Normal mode, and a terminal can't distinguish `Ctrl+R` from `Ctrl+Shift+R` — hence the `g` family here and `Cmd/Ctrl+Shift+R` on the desktop only.

**The TUI delivers too, while it's open.** `deliver_due_reminders` runs on the event-loop tick (after the peer-ops and orphan polls, so a rule or snooze that just synced is honoured on the same tick) and fires an OSC 9 desktop notification plus a 10s toast. OSC 9 is the sibling of the OSC 52 in `actions/yank.rs`: emitted only when stdout is a terminal, best-effort, and the toast covers the emulators that ignore it. Delivery is skipped in Insert mode (a repaint mid-keystroke is how you get the feature turned off) and the fire isn't lost, the fired log only records what actually went out. A reminder due with the TUI closed *is* lost to this client, which is the real limit of a terminal session.
Every schedule question routes to `outl_actions::reminders` (`actions/reminders.rs` is pure wiring) — see [`docs/reminders.md`](../../docs/reminders.md).

## Insert mode

Full Insert key list is in [`docs/shortcuts.md`](../../docs/shortcuts.md).
TUI-specific contracts worth remembering:

- **`Esc` commits** through `commit_insert` (writes buffer → AST → disk via `outl_md::reconcile_md`).
  Aborting without commit is `abort_insert` — wired to nothing today; we never lose user keystrokes silently.
- **`Enter` splits the block at the cursor (issue #184).**
  The text before the cursor stays in the current block (the head), the text from the cursor onward moves into a new sibling created right below (the tail), and Insert re-enters on the new block with the cursor parked at its start.
  Cursor at the end of the text is the degenerate case: an empty tail, i.e. the old "commit + new block below" behaviour.
  Cursor at the start empties the head and pushes the whole line down into the sibling — "open an empty block above".
  The Insert-mode commit path also drains `pending_reload` (peer-ops poller held it back during the edit).
- **`Backspace` on an empty block deletes the block** and moves selection to the previous one — the only structural mutation that can happen from Insert.
- **An arrow key at the block's edge walks into the neighbour, still in Insert** — the outline reads as one continuous document.
  `←` at offset 0 lands at the end of the block above, `→` at the end lands at the start of the one below, and `↑` / `↓` on the buffer's first / last line carry the cursor's preferred column over (`EditBuffer::move_up` / `move_down` absorb the move inside a multi-line buffer first, so a fenced code block navigates internally).
  The column lands on the neighbour's line that **faces** the block being left (`EditBuffer::land_on_edge_line`): `↑` arrives on its last line, `↓` on its first, clamped to that line's end, the same landing as `@outl/shared/caret-nav`'s `entryCaretOffset`.
  **All four arms ask `cross_block_nav_eligible` now**, and `←` / `→` used to skip it: `enter_insert` dispatches on `Focus`, so spilling out of a source-page backlink edit committed a cross-page write per keystroke and opened the *next backlink's* file, while `↑` / `↓` correctly declined the same case.
  `cross_block_step` carries the other half of that guard, stopping in Normal when `move_selection` crosses into the backlinks panel.
  Nets: `cross_block_nav_tests` at the bottom of `input/insert.rs`.
  A **line** here is a logical `\n` line, never a soft-wrapped visual one; the GUI clients hold the same rule through `@outl/shared/caret-nav`, which mirrors these two functions.
- **`Home` / `End` move within the cursor's own line**, not the whole buffer.
  Identical for a single-line block, which is every ordinary one; it differs inside a multi-line buffer, where `Home` used to jump to the top of the fence while its doc comment already said "line".
  The `(line, col) ↔ char_idx` math is `outl_md::view`'s, like `move_up`'s — one owner, shared with the renderer.
- **A `Char` arm that writes text asks `input::is_typed_text(key.modifiers)` first.**
  crossterm reports `Ctrl+W` as `Char('w')` plus `CONTROL`, so an arm matching `Char(ch)` and inserting it turns the whole readline set (`Ctrl+A/E/W/U/K/B/F`) into literal letters in the block ([#429](https://github.com/outlmd/outl/issues/429)).
  Two places write typed text and both ask: the Insert text arm, and `input::line_edit::apply_line_key`, the one line editor every overlay query field goes through.
  The predicate is an **allowlist** (`SHIFT` only), so a modifier this crate has not seen yet reads as a chord rather than as text: guessing wrong that way drops a keystroke the user can see, guessing wrong the other way edits their notes.
  It is deliberately placed *below* the modifier-specific arms (`Ctrl+T`, `Ctrl+Enter`), which still match first.
  A rejected chord currently falls through to `_ => {}` and says nothing, which is [#436](https://github.com/outlmd/outl/issues/436), not this.
- **Autocomplete triggers** are pure trigger-detection inside the buffer (`[[`, `#`, `((`, `/`); they own the keystream while their popup is open.
  See `actions/autocomplete.rs` for the trigger detector contract.
- **Drag-and-drop file upload (`actions/paste.rs`).**
  Terminals report a file dragged into the window as its path pasted as text (bracketed `Event::Paste`).
  In Insert mode, `paste_external` first runs the pure `looks_like_dropped_files` decision *before* the normal paste flow.
  If the payload is exactly the path(s) of existing file(s), it imports each via `outl_actions::import_asset` (into `<root>/assets/<hash>.<ext>`, capped by `[assets] max_bytes`).
  The returned markdown link(s) splice at the caret through the same `EditBuffer::insert_str` the normal Insert-mode paste uses, so the edit commits on the next Esc like any keystroke (AST-first model intact).
  **Anti-hijack heuristic**: the pure `looks_like_dropped_file_path(&str) -> Option<PathBuf>` returns `Some` only when the trimmed payload is a **single line** AND names an **existing file** (`Path::is_file()`).
  Pasting a real file's path into an outliner is rare, so both guards together keep a legitimate text paste from being stolen.
  Multi-file (`looks_like_dropped_files`) requires **every** newline-separated line to be an existing file, else the whole payload falls back to normal paste.
  macOS backslash-escaped spaces (`/dir/my\ file.pdf`) are unescaped as a fallback only when the raw token isn't already a file.
  On an import error (too large, IO) the status line shows the error and **nothing** is inserted — a raw path in the block is worse than a retryable no-op.
  The pure decision lives apart from the import effect so it's unit-tested without touching the workspace.

## Visual conventions

- Selected block is highlighted with a colored bullet.
- In Insert mode the caret **marks the character it sits before** instead of splicing a `▏` into the text, which cost a column and shifted the tail of the line ([#320](https://github.com/outlmd/outl/issues/320)).
  How it looks (underline, `cursor_caret_fg`, the `▏` past end-of-line) and how to theme it live in [`docs/theming.md`](../../docs/theming.md#tips) — don't duplicate them here.
  The contracts this crate has to hold up:
  `Theme::cursor_caret_on_char` is the single owner of the caret style, and it lives in `theme.rs` on purpose, because that file declares itself the owner of the modifier formula and a modifier decided in a view module would be a second owner of it.
  **A space the cursor sits on is not a separator.**
  `view::wrap` absorbs and trims spaces at a wrap boundary, which was safe while the caret was its own glyph and stopped being safe the moment the caret became the cell; `push_wrapped` takes the cursor's style so it can tell the two apart.
  Overlay query fields draw through `view::edit_line::query_line`, this same painter, so their caret sits on a char too.
  The property-row and plugin-settings inputs keep a trailing `▏` because they are still append-only (no cursor in `PropertyEdit`), so their caret is always past the last character.
  Recorded gap: the caret styles one `char`, not a grapheme cluster, so on a zero-width continuation code point (combining accent, ZWJ) it paints nothing.
  Closing that needs grapheme segmentation, which this workspace does not depend on.
- In Normal mode on the selected block, a block cursor (white bg) sits on the character under `cursor_col`.
- Other (non-focused) blocks render markdown prettily: `**bold**` shows as bold without asterisks,
  `*italic*` as italic,
  `~~strike~~` struck through,
  `` `code` `` in green,
  `[text](url)` blue-underlined,
  `[[ref]]` cyan-underlined (no brackets),
  `#tag` magenta-underlined,
  `((blk-XXXXXX))` resolves to the source block's text + page icon (orphan handles render dimmed),
  `![[page]]` resolves to the target page's icon + `↳ ` + `title::` (an unknown name renders the literal `![[name]]` dimmed, like an orphan handle),
  `:shortcode:` renders as the unicode glyph (`:tada:` → 🎉; unknown shortcodes never tokenize so the literal stays visible).
- The selected/editing block keeps `:` (dim) + shortcode (raw) + `:` (dim) so cursor columns match source bytes 1:1 — the pretty render is the only place the glyph appears.
- A block whose **whole** text is one embed token (whitespace OK around it) expands that embed read-only below itself.
  Two spellings, one geometry.
  `!((blk-XXXXXX))` expands the source block's **children**, `![[page]]` the target page's **top-level blocks** — in both cases the carrying row already holds the parent (the block's text, or the page's title) as its chip.
  Conventions:
  - Every embed row carries a `↳ ` prefix (root + descendants) so the expansion reads as one cohesive block.
  - Descendants get `2 * (depth + 1)` spaces of padding before `↳ ` so children align under the source root's *text*, not under its `↳ `.
  - Outer indent (`│ ` guides) matches the carrying block's outline depth.
  - Task checkboxes (`☐` TODO / `◐` DOING / `☑` DONE), page refs and tags render with their normal styling inside the expansion (via `render_pretty_block_text`).
  - Recursion is capped at `EMBED_MAX_DEPTH` (4), shared by both spellings — never a second constant.
  - Expansion runs in every render mode — but the carrying block's first row keeps the raw `!((…))` / `![[…]]` literal under the cursor so column-byte alignment holds.
  - The expanded rows are **visual only**: they don't move the flat `cursor`, so `j` / `k` cross the whole expansion in one step.
- The selected/editing block renders **raw** (delimiters visible, dimmed) so cursor columns map 1:1 to source bytes — including the literal `((blk-XXXXXX))`, `!((blk-XXXXXX))` and `![[page]]` forms.

### `view::embed` owns borrowed content

Three contracts, each of which was the alternative:

- **`emit_block_embed` is the single entry point**, so `view::outline` contributes only the indent.
  "Does this block borrow content, and what" is one question with two spellings, and two `if let`s at the call site makes their order load-bearing.
  `the_two_bare_embed_predicates_never_both_answer` pins that it is not.
- **The depth cap is the guard, and it stays sufficient because nothing recurses.**
  An embed nested *inside* an expansion renders as the inline chip — the source block's text for `!((blk-X))`, the page's title for `![[page]]` — and is never expanded again.
  So an `A → B → A` cycle, at the block level or the page level, never enters `emit_embedded_children`, which walks concrete `OutlineNode` data and re-resolves nothing.
  Widening that is what would need a `visited` set, not a bigger cap.
- **The page embed's two inline renders live here, not in `view::inline` beside their sibling arms.**
  One module owns every shape borrowed content takes, and `inline.rs` sits at the file-size ratchet while this one does not.
  The arms in `inline.rs` are thin delegations, pinned as wired by `the_pretty_render_shows_the_title_inside_prose` and `the_cursor_bearing_render_keeps_the_source_verbatim`.
  The unit tests on `page_embed_chip` / `page_embed_raw` pass either way, which is why those two exist.

`page_embed_roots` walks `WorkspaceIndex::block_at_location(slug, &[i])` from `0` until it misses, because the index exposes no ordered per-page list.
It drops `properties`: the block index stores them **lowercased** for the query DSL's `prop:` filter, so handing them to a renderer would print a key the user never typed, and the expansion draws text and children only.

**Recorded gap**: `Ctrl+T` on a bare `![[page]]` row prefixes `TODO ` onto the token.
`toggle_todo` (`actions/block/metadata.rs`) routes a bare `!((blk-X))` row to the *source* block's state for exactly this reason, and a page embed has no single source block to route to.
The ref survives (the chip still renders inside prose), but the row stops expanding — a surprise, not data loss.
- A block whose text starts with the CommonMark `"> "` prefix renders with a left `│ ` bar (dimmed, `theme.dim`) and full body colour — the `│` is enough of a cue, dimming refs / tags / bold would erase their affordance.
  Same affordance as `TODO`/`DONE`.
  The chrome lives in **`view::inline::render_pretty_block_text_impl`** and is the **only owner** of the bar + checkbox + token rendering pipeline;
  the outline view's `BlockRowKind::Bullet if single_line_pretty` branch delegates to it directly (one owner, every caller wraps).
  The bar composes with the task checkbox (`│ ☐ foo`) and `view::inline::split_block_prefixes` accepts the prefixes in **either order**, so `"> TODO foo"` and `"TODO > foo"` render the same.
- **A block whose whole text is a markdown table draws as a grid** (`view/table.rs`).
  The block is re-emitted through `outl_md::render_table` before `block_to_rows` splits it, so every column is padded to its widest cell and the `│` separators line up down the grid; the delimiter row is drawn as `├────┼────┤` (dim) by substituting one character per input character, which is what keeps its junctions under the row above.
  Cell contents go through the inline tokenizer, so a `[[ref]]` or `**bold**` inside a cell renders like it does anywhere else, and `\|` shows as `|` (via `outl_md::unescape_cell`, the shared owner of that decision).
  **Pretty only** — the cursor modes render the raw source, because padding the user never typed would put the caret on the wrong character, the same rule `render_markdown_inline` follows.
  A table wider than the pane wraps instead of scrolling sideways; that gap is recorded as `Capability::TableRendering` → `Partial` in `outl_shortcuts::capability_support`, with the wording the user sees.
- **Task states draw as `☐` (TODO), `◐` (DOING), `☑` (DONE).**
  DOING shares `theme.todo_open`'s colour rather than claiming a third palette entry — it is unfinished work and the glyph already says which kind.
  Only DONE dims and strikes the body.
  `Ctrl+T` walks `none → TODO → DOING → DONE → none`; in Insert mode `cycle_todo_inline` shifts the caret by the **difference between the two prefixes** (`DOING ` is one wider than its neighbours), never by a constant.
- **Every row a block owns starts in the block's text column**, and `view::row_chrome` is the only module that decides where that is.
  `push_body_indent` owns the pad between the `│ ` indent guides and the text (two cells of fold slot, two of `- ` bullet, plus `AUTO_RUN_PAD` when the block carries `auto-run::`); `push_property_row` owns the whole `key:: value` row and calls it.
  The outline and the backlinks mini-outline both go through those two — they are one measurement, and three separate copies of it is what [#319](https://github.com/outlmd/outl/issues/319) was.
  Property rows landed under the fold marker, the auto-run pad was one space while `⚡` measures two, and backlinks never drew the `property_glyph` at all, so a `remind::` read differently depending on which pane you saw it in.
  Property rows wrap through `push_wrapped` like any block row; a long `template::` used to be clipped at the right edge with nothing to say it had been.
- IDs are **never** shown.
- Mode tag (`NORMAL`/`INSERT`) appears in the header.
- **Block text word-wraps to the pane width** (issue #99).
  Terminals don't reflow, and `Paragraph::wrap` can't be used because it expands lines *after* layout and would desync the `selected_line` scroll index.
  So `view::wrap::push_wrapped` emits the wrapped `Line`s up front: the first visual row keeps the bullet/fold `head`, continuations re-indent under the text column, and the `│ ` indent rails repeat on every row.
  Wrapping runs on the already-styled `Span`s (post-tokenization), so a break never splits a `**bold**` token back into literal asterisks.
  **Cursor rows (Insert / Normal-selected) wrap too** — `emit_row_with_cursor` bakes the caret / block cursor into the row's `Span`s *before* `push_wrapped` runs, and returns the style it used so the wrapper can protect that cell (see the caret bullet under Visual conventions).
  Reflowing just carries the cursor onto its wrapped visual row: the char offset was already consumed turning it into a span, so there's nothing left to desync.
  The earlier "cursor rows pass width `0`" workaround was the actual #99 regression: the selected block stayed on one overflowing line and only wrapped once the cursor left it (`viewing mode won't wrap until I navigate away`).
  `text_width == 0` is still the "don't wrap" sentinel, but only headless renders pass it now.

## Find in page (`/`, `Ctrl+F`)

`actions/find/` owns the bar and what happens to a match, `view/find.rs` draws the bar, and `view/find_highlight.rs` marks matches on outline rows.
Where a query occurs is `outl_md::find`'s answer (char ranges, case-insensitive), never this crate's.
User-facing behaviour: [`docs/tui.md`](../../docs/tui.md#finding-and-jumping).

Six contracts, each of which was the alternative:

- **Typing writes no op.**
  The preview moves the selection only onto a visible match; a folded one is counted and steppable.
  Only `Enter` (or `n` / `N`) unfolds, through `App::reveal_row` → `outl_actions::unfold_ancestors`, a synced `SetCollapsed`.
  Net: `typing_writes_no_ops`, `n_onto_a_folded_page_match_unfolds_and_lands_on_it`.
- **A reload under the open bar re-matches.**
  An external edit, a peer sync and `Ctrl+L` all reparse the page in Normal mode with the bar still open, so the stored flat indices named other blocks and `Enter` unfolded an unrelated block's ancestors.
  `load_current_no_autorun`, the one sink of every reload, calls `App::rematch_find_after_reload`.
  Net: `a_reload_under_the_bar_re_matches_before_enter`.
- **`App::reveal_row` is the one "select this row, unfolding above it" in the crate**, and `jump_to_search_hit` uses it too.
  A workspace hit in a folded block used to select a hidden row.
  It flushes before trusting `id_by_flat`, and a row with no id refuses in the status line.
  On a refusal `jump_to_search_hit` parks on the fold hiding the hit and keeps the reason instead of writing `hit i/n` over it.
- **`LastSearch::Page` holds the query, not the matches.**
  Each `n` re-matches the open page, so nothing goes stale and `repoint_remembered_path` touches only the `Workspace` variant.
- **The page is matched once per edit; a row is matched on its own visible text.**
  `refresh_find` is the only `find_in_outline` call outside `n` / `N`.
  `emit_block_lines` runs `find_in_text` per painted row, only while `App::find_highlight` is `Some`, and never on the row being edited (invariant 15).
  A pretty row hides `[[` and turns `TODO ` into `☐`, so those count but have nothing to mark.
  The mirror case is gated: a pretty row also shows text its block does not hold (a resolved `((ref))`, an embed, a page title), so `render_block` paints only a block `block_counts` says the find counts.
  Inside a counted block a chip's borrowed text can still be marked, a superset and never a mark `n` cannot reach.
  Net: `a_ref_whose_source_matches_is_not_painted`, `the_row_being_edited_is_never_painted`.
- **`Esc` restores the origin** (selection, cursor, focus, scroll).
  `Esc` in Normal clears the highlight; the catalog's `Esc` row is a recorded divergence.

`Ctrl+F` is the catalog's `Action::FindInPage`, a `Global` row (so the desktop catches it inside a block before WebView2 does); the TUI answers it from its Normal arm only.
Plain `/` in Normal is the same action (vim's search key, a `Normal` catalog row), and the slash menu it used to open is on `\`, because `:` runs the same registry but lists nothing.
All three have their arm in the `tui_normal_arms` snapshot; `Ctrl+F` and `/` have `AGREED` rows, `\` is `TUI_ONLY`.
`Ctrl+F` and bare `Esc` are in `input::plugin_chord::native_normal_chord` too, so a plugin binding cannot shadow either.

## Overlay query fields

The quick switcher, search, the `:` line, the `/` menu, the template picker and the find bar keep their query in an `EditBuffer`, and `handle_overlay_key` hands every keystroke to `input::line_edit::apply_line_key` before the overlay's own arms.
Users' keys: [`docs/tui-overlays.md`](../../docs/tui-overlays.md#typing-in-a-query).

Four contracts:

- **`input::query_buffer_mut` is the one list of which overlays have a query.**
  The router, `paste_external` and the tests' `query_of` all ask it, so a new query overlay that is missing from it neither edits nor takes a paste.
  `refresh_query` is its re-filter twin.
  A paste lands as one line, split on `\r` as well as `\n`, because terminals send a pasted newline as CR.
- **Only `LineKey::Edited` re-filters.**
  A caret move, or a delete with nothing to delete, is `Moved`, because `refresh_search` scores the whole block index (invariant 15).
  Net: `moving_the_caret_does_not_re_run_the_search`.
- **An unknown chord is `Unhandled` and types nothing**, the #429 guarantee `is_typed_text` gives the Insert arm.
  Insert mode does not use this editor: its readline chords are still only guarded ([#436](https://github.com/outlmd/outl/issues/436)).
- **A word is `edit_buffer::word_left` / `word_right`**, the same two functions Normal mode's `w` / `b` call, so the two cannot drift.

Recorded gap: the field has no horizontal scroll, so a query wider than its box is cut at the right edge and the caret can sit past it.

## Overlay list scrolling

`view/overlays.rs`'s `scroll_to_keep_visible(selected, visible)` is the one owner of a list popup's vertical offset, and both the template picker and the reminders list call it.

Two bugs it replaced, in one expression:

- **`Paragraph::scroll` takes `(Vertical, Horizontal)`.** Both overlays passed `(0, selected - 5)`, so they scrolled **sideways**: rows slid out of the card while the selected row stayed below the bottom edge ([#445](https://github.com/outlmd/outl/issues/445)). `ratatui-widgets`' own doc flags the order as the exception to the crate's convention, which is how two call sites got it wrong and three others (the slash palette, plugin settings) got it right.
- **The offset has to come from the viewport height.** `selected > 5` scrolled a 20-row popup that had room to spare, and under-scrolled a 3-row one. The offset is now the smallest that puts `selected` on the last visible row, zero while it already fits.

`u16::try_from(...).unwrap_or(u16::MAX)` rather than `as u16`, so a list longer than 65,535 rows clamps instead of wrapping to the top.

## Empty states

Two screens rendered nothing where they had something to say ([#448](https://github.com/outlmd/outl/issues/448)).

- **`view/outline.rs`'s `starter_hint`** draws one line under the lone bullet of a brand-new page.
  Journal-first means the product's first screen is today's journal, and a fresh one is seeded with a single empty bullet (`actions/lifecycle/loading.rs`), so a new install opened on a box titled `Outline` holding `- ` and naming no key — while every overlay in this crate already had considered empty copy.
  It is **one line, not a modal**: the desktop's two-step first run does not translate here, where the shell is itself a surface and `outl init` already prints.
  Gated on exactly one blank block and suppressed in Insert, so it cannot shift a row under the caret.
  It is not a `block_starts` entry — there is no block there to click.
- **`view/backlinks.rs`'s `empty_section_notice`** distinguishes "no backlinks" from "not known yet".
  The section returned nothing while the background index was still building, so on a large workspace that was indistinguishable from a page with zero backlinks for seconds.
  `App::has_pending_backlink_index` already answered it and no view asked.
  The `show_backlinks` toggle wins over both, so `B` off still means no section.

Both decisions are pure and tested on their own, **plus** a render-path test each, because the pure tests pass whether or not the renderer calls them. [`UX.md` → Never block a keystroke](../../UX.md#2-never-block-a-keystroke) owns the general rule for the second one: work landing after the first paint shows its own placeholder in its own section.

### Toasts size to their message

`view/toasts.rs` cards are bottom-right, newest on top, and **grow vertically** up to `MAX_BODY_LINES` (4) body rows.

Three contracts:

- **The card height is derived, not constant.** The stack walk tracks the bottom edge and subtracts each card's own height, because a fixed `TOAST_HEIGHT` is what made a long message unrenderable in the first place ([#435](https://github.com/outlmd/outl/issues/435)).
  A one-row card inside 50 cells cut `reconcile failed: {e}` at the border with no ellipsis, so the path or errno — the only part worth reading — was the part dropped.
- **`wrap_message` is word-based with a hard-break fallback**, since the errors this channel carries are mostly paths with no spaces to break on.
  It is pure and tested on its own, and a render-path test (`a_long_error_reaches_the_screen_instead_of_stopping_at_the_border`) pins that `render_toasts` actually calls it: the pure tests pass either way, so dropping the call would otherwise go unnoticed.
  That test asserts on the message's **tail**, because a 50-cell card already showed the first ~45 columns.
- **`overlays::truncate` is not reused for the elided row.** It answers "is this longer than `max`"; the question here is "was anything dropped", and a row landing exactly on `width` still has to carry the `…` or a clipped error reads as a complete one.

The icon sits on the first row and continuations indent to the text column, so a wrapped error reads as one message rather than four.

## Workspace search reads the index

`refresh_search` (`actions/overlay.rs`) filters `App::index`, which `spawn_index_rebuild` builds once over the whole workspace on a worker thread.

It used to walk `pages/` and `journals/`, read every `.md` and re-parse it **per keystroke**, on the event loop ([#449](https://github.com/outlmd/outl/issues/449)).

Three contracts:

- **`BlockIndex::search_text` is deliberately not the source of this box.** The `((` autocomplete does use it (`search_block_text`: every word, any order, case-insensitive), but `/search` fuzzy-matches, so reusing it would have traded match quality for the speed. `iter_blocks` is the same data with `crate::fuzzy::FuzzyQuery` kept on top.
  `/search` and the `[[`, `#` and `@` pickers use `FuzzyQuery`, which scores each word separately and ranks a whole-query match above reordered words, so words may come in any order.
- **`iter_blocks` is explicitly unordered**, so the sort settles ties on `md_path` then `block_path`. Without that the hit list reshuffles between index rebuilds; pinned by `the_hit_order_is_stable_across_rebuilds`.
- **`SearchHit` carries `block_path`, not a flat index**, and `jump_to_search_hit` (`actions/nav/search.rs`) resolves it with `index_for_path` *after* `load_current`, then lands through `reveal_row` so a folded hit is shown. A flat preorder index cannot come from the block index, and it goes stale when the page changed between the search and the jump.

`the_search_reads_the_index_not_the_filesystem` deletes `pages/` after indexing: a filesystem-backed search returns nothing from there, so the test fails if the source regresses.

**Not a bug, and worth not re-filing**: `max_depth(1)` in `WorkspaceIndex::build` is correct. `slugify` folds `/` away, so `[[os/linux]]` is `pages/os-linux.md` — the namespace is a slug convention and `pages/` is flat. Measured: zero subdirectories under `pages/` on a 2,874-page workspace.

## Reuse across UI surfaces (Tauri, mobile)

The TUI is **the first UI surface**, not the only one.
Every piece of logic that's not strictly about ratatui rendering lives in `outl-md` (or `outl-core`) so Tauri and the mobile apps can consume it later:

| Layer | Owns |
|-------|------|
| `outl-core` | Op log, CRDT, storage, workspace |
| `outl-md` | Parse/render, sidecar, matching, reconcile, **inline tokens (`InlineTok`, `RefTarget`)**, **slugify** |
| `outl-actions` | UI-agnostic workspace operations (edit, indent, move, toggle TODO, page model, backlinks). **TUI now imports from here** — `cycle_todo`, `split_todo`, and `TodoState` live in `outl-actions`, and so does the whole date slash-command **catalog** (`outl_actions::insert`: the names, the aliases, the descriptions and the text each one produces), on top of the math it already owned. `commands/builtins/dates.rs` keeps only the Insert-mode wiring — one `InsertTextCommand` over the catalog, registered once per entry. |
| `outl-tui` | Terminal-specific: ratatui mapping, key handling, raw-mode lifecycle |
| `outl-mobile` (shipping today) | Tauri 2 + Solid: consumes `InlineTok` / `RefTarget` from `outl-md` and renders to JSX. Shares every workspace operation with the TUI via `outl-actions`. |
| `outl-desktop` (shipping today) | Tauri 2 + Solid for macOS / Linux / Windows. Shares the entire `outl-actions` surface plus the `@outl/shared` TS lib (DTOs, `MarkdownInline`, paste / autocomplete helpers, command wrappers) with mobile. Adds OS-standard shortcuts, `outl-exec` code-block execution, and a cross-platform FS watcher (`notify`) that emits `peer-ops-changed` so the frontend reloads automatically when a peer's `ops-*.jsonl` arrives. |

Pattern when adding a new feature:

1. **Grep first.**
   Before writing a helper here, `rg "fn <name>"` / `rg "struct <Name>"` across `crates/outl-core`, `crates/outl-md`, `crates/outl-actions`.
   The thing you're about to write probably exists upstream — wrap it instead of cloning the logic.
2. If it's data or pure logic → put in `outl-md` (or `outl-core`).
3. If it's a workspace mutation two clients would call the same way → put it in `outl-actions`.
4. If it's how it's drawn on a terminal → put in `outl-tui`.
5. Never write a function in `outl-tui` that a Tauri/mobile client would also need byte-for-byte.
   Extract upstream first.

**Concrete example:** `EditBuffer::move_up` / `move_down` (cursor nav across `\n` inside a multi-line block) are TUI-specific primitives,
but the `(line, col) ↔ char_idx` math underneath isn't — it's shared with how the renderer maps a cursor onto a [`outl_md::view::BlockRow`].
Both directions live in `outl_md::view::{char_to_line_col, line_col_to_char}` and the `EditBuffer` methods are thin wrappers.
**Don't** add a `line_start_and_column` helper here; extract the inverse to `outl-md` if it's missing and wrap from here.

## The capture inbox, drained once at launch

`actions/lifecycle/capture.rs` lands whatever `outl capture` left in `<root>/.outl/captures/` (RFC 0363), called from `runtime/event_loop.rs` right after `App::new`.

Four things about the placement, each of which was the alternative:

- **Why the TUI drains at all.**
  `outl capture` is a terminal command, so this is the client most likely to be open when it runs.
  Not draining would make the command's promise false exactly where it is most used.
- **After `App::new`, not before.**
  The drain writes ops, so it must use the app's own `HlcGenerator`.
  A second generator on the same actor mints identical `(time, counter, actor)` triples, which is op identity — `Workspace::apply`'s dedup then silently drops one.
- **Through `commit_page`, not a hand-written projection.**
  Each page is projected and announced before `drain_captures` deletes the file.
  The TUI loads a view by parsing its `.md`, so without that the landed blocks are invisible until something else writes the page.
  `CaptureCommit` is the `CommitHooks` impl; the backlink rebuild is a flag because it needs `&mut App` and so runs after the loop.
- **An unreadable file is reported, not skipped silently.**
  The early return needs `unreadable == 0` too: `waiting.is_empty()` alone is also true when *every* file in the inbox is broken.
  That is the one case where silence means the captures never appear at all.
  `unreadable_notice` names the folder rather than pointing at `outl doctor`, which has no inbox check.

Launch only: nothing here watches the folder, so a capture made while the TUI is up waits for the next start.
Recorded as `Partial` on the TUI column of `Capability::CaptureOutsideTheApp`.
The tests at the bottom of that file cover all three: the capture lands *and* its `.md` is written, an all-unreadable inbox still reports, an empty one says nothing.

## A page that stopped syncing

Every page open runs `outl_actions::reproject_stale_md` from
`load_current_no_autorun`, which does two jobs with one call:

- **refreshes the `.md` from the tree** when a peer's ops outran the
  projection. The TUI did not do this, so a synced-in block sat in the op
  log while the page kept rendering the projection from before it arrived
  (issue #166, fixed in the GUI clients only);
- **classifies the refusal** that can come back instead. Root
  `CLAUDE.md` invariant 8 forbids overwriting a `.md` holding content
  that exists in no op, and that refusal freezes the page in *both*
  directions until `outl reconcile --ahead-of-log` runs.

The split between "the user must hear this" and "retry later" is
`outl_actions::ProjectionRefusal`, not a `match` here — the Tauri
backend asks the same question on its own open path and the two must not
reach different verdicts.

Four contracts, each of which was the alternative:

- **The notice is persistent, for the page on screen.** `App::md_ahead_of_log`
  drives a banner above the outline (`view/ahead_of_log_banner.rs`), not a
  status-line message and not a toast. Nothing clears this condition on its
  own, so a message that scrolls away is the same silence with a delay
  ([#292](https://github.com/outlmd/outl/issues/292)).
  **Scope matters, because one surface cannot answer for every page.** This
  banner says "the page you are reading has stopped syncing" and cannot name
  a different one. A write that freezes a page the user is *not* looking at —
  only `trash`'s restore does this today — has no banner to appear on, so it
  toasts instead (`actions/trash/mod.rs`). That is not a second opinion about
  where the notice belongs; it is the same rule applied where the banner does
  not reach.
- **It survives focus mode.** `z f` drops the header, the sidebar, the
  status bar and the parse-warning banner, because those are chrome.
  This is not: wanting a distraction-free outline is not consent to be
  told nothing about a page that is saving nowhere else.
- **Every word comes from `outl_actions::refusal::ahead_of_log_notice`.**
  A sentence written here would be the third copy of one the desktop and
  mobile already share.
- **The page still opens.** The guard withheld a *write*; the `.md` on
  disk is readable, so the outline shows exactly what is on disk.
  Turning the refusal into an error would trade a stale page for no page
  at all, on the hottest path in the client.

A retryable failure (I/O, permissions, an unreadable sidecar) is a
`tracing::warn!` and nothing else. The next open or the orphan scanner
picks it up, and nagging about it trains the user past the banner that
matters.

## The terminal comes up before the workspace

`runtime/boot.rs` owns the two frames before there is a workspace, and the reordering that put them first.

The open used to happen **before** the alternate screen, so everything it cost was spent against the user's shell prompt: 190-270 ms warm, and the whole of a cold replay on a large graph, with nothing on screen to distinguish "replaying a 700k-op log" from "hung".
Now: raw mode, the alternate screen, a skeleton frame naming the workspace, then `open_workspace`.

Three consequences:

- **A failed open happens inside the alternate screen**, so `restore_terminal` runs on that path too. Returning `?` straight out hands the user a shell in raw mode with no prompt.
- **The skeleton's theme comes from the global config alone**, because the per-workspace `[theme] preset` lives in the file `open_workspace` reads. A workspace that overrides the preset shows the global palette for that one frame.
- **`supports_keyboard_enhancement()` moved after the first frame.** It costs **2.4 s** on a terminal that does not answer, and it cannot move to a thread, because it reads stdin: a thread doing that races the event loop for the user's keystrokes, and losing that race swallows input. Those 2.4 s are still input-dead wherever they happen; closing that needs a way to skip the query outright, which is a config key and a decision about its default.

The boot reports its phases through `outl_core::boot_timing`, same line the GUI clients produce.
Budgets and the rest of the launch sequence: [`docs/boot-performance.md`](../../docs/boot-performance.md).

## Persistence model

Editing is **AST-first**: edits mutate an in-memory `ParsedPage`.
On commit boundaries (Esc, Enter, dd, Tab/Shift-Tab, structural ops), the TUI persists in two decoupled steps:

1. **Mark dirty + repaint (`App::save`).**
   The commit boundary only records that the AST diverged from disk (`App::dirty_since`) and lets the next frame paint the result — no disk I/O.
   This is what makes a burst of edits (`Esc o … Esc o …`) feel instant: the user never waits on a per-commit fsync.
2. **Drain (`App::flush_pending_save` → `App::persist`).**
   The heavy work runs when it won't stall input:
   - renders the AST back to `.md` via `outl_md::render`,
   - writes the `.md` file,
   - calls `outl_md::reconcile_md` (matching → diff → applies ops to the workspace → updates the sidecar).

The event loop drains the moment it goes idle (no keystroke waiting in the terminal buffer).
`runtime::MAX_SAVE_DEFER` (600 ms) forces a flush even mid-burst so an unsaved edit can't linger longer than that, bounding crash loss.

**Every path that reads persisted state flushes first**, so a reader never sees a stale `.md` / op log.
Those paths are navigation (`load_current_no_autorun`), peer reload (`reload_workspace_from_disk`), quit (`Ctrl+C`, `q q`, overlay-driven exit), explicit `Ctrl+S`, `call:` re-run (`commit_insert`), and code-block exec (`run_current_block`).
**If you add an action that reads the workspace or `.md` after an edit, call `flush_pending_save()` first** — otherwise it acts on pre-edit state.
Regression tests for the invariant live at the bottom of `actions/lifecycle/persistence.rs`.

This means concurrent `outl serve` is OK — both go through the same reconcile path; the sidecar `last_synced_hash` short-circuits no-ops.

### Automatic backups

`runtime::run_with_theme_override` sets a `BackupRoot` to the workspace root and calls `outl_actions::backup::spawn_auto_pass(root, cfg.backup.enabled, cfg.backup.interval_minutes)` once at startup.
The GUI clients run the same pass.
It is a detached background thread on purpose: a snapshot walks the whole workspace and forks `git`, which on a large graph is seconds, so it must never sit on the event loop, a commit boundary, or the quit path.
Don't "improve" this by hanging it off the idle tick or `flush_pending_save` — the interval floor is read back out of the git history, so a session that ends before a snapshot simply gets one on the next launch.
Policy + the "which client snapshots" table live in [`docs/client-sync.md` → Automatic backups](../../docs/client-sync.md#automatic-backups).

## The commit pipeline this crate does not use yet

`outl_actions::commit_page` owns what happens around a page mutation: pre-mutation undo snapshot, the mutation, backlink-index invalidation, the peer announce, then the `.md` + sidecar projection.
It takes `&mut Workspace`, so this crate *can* call it.

**One path here already does**: the capture drain (`actions/lifecycle/capture.rs`), whose `CaptureCommit` is this crate's first `CommitHooks` impl.
It is the model for the rest.

**A second does**: every mutation reachable from the backlinks panel, through `App::commit_backlink_mutation` (`actions/block/backlink_commit.rs`).
That is the one place a cross-page mutation is committed — the text edit, `Ctrl+T`, `g D`, and the seven structural chords, each one op keyed on the citing block's `NodeId`.
Its `BacklinkCommit` is `CaptureCommit`'s shape with owned fields,
plus the `WorkspaceIndex` patch `save_page_with` owes — `/` search, the `((` autocomplete and `((blk-X))` resolution all read that index and **navigation does not rebuild it**, so skipping the patch went stale for the rest of the session.
The branches in `actions/block/structural.rs` own two things the helper does not: landing an in-flight Insert buffer (it drains the AST save queue and knows nothing about a buffer), and asking whether the op has anywhere to go.

`actions/block/backlink_edit.rs` is **gone**, and with it the last `.md`-first cross-page write in the panel: it rendered the source page's whole `.md` and let `reconcile_md` infer which ops that implied, against root invariant 1.
One cross-page writer is left on `save_page_with`, and it is about **embeds**, not backlinks: `cycle_embed_source_status` / `mark_embed_source_done` in `actions/block/metadata.rs`.
That is **scope, not a blocker** — `WorkspaceIndex::resolve_block_ref` returns a `BlockEntry` carrying `id: NodeId` and `source_slug`, both keys a commit needs, and the current code destructures the path pair and discards `entry.id`.
What a migration owes is the half the backlink path has no equivalent for: the auto-run re-run and the same-page reload those two do after the write.

**`Focus::Backlink { idx, node: Option<NodeId> }` is the cursor: the row, and which block of it.**
`node` is `None` on the citing block and `Some(id)` on one of its descendants.
It is an id, not a DFS path: a path into a subtree goes stale the moment a sibling above it is created or deleted, and the descendants never ride the cloned list at all.
They come from `App::backlink_subtree` (`actions/nav/backlink_nodes.rs`), which reads the `Arc` the from-disk `BacklinkIndex` holds in its side table, so the `Backlink` the panel clones still has `source_block.children` empty.
(The old `sub_path` was a DFS path into that same field and was dead code for months: both builders shipped it shallow, so `j` never descended. `backlink_target.rs` still pins that the *list* is shallow, structurally, against the workspace tree rather than the index it tests.)
`j` / `k` walk the **stops** of a row: the citing block, then its descendants depth-first, then the next row.
A block that cites the page and sits under another citing block is drawn twice and has two stops; `idx` bounds and `count_for_page` stay one per citing block.
`idx` is positional, so a stale one reads as "nothing focused" rather than as a different row (`actions/block/backlink_target.rs`).

**`o` / `O` land where the panel draws the new block, and Insert opens there.**
Where it lands is `outl_actions::create_from_backlink_row`'s answer, shared with both GUIs, never this crate's: `o` on the **citing** block makes its **first child** (the row drawn directly under it), and on a **descendant** both chords make the sibling, which is inside the drawn subtree already.
`create_beside_a_backlink` hands it the row depth (`App::focused_backlink_row_depth`, read before the in-flight commit re-clamps the cursor).
`o` used to make a sibling of the citing block, which cites nothing and so had no row: the user got an empty block on a page they were not reading and a sentence telling them to go there.
Everything done in a backlink has to be doable from the backlink.
After the commit's refetch the new block is a stop of its row (`backlink_focus_of`), so the cursor moves onto it and Insert opens in the panel.
**The panel wins over the outline**, also on a self-citing page whose outline holds the same block: the user pressed `o` in the panel and keeps typing there.
**`O` on the citing block is the one gesture no row draws**, because there is nothing above a reference inside its own subtree.
On a self-citing page the commit's reload has put the sibling in `App.page`, so `outline_row_of` finds it, `Focus` goes back to `Outline` and Insert opens on it.
Anywhere else the block is created, Insert is not entered, and the status line names the page plus the limit (`not editable from the panel`).
Entering Insert anyway is what the `.md`-first route did, and it put the caret back on the **citing** block, so the next keystroke edited text the user had not aimed at.
`Enter` *from Insert* goes through the same function: on a citing block it commits the buffer and reopens Insert on the new first child.
It does not split the text at the caret on a cross-page row; that needs `outl_actions::split_block` on this path, which is a feature rather than a fix.
The panel ignores folds, but `create_from_backlink_row` unfolds a folded citing block anyway, because the GUIs honour the fold on a backlink row.
Net: `opening_a_block_from_the_backlinks_panel_enters_insert_on_its_first_child`, `opening_a_block_from_the_backlinks_panel_still_creates_it_on_the_source_page`,
`opening_a_block_on_a_self_citing_page_stays_in_the_panel`, `opening_a_block_above_on_a_self_citing_page_lands_the_caret_in_it`, `opening_a_block_above_a_backlink_row_does_not_enter_insert`,
and in `backlink_children_tests.rs` the first-child, leaf, `Enter` and `O` cases.

**A refusal in this panel is `outl_actions::refusal`'s sentence, never one written here.**
`stale_backlink_block_unchanged_refusal` is the half that fits a chord — nothing was typed, so nothing was lost —
and `commit_backlink_mutation` uses it for the one `ActionError` reachable from an ordinary state (`NotInTree`, which `ensure_live` returns for gone *and* trashed, on a row the from-disk index kept after a peer's delete).
`ActionError`'s own `Display` names a `NodeId` there, and no outl surface shows a user a block id.
`enter_insert_backlink` refuses in the same words **before** the edit starts,
and its gate asks `is_trashed` as well as `block_text`: the text survives a delete inside the Yrs doc, so `block_text` alone let the user type into a trashed block and lose it at `Esc`.
That entry gate plus `pending_reload` is why the commit arm can use the chord half for every reachable case; the "your text could not be saved" half belongs to a surface with no entry gate (the desktop's strict edit).

**A row whose block is not live is refused *before* the mutation too**, through `App::backlink_block_can_take_the_write`.
`outl_actions::block::moves` guards with `ensure_in_tree`, not `ensure_live`, and says why: `trash::restore` is a move out of the trash.
So the four structural chords had no backend gate, and this crate's boundary predicates ask about *position* — a trashed node's parent is `TRASH_ROOT`, whose children are every deletion in the workspace.
`Tab` re-parented a peer-deleted block under an unrelated deletion, out of `trash::list`'s reach.
`d d` reported success and cleared `redo`, `Alt`+arrows swapped two deletions, `Shift+Tab` put a ULID on the status line.
`outl_actions::is_live` is the one owner of the question, and both gates ask it — the entry one in `enter_insert_backlink` and this one — alongside `block::ensure_live`, whose `bool` half it is.
This crate used to spell the pair out itself (`contains(..) && !is_trashed(..)`), which made it a third opinion on what "live" means, beside the GUI's and the backend's own.
It sits in the write gate because `commit_insert`'s `SourcePage` arm never goes through `focused_backlink_target_or_report`.
Net: `backlink_commit/liveness_tests.rs`, on the tree and `ws.log().len()`, plus the three cases the gate must leave alone (a trash restore, an outline indent, a live row).

**A source page ahead of its log is refused *before* the mutation for `Ctrl+T` and `g D`, and for nothing else**, through `App::source_page_can_take_the_write`.
The criterion is **whether the op's result is computed from the block's logged text** — not whether it is "structural" — and it is `outl_actions::CrossPageWrite`'s, shared with the GUI clients because a drift there means one client refusing an operation the other performs.
`actions/block/backlink_gesture.rs` holds this client's half of it: the exhaustive mapping from a gesture onto one of the three shapes, nothing more.
`toggle_todo` / `mark_done` read `block_text`, move a marker and write the result back, while the row the chord was aimed at was rendered from the `.md`.
So on a frozen page they compute an op from text the user never saw, the projection is then withheld, and the row comes back unchanged while the state walks on invisibly.
A structural op names a node and converges through the log whatever the local `.md` says.
**The text edit does not ask, and that is the difference from the GUI clients**: `enter_insert_backlink` seeds the buffer from `workspace.block_text` — the op log — so here the logged text *is* what the user edited.
The desktop and mobile seed theirs from `link.source_block`, built from the `.md`, which is why `outl_tauri_shared::commands::backlink_edit::edit_backlink_block` does ask.
Gating the text edit here cost the only unrecoverable thing in the feature.
`commit_insert` consumes the Insert buffer on its first line, so the refusal dropped the keystrokes and reported a *file* condition (`run outl reconcile`) that named none of it.
The gate asks `outl_actions::reproject_stale_md`, the same call every open path makes; that method's doc owns why, and the three states it must *not* refuse.
`report_backlink_projection_failure` keeps the other half: a projection refused *after* a mutation this path did authorise, plus the `Retryable` class.
Net: `backlink_commit/ahead_of_log_tests.rs`, asserting on `ws.log().len()` and the block's text rather than on the message — including that the text edit **lands**, because the test it replaced asserted the loss as the contract.

**The cursor is re-clamped at the end of every cross-page commit**, not inside the self-citing reload.
`clamp_backlink_focus` pulls an out-of-range `idx` back into the list and drops to `Focus::Outline` when the list is empty, and it has to run on the path with **no** reload:
a `d d` on the only backlink of an off-screen page empties the panel, and `Focus::Backlink` over zero rows has no keyboard way out (`j` / `k` both decline a stale `idx` by design, and every chord declines it too).
Net: `a_cross_page_delete_that_empties_the_panel_returns_the_cursor_to_the_outline`, `an_edit_that_drops_the_last_self_citation_returns_the_cursor_to_the_outline`.

**A descendant the subtree lost is refused, never re-aimed.**
`backlink_block_of` returns `None` for a `node` the row's stops no longer hold, so `d d` / `Tab` / `Ctrl+T` say the catalog's stale-block sentence instead of resolving to the citing block and acting on the parent's whole subtree.
Falling back to the citing block is `clamp_backlink_focus`'s job, and it now also runs when `poll_backlink_index_updates` swaps an index in.
Both gates (`enter_insert_backlink` and `backlink_block_can_take_the_write`) ask `backlink_row_is_live_on(page, block)`: live **and** still under the row's page, the same verdict as `outl_tauri_shared`'s `row_is_live_on`, because `commit_page` scopes the undo snapshot and the projection to that page.
Net: `actions/block/backlink_stale_tests.rs`.

**The panel's lines are memoised** (`view/backlinks/memo.rs`), because every keystroke redraws and a hub page's panel is ~850 rows plus ~3.5k subtree nodes (invariant 15).
The key is a hash of what the renderer reads from the rows, the focused row's mode (the live buffer only while it is edited in the panel), width, sort direction and `App::bump_render_epoch`.
**A writer of `App::index` or `App::theme` must bump the epoch** (page patches go through `patch_index_page`); a stale ref chip is what a missed one looks like.
A key change rebuilds the whole panel, so `j`/`k` and typing inside a row cost what they did; typing in the outline above no longer builds anything.
`view::window::visible_window` copies only the on-screen rows out of the memo.
Net: `actions/block/backlink_panel_memo_tests.rs` (equivalence with the full render, `PanelMemo::builds` for "builds nothing", and a miss per key input).

**One `Tab` mid-edit records two undo entries**, where the `.md`-first route recorded one: the in-flight `commit_insert` snapshots, then the reparent commit snapshots again.
Both belong to the source page and `top_applies_here` still gates them, so this is finer granularity rather than a leak — written down because it is a behaviour change and `u` now takes two presses to get back past a `Tab` typed into.

The editing path for the page on screen does not, yet.
`save_page_with` in `actions/lifecycle/persistence.rs` writes the same sequence by hand.
`render` → `write_atomic` → `reconcile_md` → `index.patch_page` → `spawn_backlink_index_rebuild` → `announce_local_ops`.
It does that because this crate mutates an in-memory AST and derives ops from the rendered markdown — the inverted direction [issue 263](https://github.com/outlmd/outl/issues/263) tracks.

**New code here should call `commit_page` rather than extending `save_page_with`.**
Adding a sixth step to the hand-written sequence deepens the divergence the issue exists to close, and the shared pipeline already has the ordering right.

## Truecolor: absent means ANSI

`runtime::preset::supports_truecolor(colorterm, term)` is pure over the two environment variables, and `fallback_for(truecolor)` picks what an **unconfigured** launch gets: the brand preset when 24-bit is available, `theme::default_dark()` when it is not ([#453](https://github.com/outlmd/outl/issues/453)).

Three contracts:

- **Level 4 only.** `--theme`, the per-workspace `[theme] preset` and the global config are explicit user choices and stay untouched. A user who asked for `dracula` on a 256-colour terminal gets `dracula`; second-guessing an explicit request is the bigger surprise, and `docs/theming.md` owns that precedence.
- **Absence reads as "no".** A truecolor terminal that sets neither signal gets the ANSI preset, which renders correctly. The reverse default renders wrong, so the asymmetry is deliberate.
- **This is not the `auto` mode question.** That one is pinned to dark because a terminal has no reliable way to read the OS appearance setting and probing (OSC 11, `COLORFGBG`) is unreliable under tmux. Truecolor has two widely-set signals, which is why it gets detected instead of declared.

`COLORTERM` / `TERM` are read in `fallback_theme()` and nowhere else in the module, so the decision stays testable without touching the process environment.

## Theme mode: `auto` means dark here

`runtime::preset::resolve_preset_name(&ThemeCfg) -> &str` decides which side of the `[theme] preset` / `preset_dark` pair the global-config fallback resolves to: `Light` → `preset`, `Dark` and `Auto` → `ThemeCfg::dark()`.
A terminal has no API to read the OS appearance setting, and probing (OSC 11, `COLORFGBG`) is unreliable under tmux/screen and several emulators — so `Auto` is hardcoded to the dark side rather than guessed.
This is a declared, permanent gap (RFC 0022), not a TODO; see [`docs/theming.md` → Light / dark pair and `mode`](../../docs/theming.md#light--dark-pair-and-mode).

## The theme catalog is built once and passed down

`runtime::preset::load_catalog()` builds an `outl_theme::Registry` from the built-ins plus every `.toml` in `outl_config::theme_dir()`, and `resolve_theme` takes it as an argument.

Three things about that shape:

- **It is a parameter, not a call inside the resolver.** The directory comes from `XDG_CONFIG_HOME`, which is process-wide, so a resolver that read it itself would make every test in `runtime/preset.rs` depend on the developer's own theme files (root `CLAUDE.md` invariant 9, third question).
- **One catalog per launch**, shared by the skeleton frame and the first real frame. A theme file written while the TUI is up takes effect on the next launch.
- **A broken theme file is a `tracing::warn!` and nothing else here, and that is a recorded gap.** The palette is resolved before `App` exists, so there is no toast and no status line to write into — the skeleton is drawn with whatever `resolve_theme` returns. `outl theme list` names the file on stderr and `outl doctor` warns about it; those are the surfaces that reach the user. If this crate ever grows a boot-notice channel (the one `Loaded::notice()` uses on the first frame), this belongs in it.

Every level of the precedence order resolves against that catalog, so `--theme mine`, a per-workspace `preset = "mine"` and a global one all accept a theme from `~/.config/outl/themes/` exactly as they accept a built-in.

`crates/outl-tui/src/theme.rs::from_palette` is what renders one: it hands `ansi` and `ansi-light` to their hand-built ANSI themes and derives everything else. It is `pub` so `outl theme show` can render a user's theme through the same path.

Only the global-config lookup in `resolve_theme` (`runtime/preset.rs`) goes through this resolver.
The `--theme <preset>` CLI override and the per-workspace `.outl/config.toml` `[theme] preset` both stay a bare preset name with no pair — an explicit preset always overrides the pair, per `docs/theming.md`'s precedence order.
Don't route those two through `resolve_preset_name`.

## Layout

```
src/
├── main.rs              # binary entry (clap + outl_tui::run)
├── lib.rs               # exposes `run` so outl-cli can reuse the TUI
├── app.rs               # thin re-export shim + cross-module tests
├── runtime/             # path → running program: boot, event loop, teardown
│   ├── workspace.rs     # locks, device actor, storage backend, snapshot/LRU policy
│   ├── preset.rs        # which theme preset this launch resolves to
│   ├── event_loop.rs    # poll, draw, drain the coalesced save, route one keystroke
│   ├── terminal.rs      # is stdout a terminal + the panic-time restore hook
│   └── logging.rs       # every dependency's `tracing` output → file, not the canvas
├── state.rs             # plain data: App, Mode, Focus, Overlay, snapshots
├── actions/             # impl App { ... } blocks, one per concern
│   ├── lifecycle.rs     # load / save / external-edit polling / new
│   ├── nav/             # which view is open (path / title / slug)
│   │   ├── open.rs      # everything that *changes* it: journals, refs, pages
│   │   ├── history.rs   # `[` / `]`: days on an unzoomed journal, else back / forward (BracketWalk); history recorded by observing (view, zoom)
│   │   ├── selection.rs # selection block to block, across the backlink zone
│   │   ├── cursor.rs    # the caret inside the selected block's text
│   │   ├── backlinks.rs # backlink index: accessors, background build, sort order
│   │   └── search.rs    # `*` / `#`, `LastSearch`, and `n` / `N` over a page or workspace search
│   ├── block.rs         # Insert mode, create/indent/outdent/delete blocks
│   ├── history.rs       # undo / redo snapshots
│   ├── visual.rs        # Visual mode + range ops
│   ├── yank.rs          # yank register, copy-to-OS-clipboard (arboard + OSC 52)
│   ├── mouse.rs         # mouse capture: click-selects, wheel moves, drag-selects and copies markdown on release
│   ├── paste.rs         # external-clipboard paste (bracketed paste → outl_actions::paste_markdown)
│   ├── exec.rs          # run code block via outl_exec
│   ├── plugins.rs       # outl_plugins::PluginHost wiring (load, slash dispatch, op-hook sweep)
│   ├── properties.rs    # the `g p` property editor (key catalogue completion, `[[` in the value)
│   ├── page_commit.rs   # the tail `/merge` and `/rename` share: projection order, invalidated history, remembered paths, both summaries
│   ├── page_rename/     # `/rename <new name>`: the rename, and the merge offered when the name is taken
│   ├── find/            # find in page (`Ctrl+F`): the bar's state, preview, reveal and highlight query
│   └── overlay.rs       # quick switcher, search, palette, autocomplete
├── input/               # key → action routing (normal/insert/visual/overlay)
│   ├── chord_adapter.rs # crossterm KeyEvent → outl_shortcuts::Chord
│   ├── line_edit.rs     # the one line editor for every overlay query field (caret + readline set)
│   └── plugin_chord.rs  # plugin keybinding dispatch (Normal-only, never shadows native)
├── view.rs              # render_app orchestrator; thin
├── view/
│   ├── inline.rs        # span-level markdown (highlight + pretty)
│   ├── outline.rs       # outline rendering (render_outline, render_block, emit_block_lines)
│   ├── edit_line.rs     # the row being edited (cursor cell, Insert-mode selection) and the Normal-mode cursor box, split out of outline.rs
│   ├── row_chrome.rs    # what a block draws around its text: fold slot, ⚡, the body pad, `key:: value` rows
│   ├── embed.rs         # `!((blk-X))` expansion: the read-only subtree a block draws below itself
│   ├── table.rs         # the pretty reading of a table block: column padding, `│` separators, a drawn rule row
│   ├── wrap.rs          # width-aware word wrap of styled spans (push_wrapped)
│   ├── overlays.rs      # every modal popup
│   ├── find.rs          # the find-in-page bar
│   ├── find_highlight.rs # marks find matches on an already-styled row
│   ├── properties.rs    # the `g p` property editor popup
│   ├── ahead_of_log_banner.rs # red banner above the outline when the open page has stopped syncing (invariant 8); the one banner focus mode keeps
│   ├── warnings_banner.rs # yellow banner above the outline when the current page has ParseWarnings
│   ├── backlinks.rs     # inline backlinks section (below outline, ─ rule); `push_crumb_trail` draws the ancestor breadcrumb as markdown (wrapped onto as many rows as it needs), dim on the Line so prose inherits it and a ref keeps its hue
│   └── namespace.rs     # nested-pages section (below backlinks, ─ rule); read-only, no cursor
├── pending_page_action.rs # the page action awaiting its `y`: delete, merge, rename collision
├── outline_ops.rs       # one-line re-export shim — helpers moved to outl_md::outline_ops so the mobile client can share them
├── edit_buffer/         # cursor + chars; isolated, well-tested
│   ├── mod.rs           # EditBuffer: chars, cursor, anchor; movement and edit ops
│   ├── readline.rs      # word motions and line-local kills (Ctrl+W / Ctrl+U / Ctrl+K)
│   └── selection.rs     # in-block selection: extend_*, collapse, wrap_selection, replace_selection, delete_selection, split_selection
├── editor.rs            # placeholder for block-level editor widgets (not yet built)
└── ui/                  # legacy placeholders; logic lives in view/
```

## Dependencies

- `ratatui` + `crossterm` (UI).
- `outl-core`, `outl-md` (workspace, parse/render/reconcile).
- `outl-ws` (workspace layout + the device-actor protocol).
  `runtime::open_workspace` calls `outl_ws::layout::read_or_init_config` and `outl_ws::actor::resolve_device_actor` instead of parsing `.outl/config.toml` by hand.
  The hand-rolled version drifted from the CLI's schema: it seeded a config with `actor_id` but no `created_at`, which `outl-ws` then refused to deserialize.
  It also read the write actor straight out of the workspace, which is silent op loss on any transport that replicates `.outl/` (see `outl-core/CLAUDE.md` → "Actor id is device-local").
  Only the optional per-workspace `[theme]` is still read off the raw TOML, since `outl_ws::layout::Config` models `[workspace]` alone.
- `arboard` (OS clipboard for `y r` / `/refer` / `/refer-embed` and for yank-to-clipboard; degrades to status-line-only on headless).
- `base64` (encodes the OSC 52 escape sequence that writes to the clipboard in SSH / tmux / Crostini environments where `arboard` has no display server).
- `outl-plugins` (JS plugin runtime — `PluginHost`, `load_installed`; default `js`/Boa feature on).
- `walkdir`, `toml`, `ulid`, `chrono`, `anyhow`.

## Plugins

How the TUI hosts plugins — chord dispatch, slash commands, op hooks, text transformers:
[`docs/plugins.md`](../../docs/plugins.md) → "TUI plugin surface".

**Bootstrap and timers** run from the event loop, not a plugin thread: `App` owns `Workspace` by value, so a thread would be a rewrite of that ownership ([RFC 0753](../../docs/rfcs/0753-plugin-timers-and-bootstrap.md)).
`actions/plugin_timers.rs` has `run_plugin_bootstrap` and `run_due_plugin_timers(now)`, called after each draw.
Neither runs in Insert mode, and neither consumes its tick there.
A failing background command toasts once, on the transition into failing.
A slow command stalls the UI up to the plugin's `timeoutMs`.
Guarded by `bootstrap_runs_once`, `timer_runs_when_due`, `timer_waits_while_in_insert_mode`, `failing_timer_toasts_once`.

## Peer sync coordination

The TUI is a peer in a multi-device workspace.
Two threads' worth of sync logic live here on top of `outl_actions::SyncEngine`:

| Thread / path | Responsibility |
|---------------|----------------|
| `wire_sync_transport` (startup, before the poller) | Asks `outl_sync_iroh::build_transport` for this device's iroh endpoint and stores the result in `App::sync_transport`. Every decision lives there — `[sync] transport` (iroh is the **default**), the identity (`~/.outl/identity.key`) + per-workspace peer store, the relay, and the **device endpoint lease**: a device binds one endpoint at a time, so a co-resident desktop / `outl mcp serve` that started first keeps it and the TUI stays on the poller (status line says so). All three non-`Ready` outcomes leave `sync_transport` as `None`; the filesystem poller covers detection either way, and startup never aborts. |
| `spawn_jsonl_poller` (startup) | Runs **both** change-detection backends, not one or the other. `outl_actions::FileSyncTransport.start(...)` always runs (polls peer `ops-<actor>.jsonl` every ~2 s, own file filtered out, signals on growth); when `App::sync_transport` is set (iroh) `transport.start(...)` runs too (QUIC → local `ops/` → signal). They cover different paths and neither subsumes the other: iroh signals only on its OWN wire receipts, the poller signals on ANY disk write — including ops a **co-resident** process (a desktop / MCP / CLI sharing this workspace's `ops/`) wrote. That co-resident case is load-bearing: the desktop and the TUI share `~/.outl/identity.key` (one node id per device), so the relay routes a mobile peer's inbound to whichever endpoint holds the route (usually the desktop); the desktop writes the received ops to the shared `ops/`, but the TUI's iroh transport never saw them on the wire, so without the always-on poller the TUI stayed blind to them (the "TUI ↔ mobile doesn't sync" bug). Reopen is idempotent, so the occasional overlap of both signals just reconfirms convergence. |
| `save` / `save_page_with` post-commit | After the local edit lands in the op log, calls `transport.announce_local_ops(slug, hlc)` when a transport is set. **Both** commit paths announce: `save` (the hot path — current page) and `save_page_with` (cross-page backlink edits / Insert into a source page), so a backlink edit wakes peers too instead of only converging on the catch-up re-sync. No-op for `FileSyncTransport`; `IrohSyncTransport` gossips the new HLC so peers pull over QUIC. |
| `poll_jsonl_updates` (main loop, per tick) | Drains the signal. **In Insert mode**, sets `pending_reload = true` and returns — the in-flight `ParsedPage` would be clobbered by a reload mid-edit. Outside Insert, calls `engine.reload_workspace()` and `engine.reproject_page()` (via `reload_workspace_from_disk`). `reproject_page` is guarded (invariant 8) and can refuse when the focused page's `.md` holds content the merge never saw; the workspace still swaps in either way — a refusal is this one page's problem, not the reload's — and `reload_workspace_from_disk` toasts it (`ToastKind::Warning`) rather than swallowing it. |
| `commit_insert` | After the user's edit lands in the op log, drains `pending_reload` and runs the deferred reload. The CRDT merges peer ops with the freshly-committed local edit. |
| `spawn_orphan_md_scanner` (worker thread, 10s tick) | Calls `engine.scan_for_orphans()` to find `.md` files whose sidecar is missing or stale (Roam import, peer-shipped projection without sidecar, vim edits). Signals the main loop, which runs `outl_md::reconcile::reconcile_md` on each path (also deferred during Insert mode). |

The two filters that make this safe:

- `snapshot_peers` (not `snapshot`) — never react to your own jsonl growing, or every save closes a reload-race loop.
- `pending_reload` flag — never swap the workspace while an Insert buffer has unsaved keystrokes; the unsaved buffer is not in any op log yet and the CRDT can't help with state it doesn't know about.

Mobile shares the same `SyncEngine` but does not need the `pending_reload` flag: every mutation is one atomic Tauri command, so there's no multi-keystroke window.
Different policy, same engine.

## Crash reporting

`main.rs` starts the reporter before anything else and holds the guard for the
process: `outl_telemetry::init("tui", outl_config::telemetry_enabled())`
([RFC 0377](../../docs/rfcs/0377-crash-reporting.md)).

Three things a change here has to keep:

- **`init` lives in the binary, never in `run()`.** The `outl` binary calls
  `outl_tui::run` after starting its own reporter, so initialising inside the
  library would mean two `sentry::init` calls in one process on that path.
- **`telemetry_enabled()`, not `load().telemetry.enabled`.** The flag defaults
  to on, and `load` answers from defaults for a file it could not parse, so
  the field read turns an unreadable `config.toml` into consent the user never
  gave.
- **The guard is bound to a named variable.** `let _ =` drops it on that line,
  which compiles, runs, and reports nothing.

This crate has **no** opt-out surface, and that is recorded rather than
implied: `outl_shortcuts::capability_support` declares
`CrashReportingOptOut` as `Missing` here (the nudge names `outl telemetry
off`) and `CrashReportingDisclosure` as `Missing` too, because a terminal's
first-run output is a contract with whatever reads the pipe. The `sentry`
feature in this crate's `Cargo.toml` is what links the SDK, and no release job
builds this binary — see the comment there.

## What this crate does NOT do

- ❌ Mutate the op log directly — every change goes through `outl_md::reconcile_md`, which routes ops through `Workspace`.
- ❌ Parse markdown by hand — use `outl-md`.
- ❌ Re-implement workspace operations that another client needs — put them in `outl-actions` first.
- ❌ Render outside the AST — the AST is the source of truth between the TUI and disk.

## Things to be careful about

- **Cursor accounting**: `EditBuffer.cursor` is a char index, not a byte offset.
  When converting to ratatui spans for rendering, use `byte_index_for_char` to slice the string correctly.
  Skipping this step crashes on multi-byte UTF-8.
- **Empty page**: `save()` always re-adds a single empty bullet when the page would otherwise be empty, so the cursor never has nowhere to go.
- **Chord state**: `d` / `g` / `y` / `z` / `q` arm `pending_chord` for one follow-up key.
  A second key that completes no chord arm is swallowed and the status hint clears ([#433](https://github.com/outlmd/outl/issues/433)); do not fall through to the bare-key `match`.
  A timeout or nudge on a miss is [#436](https://github.com/outlmd/outl/issues/436), not this path.

## When you're done

1. `cargo fmt`
2. `cargo clippy -p outl-tui --all-targets -- -D warnings`
3. `cargo test -p outl-tui` (lib + bin + e2e tests)
4. **`RUSTDOCFLAGS="-D warnings" cargo doc -p outl-tui --no-deps`** — CI runs this and it catches things `clippy` won't.
   Most common bite: ``[`SomeType`]`` in a `//!` module doc where the type is `pub(crate)` triggers `rustdoc::private_intra_doc_links`.
   Drop the brackets, keep the backticks: `` `SomeType` ``.
5. Manual smoke in a real terminal: `outl init /tmp/x && outl --path /tmp/x`

### Journal crossing

Only Normal-mode plain `j` / `k` / arrows cross a day edge (`move_selection`); Insert, Visual, zoom, the wheel and delete side effects call `move_selection_in_page`.
Crossing into a newer day runs `step_forward` until it stops, so it lands on the true last row (linked references included) and `k` and `j` are inverses.

### Block references (`g b`)

A block cited by `((blk-...))` or `!((blk-...))` ends its line with a dim ` N` (`view/row_chrome.rs::ref_count_span`), and `g b` opens `Overlay::BlockRefs` (`actions/block_refs.rs`, drawn by `view/block_refs.rs`).
**The number is `outl_actions::block_ref_counts`, never a count of `block_refs_to` here**: the index holds one edge per occurrence, and the rule (distinct citing blocks) has one owner.
The span is `None` while `has_pending_index()`, so a rebuild never blocks a frame and a half-built index never shows a wrong number.
The jump builds a `SearchHit` and goes through `jump_to_search_hit`, so folds and path resolution are the search overlay's.

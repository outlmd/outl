# Backlinks on every client

**In short:** every page lists the blocks that cite it under "Linked from".
You can read them, flip the order, and edit a cited block where it sits, on all three clients.
On the desktop, step by step: [Using outl on the desktop](desktop.md#backlinks).

What the "Linked from" panel is on each client: a place you can work, in what order, with what breadcrumb, plus the nested-pages section that rides the same reply and the index that makes it cheap.

Moved out of [`docs/clients.md`](clients.md), which had grown to the point where no edit to it was cheap.
That page keeps the cross-client architecture: the stack, who owns which fact, the locks an open takes, and the two conditions every client has to surface.

## Editing a backlink where it is cited

A backlink row shows a block that lives on **another** page.
It used to be a destination: you acted on it by leaving, and the page that assembled the references was gone.
It is a place you can work now, on every client.

A row is the citing block **and its children**: the panel draws the direct children of every citing block, capped at four levels (the same cap an embed uses).
The GUI clients honour the fold the source page keeps: a folded citing block shows its own row and hides its children (see [A fold from a row](#a-row-is-drawn-by-the-outlines-renderer)).
Those children are rows too, on all three clients: you move onto them, edit them and act on them exactly as on the citing block.

Ten operations reach a row, and each lands on the block the row draws, on **its own** page: the text edit, task state, mark done (`g D`), delete, indent, outdent, move up, move down, and create a block below and above.
`o` below a citing block opens a **first child** of it, so the new block is a row you can type in; the rule is in [Creating a block from a row](#creating-a-block-from-a-row).
Mobile's long-press sheet has no mark-done row today (`Action::MarkDone` is `Missing` there in [`client-parity.md`](client-parity.md)), so it offers nine.
`Capability::BacklinkInlineEdit` covers exactly those nine, leaving mark done to the action row that owns it rather than claiming an operation one client has nowhere.
Opening the source page is its own capability, `Capability::BacklinkOpenContext`: the breadcrumb above a row opens the page at the block the trail ends on (see [Backlink breadcrumbs](#backlink-breadcrumbs)), and `Full` on all three clients.
Per-client reach of both is in [`client-parity.md`](client-parity.md), which is generated from `outl_shortcuts::capability_support`.

| Client | Edit in place | Everything else | Open the source page |
|---|---|---|---|
| TUI | `i` / `Enter` on the focused row; `j` / `k` walk the citing block, then its children, then the next citing block | the same Normal-mode chords the outline uses | `g o` on the row (opens at the block above the citing one) |
| Desktop | click the row, or `i` / `Enter` on it; `j` / `k` walk children like any other row | the same chords, consulted on the row first | click the breadcrumb, or `g o` on the row; the group header opens the page without landing anywhere |
| Mobile | tap the row; each child is its own tap and long-press target (44 pt minimum), outside the parent's container | long-press for the same sheet the outline raises, per node | tap the breadcrumb; the card header opens the page without landing anywhere |

Four rules hold across all three, and each was the alternative:

- **A mutation is an `Op` on a `NodeId`, never a `.md` the client rewrote.**
  The TUI used to render the source page's whole `.md`, write it, and let `reconcile_md` infer which ops that implied.
  Under concurrency that is not the same operation: it depends on `outl-md`'s matching heuristics to decide which block the new text belongs to, where an op *names* the block.
  Root [`CLAUDE.md`](../CLAUDE.md#critical-invariants-never-violate) invariant 1 says the op log is the source of truth, so all three clients now reach `outl-actions` by id, through `outl_actions::commit_page`.
- **A cross-page write refuses rather than re-targets — all ten of them, not just the text edit.**
  A backlink's `block_id` can be a transient `NodeId` — the index is built from the `.md` on disk, and a page whose sidecar is absent or misaligned mints one per uncovered block — so the id may name no node in the tree.
  The ordinary `block.rs` commands tolerate that, because they act on the page you are reading: `edit_block` and `create_block` append at the page's end, which keeps the result where you can still see it there and moves it to a page you are not looking at here.
  So the GUI clients call the cross-page family instead — `edit_backlink_block`, `backlink_row_op`, `create_backlink_sibling` (named for its first use; below a citing block it makes a child) — which refuse, and the refusal reaches you.
  A source page that has stopped syncing is refused **before** anything is written too, and **which gestures ask is decided per operation, not per client**.
  The criterion is whether the operation's result is computed from text the draft or the row showed — never whether it is "structural".
  Two shapes answer yes.
  A **text edit** on the desktop and mobile, because both seed the draft from the backlink row, which is built from the `.md` on disk: on a frozen page the user types over bytes the op log does not hold.
  And **task state / mark done on every client**, because both read the block's logged text, move a marker and write the result back, while the row the user acted on was rendered from that same stale `.md`.
  Everything else names a node by id — delete, indent, outdent, both moves, create a block — reads no text, and converges through the op log whatever the local `.md` says.
  **The TUI's text edit is the one place the answer differs between clients, and the reason is where the draft comes from.** `enter_insert_backlink` seeds its buffer from the op log, so there the logged text *is* what the user edited and the question has nothing to protect.
  Gating it anyway cost the one unrecoverable thing in this feature: the Insert buffer is consumed before the commit runs, so the refusal dropped the keystrokes while the status line described a *file* and told the user to run a command.
  **What is left is a notice gap, not a capability one.**
  A structural op still converges, because peers sync through the op log and never through the `.md`.
  What stays behind is the local `.md` of a page that is not on screen, and the user is told nothing: the refusal rides the reply (`outl-tauri-shared/src/commit.rs`), which reaches the screen only when the source page *is* the page on screen.
  Nobody has built that notice yet, and the fix is a notice rather than a wider gate — withholding an op that names a node buys nothing and the stale `.md` is the pre-existing condition.
- **The refusal's words come from `outl_actions::refusal`**, so a stale row says the same thing in a terminal, a window and a phone.
  Two sentences, because the cost differs: a text edit lost your keystrokes, a chord typed nothing and only failed to land.
  Both GUI clients reached that catalog for the text edit and printed a raw block id for the other nine, until each was routed through the family above — the desktop first, the phone a day later.
- **A refused text edit keeps the editor open on what you typed.**
  Nothing was written, so that text exists nowhere else; closing the editor would be the one loss in this feature that cannot be undone.
  You leave by navigating, closing the panel, or editing another row, each of which gives you the chance to copy it first.
- **The list is re-asked per commit, never per keystroke.**
  `backlinks_for_page` is an `O(blocks-in-workspace)` scan (invariant 15), and the section keeps its rows across that refetch rather than blanking and coming back.

Four things about the rows themselves, because a client that gets any of them wrong draws or edits the wrong block:

- **A block can be drawn twice, on purpose.**
  A block that cites the page *and* sits under another citing block has its own row and also appears inside the ancestor's subtree.
  Collapsing them would change the count (`count_for_page`) and the TUI's `idx` bounds, so both stay one per citing block.
- **`key` is unique per drawn row, `node.id` is not.**
  `@outl/shared/backlink-edit::flattenBacklinkRows` returns `{ key, link, node, depth }` in reading order, and selection, the editing guard, `resolveRow` and `j` / `k` all key on `key`.
  The TUI names a child by its `NodeId` in `Focus::Backlink { idx, node }` and reads its text from `App::backlink_subtree`, never from the cloned list.
- **A child's target is `backlinkEditTargetFor(link, node)`.**
  It is the same `(pageId, blockId)` pair `backlinkEditTarget` gives the citing block, for the child's id.
- **The strict write also checks the block lives under the row's page.**
  `stale_row_block` / `refuse_a_dead_row` refuse a block that is live but has been moved to another page since the row was drawn, with the same stale-row wording.

Three limits are deliberate, and written down rather than discovered:

- **Indent, outdent and move still have no visible result on the citing block's own row.**
  Its siblings are not drawn and the effect lands on a page you are not looking at.
  Shipping them anyway is a decision taken against declaring them `Partial`, and it is **not** what the TUI's `Partial` records — that one is the missing way to the source page, and nothing else.
  On a child row the result is visible, because the parent and the siblings are drawn.
- **`O` above a citing block is the one create that is not drawn.**
  There is no row above a reference inside its own subtree, so the new sibling cites nothing and no row here will ever render it.
  The client says where it went: "Added an empty block before this reference, on <page>".
  A page can cite itself, and then the block is in the outline in front of you, so the sentence is skipped and the cursor goes there.
  `backlinkCreatedElsewhere` returns `null` for `o` at any depth and for `O` on a descendant row, because both land inside the drawn subtree.
  Known limit: a citing block that is *also* inside another citing block gets the sentence after `O` on a GUI, although the sibling lands inside the ancestor's subtree, because `rowDepth` 0 cannot tell the two apart.

### Creating a block from a row

`o` and `O` on a row go through one rule, owned by `outl_actions::backlinks_create` (`RowSide`, `RowLanding::for_row`, `create_from_backlink_row`):

| Chord | On a citing row (depth 0) | On a descendant row (depth > 0) |
|---|---|---|
| `o` | the citing block's **first child**; a folded citing block is unfolded in the same batch | the sibling below |
| `O` | the sibling above (not drawn, so the client says where it went) | the sibling above |

A sibling of a citing block cites nothing, so no row could ever draw it, and `o` used to leave an empty block on a page you were not reading.
The first child is the row directly under the reference, so Insert opens on it inside the section, on all three clients.
The unfold matters because the GUIs hide the children of a folded citing block: without it the block you are about to type in would be invisible.
An open citing block gets no fold write.

The TUI calls `create_from_backlink_row` directly, and both GUIs reach it through `create_backlink_sibling(pageId, id, side, rowDepth)`, which takes the row's depth because the rule needs it.
`RowLanding::is_drawn` is the Rust half of "will a row draw this"; `backlinkCreatedElsewhere` in `@outl/shared/backlink-edit` is its declared mirror.

**The GUIs' refetch has to see a block whose `.md` is still being written.**
The backlinks index is built from the `.md` on disk, both GUIs write that `.md` on a background thread, and the client asks for the backlinks the moment the create replies.
So `compute_backlinks_offloaded` waits for every projection queued before it (`ProjectionWriter::barrier`) before it reads the disk, off the IPC thread, and caches a build only when the op log did not move while it ran; a build that raced an op is served to the caller that asked but not kept.
Without either half, a build that read the old `.md` was cached and every later ask was served from it, so the new child never showed and nothing said why.
`tests/backlink_create_first_child.rs` holds the writer back to make the refetch provably arrive first.
A self-citing page is the same rule: `o` opens the child in the section, because that is where the key was pressed; only `O`, which no row draws, opens it in the outline.

A mobile delete on a citing block that has children asks first, in the prompt the outline uses.
Before the children were drawn the count was always zero, so it never asked.

On the desktop, `Enter`, `Tab`, `Shift+Tab` and the move chords (`Cmd/Ctrl+Shift+↑/↓`, `Alt+↑/↓`) inside the textarea only finish the edit, on the citing block and a child alike, and the plain arrow keys stay in the textarea.
Indent, move and create work from the focused row: `Esc`, then `Tab` / `o` / `Alt+Up`.

**Namespace-mention rows stay shallow and read-only.**
That list is capped and answers a different question, so it is a different surface, and its hits go through `Backlink::into_shallow`.

**The CLI and MCP stay shallow too.**
`outl backlinks` and `outl_backlinks` build their index from the `Workspace`, and filling children there is exactly the #179 freeze, so their `source_block.children` is empty by design (pinned by `outl-actions/tests/backlinks_subtree_index.rs`).

## A row is drawn by the outline's renderer

A backlink row draws its block with the **same component the page uses**: `<BlockBody>` on the desktop, `<BlockReadBody>` on mobile (the read-mode branch `BlockBody` itself renders), `emit_block_lines` on the TUI.
So a `call:` fence, any other code fence, a table, a quote, multi-line prose, images, property chips and `![[page]]` expansion look in a row exactly as they do on the block's own page.
Before, each GUI client had a second renderer for rows that only knew "table, else inline text", so a fence showed as one line of raw backticks and a ref did nothing when clicked.

**The rule: a row never gets its own renderer.**
What a row cannot do is a callback it is not handed (`BodyCallbacks` on the desktop), never a second draw path.
The source-read tests `BacklinkRow.parity.test.ts` (desktop) and `BacklinksSection.parity.test.ts` (mobile) fail if the row file stops importing the shared body, or starts importing `MarkdownInline`, `MarkdownTable` or `EmbeddedSubtree` itself.

| What | TUI | Desktop | Mobile |
|---|---|---|---|
| Edit the block | `i` / `Enter` | click the row, or `i` / `Enter` | tap the row |
| Task state | Normal-mode chord | the indicator, or `Cmd+T` / `g D` | the checkbox |
| Run a code block | not available in the panel | the Run button in the row, runs on the **source** page and refreshes the rows | the Run button in the row, same |
| `[[ref]]`, `#tag`, `[label](url)` | no click target | click navigates | tap navigates |
| `call:` chip | not clickable | opens the template page | opens the template page |
| Properties | shown | shown, **read-only** | shown, **read-only** |
| Collapse | not available: fold state is not drawn in the panel | chevron, or the outline's fold chord on the focused row | disclosure control on the row |

Three decisions sit behind the table:

- **Property chips are read-only in a row.**
  Changing one would write to a page you are not looking at, through a path that is not the audited text edit.
  To change a property, edit the block's text in the row.
  `BlockBody` draws the inert shared `<BlockProperties>` whenever `onSetProperty` is absent, because an editor whose commit goes nowhere is a chip that looks edited and is not.
- **Run executes on the source page.**
  The reply is applied to the open view only when the source page *is* the open page, then the backlinks are always refetched, because `run_code_block` reindexes the source page and the `> **result:**` children appear under the row.
  A run from a row never switches the page you are on.
- **A fold from a row writes to the source page.**
  The chevron sends `collapse` or `expand` (`BacklinkRowOp`), never a toggle: a toggle aimed at a stale view flips the wrong way, and two devices toggling cancel each other.
  It lands as `Op::SetCollapsed` on the cited block, so the fold syncs and the block is folded on its own page too.
  A collapsed citing block shows its own row and hides its children (`flattenBacklinkRows` stops there, so rendering, `j` / `k` and the "is this row mine" guard agree on both clients).
  Like the other id-naming ops it is not refused on a frozen source page; a dead row (the block left that page) is refused with the stale-row wording, and an orphan row has no page to fold on, so it shows no chevron.

The TUI's panel draws fold state as nothing (`FoldMarker::None`) and has no Run gesture, so its column is a gap in the table above.
It is not yet declared in `outl_shortcuts::capability_support`.

## Backlinks order (issue #142)

Every client sorts the "Linked from" list the same way: `outl_actions::sort_backlinks` groups backlinks by source page (each page's blocks stay contiguous, in document order) and orders the pages by how recently each was referenced.
The direction — `newest` (default, most recently referenced page on top) or `oldest` — is workspace state that converges between devices ([RFC 0683](rfcs/0683-synced-backlinks-view.md)).
It is the `outl-backlinks-order` key on the root node, read and written only through `outl_actions::view_prefs`.
Every view key is listed for users in [Properties → The backlinks view](properties.md#the-backlinks-view).
`[display] backlinks_order` (`config.toml`) is the default for a workspace where no device has chosen yet.
Once any device flips the order, the config value is ignored for that workspace and there is no reset.

| Client | Toggle | Persistence |
|---|---|---|
| TUI | `Ctrl+O` (Normal mode) | `view_prefs::set_backlinks_order`, re-read after a peer reload |
| Desktop | direction button in the `InlineBacklinks` header | `set_backlinks_order` Tauri command |
| Mobile | direction button in the `BacklinksSection` header | `set_backlinks_order` Tauri command |

The CLI and MCP `outl_backlinks` apply the same order, read the same way (workspace value, else `[display] backlinks_order`), so an agent and the app list a page's backlinks alike; they have no toggle.
They do not apply the filter.

See [config.md → `[display]`](config.md#display) for the schema and [shortcuts.md](shortcuts.md) for the TUI chord.

## Section fold (issue #683)

Three sections under the outline fold independently: **Backlinks**, **Nested pages** and **Mentions under this namespace**.
The header is a `▸` / `▾` toggle, and a folded header keeps its count (`Backlinks · 312`), so a fold hides rows and never hides that they exist.
`@outl/shared/section-fold` owns it: `FoldHeader` is the one header, and `sectionFolded` / `setSectionFolded` / `toggleSectionFolded` are the one reader and writers.

- **The fold is one flag per section for the whole workspace, never per page.**
  It is the `outl-section-fold-backlinks`, `outl-section-fold-nested-pages` and `outl-section-fold-namespace-mentions` keys on the root node, and folding on one device folds on the others.
  Defaults are today's behaviour: Backlinks open, Nested pages open, Mentions folded.
- **It decides what the page shows, so it is an op.**
  It converges as an `Op::SetProp` ([RFC 0683](rfcs/0683-synced-backlinks-view.md), [invariant 7](../CLAUDE.md#critical-invariants-never-violate), [`UX.md` §5](../UX.md)), written by `set_section_folded` through `outl_actions::view_prefs`.
  Nothing renders it into a `.md`, and it is not `config.toml` or `localStorage` either.
- **Clients hydrate it only where it can have changed.**
  The open commands' `PageView.section_folds` carries it.
  Boot, a workspace switch and the reopen after a peer reload read it, behind a ticket that refuses a reply built before a local fold write.
  A stream day, a commit reply or a preview never does.
- **The phone does not draw the Backlinks fold.**
  A synced `outl-section-fold-backlinks = true` is ignored there.
  Nested pages and Mentions fold on the phone and follow the synced value.
- **A folded Backlinks section is unreachable, not just hidden.**
  `sectionOnScreen()` in `cursor-region.ts` reads the fold, so `j` / `k` skip the rows and no row chord can act on a row nobody sees.
  Folding with the cursor on a row, or with a row editor open, commits the draft and lands the cursor on the last outline block, so unfolding never brings back an editor with the cursor elsewhere.
- **Nested pages and Mentions rows are not `j` / `k` reachable**, folded or not (no third cursor region).
- **`Cmd/Ctrl+Shift+B` (`Action::ToggleBacklinks`) folds the Backlinks section** instead of removing it.
  The chord had no Ctrl spelling before, so it never fired on Linux and Windows.

| Client | Backlinks | Nested pages | Mentions |
|---|---|---|---|
| Desktop | Fold, `Cmd/Ctrl+Shift+B` or the header | Fold, the header | Fold, the header |
| Mobile | Not foldable yet (`Missing` for `ToggleBacklinks`) | Fold, the header (44pt target) | Fold, the header (44pt target) |
| TUI | `Ctrl+B` hides the whole panel (`Partial`) | Not foldable, always shows | Not shown |

The verdicts and their sentences live in `outl_shortcuts::support` and `capability_support`, and [client-parity.md](client-parity.md) is generated from them.

## Backlinks filter (issue #685)

The desktop narrows a page's direct backlinks by page, tag or words.
The logic is Rust (`outl_actions::backlinks_filter`), so a second client takes the same answer instead of writing its own.

**Model.**
A `BacklinkFilter` is a list of clauses that AND together.
A clause is a facet plus an `exclude` flag, and a facet is a `Page` or a `Text`.
There is exactly one predicate, `facet_present`, and a clause holds iff `facet_present(..) != exclude` ([invariant 14](../CLAUDE.md#critical-invariants-never-violate)): no `NotFoo` variant, so include and exclude of one facet partition the rows and cannot both match or both miss.

- **`Page`** matches a page the cited block or its subtree names, as a `[[ref]]` or a `#tag` (the same page, as in `TargetKey::Tag`), or the page the block lives on.
  The host page is what makes filtering by a journal day work.
  A page is identified by its `page_id`, so a chip follows a rename.
  A merge turns the source's slug into an alias of the target, and the stored slug resolves through it.
  `slug` is the fallback for a page that does not exist yet, and `label` is display only.
- **`Text`** is `SearchQuery::matches_any` over the folded texts of the block and its subtree, so the words may be spread across the children.
  The stored `query` is the normalized phrase (`SearchQuery::phrase`).
- **Subtree depth is capped at `SUBTREE_MAX_DEPTH` (4 levels)**, because the filter reads what the index stored.
  A mention or a word deeper than that is not seen.
- **Direct backlinks only.**
  Namespace mentions are never filtered.
  The CLI / MCP index (`build_backlink_index`) has no subtree, so it never applies the filter.
  The TUI's from-disk index carries the same capped subtrees as the GUI path; the TUI just never calls the filter (`Capability::BacklinkFilter` is `Missing`).
- **Values that can only match nothing are refused**, as the query DSL does: a blank text, a slug `is_valid_slug` rejects, and a clause naming the page itself (every row already points at it).
  A clause naming the current page that is already stored is skipped when applying, never evaluated.

**Where it runs.**
`shape_reply` in `outl-tauri-shared`'s `page_backlinks` filters the direct hits before the sort and before the `SUBTREE_NODE_BUDGET`, with no lock held, so filtered-out rows never spend the budget.
The reply carries `backlinks_filter` (relabelled to the current titles) and `backlinks_total` (direct hits before the filter), which is what the header's `12 of 312 refs` reads.
Page facts come from the keys the index already stored for each hit and its subtree, taken under the lock at refcount cost and only when a page clause exists.
The filter never tokenizes, and one reply builds at most one name table ([invariant 15](../CLAUDE.md#critical-invariants-never-violate)).

**Facets only while the popover is open.**
`backlink_facets(slug)` lists every page a direct hit names, plus each hit's host page, with a count over the **unfiltered** hits, so the counts do not move as clauses are added.
It sorts by count, then label, never lists the current page, and includes journals.
It is asked once when the popover opens and not refreshed until it reopens, so a peer edit shows up on the next open.
Every candidate is a facet the predicate can match: an include clause built from a facet keeps exactly `count` rows.

**Persistence: per page, converges between devices.**
The filter is the `outl-backlinks-filter` key on the page's root node (a JSON `BacklinkFilter` in a `List`, so no `.md` ever renders it), keyed by the page's id and so it survives a rename.
Every view key is listed for users in [Properties → The backlinks view](properties.md#the-backlinks-view).
`set_backlinks_filter(slug, base, filter)` is a three-way merge: it applies only the difference between `base` (what the client was looking at) and `filter` (what the user made of it) onto the stored value.
A clause a peer wrote since the client's last reply survives an unrelated removal, and a clause hidden by `drop_current_page` cannot be removed.
The write is a compare-and-set that re-reconciles on a concurrent set, an empty filter removes the key, and an unchanged filter appends no op.
Nothing is pruned or relabelled on write, because a device that lags on page sync must not delete another device's clause.
It is not a page property: a property would write the `.md` and drop the backlink index on every click.
The reader and writer are `outl_actions::view_prefs`, and the page-root key routes to the page's shard in a per-page workspace, which iroh does not sync today ([RFC 0683](rfcs/0683-synced-backlinks-view.md)).

**Clicks are optimistic and serialized.**
`changeBacklinksFilter` writes the new filter to the signal first, so a second quick click builds on the first, then sends one `set_backlinks_filter` at a time, latest wins.
A reply for an older generation, or a drain reply that lands while a set is in flight, is dropped.
No page-level load state: the rows stay until the reply, and only the section header shows `loading…`.

The desktop narrows (button, chips, popover).
The phone shows the saved filter with "N of M" and removes a clause with ×, with an Undo toast, but cannot add one.
The terminal lists every backlink.

Every sentence and verdict is in the generated [`client-parity.md`](client-parity.md), so this page does not copy them.
The sentences are the catalog's (`capability_support/why.rs`), never a client's.
The popover, the chips and the keyboard reach are in [desktop-ux.md](desktop-ux.md#backlinks-fold-and-filter).

## Unlinked references (issue #304)

An unlinked reference is a block that names a page, by title or alias, without `[[ ]]` or `#`.
It is not a backlink, so it never shows under "Linked from".

| Client | Verdict |
|---|---|
| CLI | Works: `outl backlinks page <slug> --unlinked` lists them, `--link <block-id>` links one ([recipe](cli-recipes.md#link-the-places-that-name-a-page-without-linking-it)) |
| TUI | Not available yet: the panel lists linked references only. Use the CLI ([#304](https://github.com/outlmd/outl/issues/304)) |
| Desktop | Not available yet: the panel lists linked references only. Use the CLI ([#304](https://github.com/outlmd/outl/issues/304)) |
| Mobile | Not available yet, and a phone has no `outl` binary. Use the CLI on a computer that syncs the workspace ([#304](https://github.com/outlmd/outl/issues/304)) |
| MCP | Not available yet: `outl_backlinks` returns linked references only ([#304](https://github.com/outlmd/outl/issues/304)) |

A link made with the CLI is an ordinary block edit, so it syncs and shows as a backlink on every client.

## Backlink breadcrumbs

When a citing block sits nested inside an outline (not at the page's root level), the "Linked from" panel shows the chain of parent blocks as a dimmed breadcrumb directly above the citing block, root-first — e.g. `Planejamento Q3 › Objetivos`.
A block at root level has no breadcrumb.
Consecutive references from the same branch collapse: the trail renders once, and the following reference(s) sit under it silently until the branch changes.

**The trail is rendered markdown, not source.**
A crumb carries inline tokens beside its text, so `#alinhamento [[buser/team/vendas]] internet 0800 [email](https://mail.google.com/...)` reads as a tag, a page name and a link label — the same way that block reads on its own page.
It shipped as raw text until then, which made the one line describing *where* a reference lives the one line written in markup, with a URL swallowing the rest of the trail.
The trail wraps onto as many lines as it needs on every client, and a long token breaks instead of overflowing.
There is no clamp: the crumb exists to say what the citing block is about, and a tap on it already opens the page, so tap-to-expand would fight that gesture.

*Dimmed* stays a styling rule, and it composes with the token colours underneath.
`@outl/shared/markdown::CrumbTrail` is the one renderer both GUI clients use, with `crumbTrailText` for the plain reading a `title=` tooltip can hold; the TUI's `push_crumb_trail` wraps it through `push_wrapped` and puts the dim on the ratatui `Line` so prose inherits it while a ref keeps its hue.

### The breadcrumb opens the page at its parent

The line is a link to the source page, landing on the citing block's **immediate parent** (`ancestors.at(-1).id`, which is why `BacklinkCrumb.id` is on the wire).
A click anywhere on the line goes to the parent; per-segment links (`A › B › C`) are a follow-up, because the TUI has no way to point at one segment.
`CrumbTrail` stays inert unless the client opts in: with no handler a ref or tag looks pressable and goes nowhere, and with a handler on the container it would fall through to it.
So a client that makes the line a target also passes `onRefClick` / `onTagClick`, and those navigate and stop there.
`onLinkClick` stays unwired: an external URL in a breadcrumb is a footnote, and opening a browser from the line that means "go to the block" would be a surprise.
A row whose source page is gone (an orphan) keeps an inert line.

What happens on arrival is the same everywhere:

- **The target is picked by a cascade**, owned by `@outl/shared/outline::landingTarget`: the crumb's id if it is on the opened page, else the parent of the citing block, else nothing.
  Nothing means the page opens with a status line saying the block is gone.
- **Folds are opened, and that writes.**
  If the target or any ancestor of the citing block is collapsed, `outl_actions::unfold_ancestors` writes `SetCollapsed(false)` for the folded ones, in one batch and nothing else (never the page root, never the citing block's own fold).
  Fold is op log state ([invariant 7](../CLAUDE.md#critical-invariants-never-violate)), so this syncs, the same as pressing the chevron or `zR`.
  The GUI clients ask first with `needsUnfold`, so a page with nothing folded on the path makes no second IPC and writes no op.
- **The parent ends up selected**, then centered, and the GUI clients flash it (see [`DESIGN.md` Motion](../DESIGN.md#motion)).
  The TUI's selection is its visible focus, with no animation, and the status line names the page.
- **The source page opens through the door the group header already uses** (`openRef` on desktop, `onOpenPage` on mobile, with a journal going through `openJournalFor`), not `openPageBySlug`, which makes a plain page on a miss and would turn a deleted journal day into an ordinary page.
  The TUI opens it by kind and slug and creates nothing.

The shared Tauri command is `unfold_ancestors(page_id, id) -> PageView` (TS: `unfoldAncestors` in `@outl/shared/api/commands`).
It refuses a block that is not live on `page_id` and writes nothing, and it announces to sync only when it wrote.
Desktop's sequence is `openBacklinkContext` in `lib/backlink-jump.ts` (not `outline-navigation.ts`, which promises to navigate and never write), mobile's is `createBacklinkLanding` in `Journal.landing.ts`, and both paint the final view once, after every await, and drop the jump if a newer one started or the page changed meanwhile.
The TUI's is `actions/nav/backlink_context.rs`.
The shortcut is `Action::OpenBacklinkContext`, chord `g o` ([`shortcuts.md`](shortcuts.md#on-a-backlink-row)), which works from the cursor row even when the crumb is hidden by `sameCrumbTrail`.
Mobile has no chords, so its verdict is `Missing` with the nudge "tap the breadcrumb above the backlink row".

`outl_actions::backlinks_for_page` / `backlinks_for_target` populate `Backlink::ancestors` (a `Vec<BacklinkCrumb>`) while walking the page tree, so every client reads the same data — nothing is recomputed client-side, and no client holds a tokenizer to recompute it with.
`@outl/shared/outline::sameCrumbTrail` (mirrored locally by the TUI as `same_trail`) is the one comparison every client uses to decide whether to collapse consecutive breadcrumbs, comparing trails by block id.

Mobile's `BacklinksSection` groups references by source page and renders the breadcrumb the same way desktop and TUI do — it no longer shows a flat list of blocks.
`PageSections` now forwards `onRefClick` / `onTagClick` / `onLinkClick` to it, which it did not before: a ref inside a mobile backlink row did not navigate, whatever the table above said.

## Nested pages (issue #275)

A page whose title carries a `/` — `os/linux`, `programming-language/rust` — is nested under the namespace to its left.
Two things follow from that, and they are separate features that happen to share a source:

1. **The parent lists its descendants.**
   Every client renders a "Nested pages" section below the backlinks, showing every page under the open one (all levels, not just direct children), title-sorted and indented by depth.
2. **The parent collects its descendants' mentions.**
   A block tagged `#os/linux` is a backlink of `os` as well as of `os/linux`, through the backlink index's `TargetKey::Namespace` channel.
   Exact-tag matching is unchanged: `#os` and `#os/linux` are still different tags.

**The hierarchy is derived from the page `title`, never from the slug**, and `outl_actions::namespace` is its single owner.
A slug is one filesystem path component (`pages/os-linux.md`), so `slugify` folds `/` to `-`; the `/` the user typed survives only in `title::`.
Comparison is per **slugified segment**, so `OS/Linux` and `os/linux` are one namespace and `oscar/wilde` is not under `os`.

`descendants` hands each client rows that already carry `depth` and `label`, so nothing splits a title on `/` client-side — the desktop and mobile share one `<NestedPages />` from `@outl/shared/namespace`.

| Client | Section | Open a row |
|---|---|---|
| TUI | `view/namespace.rs`, below the backlinks | **No** — `j`/`k` stop at the backlinks section; open one with the picker (`Ctrl+P`). Not foldable, it always shows |
| Desktop | `<NestedPages />` in `OutlineView` | Click. The header folds the list ([Section fold](#section-fold-issue-683)) |
| Mobile | `<NestedPages />` in `Journal` | Tap. The header folds the list |

The TUI gap is recorded as `Capability::NestedPages` → `Partial` in `outl_shortcuts::capability_support` (see [client-parity.md](client-parity.md)), and the section header carries the nudge so the user is not left wondering whether the keys are broken.
The same sentence now says the list can't be folded in the terminal either.

The rows ride the `page_backlinks` reply (`PageBacklinks.namespace_children`) rather than a command of their own: they answer the same question at the same moment, off the page list that call already read.

## Block references (issue #564)

A block that other blocks cite, with `((blk-...))` or `!((blk-...))`, shows a small dim count at the end of its row on every client, and a block nobody cites shows nothing.
The count is the number of **distinct citing blocks**: one block that cites the target twice, or once as a ref and once as an embed, counts once.
`outl_actions::block_refs` owns that rule and reads `WorkspaceIndex::block_refs_to`, the same reverse map `outl backlinks block <id>` and the MCP `outl_block_refs` tool read, so there is no second index.

Opening the count lists the citing blocks with the same row the page backlinks panel draws: the source page title, the dim breadcrumb above the block, then its text.
Choosing a row opens the source page at that block.

| | Count | Open the list | Jump |
|---|---|---|---|
| TUI | dim ` N` ending the block line | `g b` on the block | `Enter` on a row, `Esc` closes |
| Desktop | dim count at the end of the row | click the count, or `g b` on the selected block | click or `Enter` on a row, `Esc` closes |
| Mobile | dim count at the end of the row | tap the count | tap a row |

On the two GUI clients the counts come from one `block_ref_counts(ids)` call per outline, never one per block, and it runs after the first paint.
The list is a second command, `block_ref_backlinks(id)`, made only when the user opens a count.
A count is refreshed when the page is opened, when its blocks change, or when a `((ref))` is typed on it; a ref added on another page while this one stays open shows on the next visit, the rule embeds follow.
A citing page that changed on disk since the index was built can leave a row out of the list until the index catches up, and a row whose block no longer resolves is skipped.

## Backlinks index (performance)

> **One definition of a mention, one index, four clients:** [RFC 0169](rfcs/0169-backlinks.md).

A block counts as a mention of `[[x]]` when `x` is in its text **or in a property value** (`scheduled:: [[2026-12-20]]`).
A `#tag` in a value does not count.
A page-level property counts too, as one read-only row per page whose block id is the page root ([Properties](properties.md#links-in-a-property-value)).
Both index builders go through `mentions_of`, so they agree, and no client has code for it.

`outl_actions::backlinks_for_page` walks the whole workspace (`O(blocks)`) on every call.
Recomputing that on each page open made opening a page — or today's journal — noticeably slower as a workspace grew.

Every client now keeps a **pre-computed inverted index** (`outl_actions::BacklinkIndex`) instead of scanning per open.
Once built, a page's backlinks are an `O(refs-of-the-page)` lookup.

The index is built from the **`.md` files on disk** (`outl_actions::build_backlink_index_from_disk`), not from the in-memory `Workspace`.
An earlier version built it from the workspace (`Workspace::block_text` on every block).
That forced a lazy-boot vault (#179) to materialize entirely and held the workspace lock across the whole `O(blocks)` walk — the "opening the journal / pressing Esc freezes" regression.
The `.md` projection already carries every block's text, properties, and sidecar id, so the from-disk build needs no lock and no Yrs materialization.

| Client | Where the index lives | Rebuild |
|---|---|---|
| TUI | `App::backlink_index` (`RefCell<Option<BacklinkIndex>>`) | Inline, on the next dirty read (`ensure_backlink_index`), from disk. The TUI owns its `Workspace` single-threaded, so it can't hand the build to a worker the way the GUIs do — the from-disk walk stays fast enough (disk I/O + parse, no lock, no materialization) to run inline. |
| Desktop / Mobile | `AppState::backlink_index` (`Arc<Mutex<Option<BacklinkIndex>>>`), exposed through `AppHost::backlink_index()` | Off the IPC thread, inside the `page_backlinks` command (`spawn_blocking`, `compute_backlinks_offloaded`): a brief workspace lock reads the page list + this page's meta, the index rebuild itself runs from disk with **no lock held**, then a brief lock does the `O(refs)` lookup. |

A regression test (`outl-actions/tests/backlinks_index_disk.rs`) asserts the from-disk build never materializes the workspace, via `Workspace::resident_text_count()` (the same counter #179's fix introduced, now `pub` for this exact check).

The index is a **dirty-flag cache, never a sync surface** — it is dropped (set to `None`) on every event that can change what a page's backlinks are, and rebuilt lazily on the next read:

- a local mutation (`App::invalidate_backlinks_cache` on the TUI, `finish_in_page*` on desktop/mobile),
- a peer or workspace reload,
- a plugin run that applied ops.

On the GUI clients a rebuild runs off the lock, so a mutation can land while one is in flight.
The finished index is installed only if the op log did not move meanwhile (its length and last timestamp are compared before and after), otherwise it is dropped and the next read rebuilds.
Installing it anyway left a block created by one chord invisible to the next, when chords were chained.

The index stores each referencing block as a **shallow leaf** — body, tokens, `ancestors`, no subtree — and keeps the block's children **beside** it, in a side table (`IndexedEntry.subtree: Option<Arc<[OutlineNode]>>`, capped at `outl_actions::SUBTREE_MAX_DEPTH`).
Only the from-disk builder fills it (`capped_subtree`); the workspace builder passes `None`, which is why the CLI and MCP stay shallow.

The split exists because of where each cost lands (invariant 15).
`for_page` and `for_page_split` clone their hits under the workspace lock, so a hit must stay a leaf for that clone to stay cheap.
With the subtree in the side table the lookup still clones a leaf, and `BacklinkIndex::subtree(block_id)` is a hash lookup plus a refcount bump, safe to call per hit under the same lock.
The deep copy happens once per direct hit, **after** the locks drop and before `sort_backlinks`, in `Backlink::with_children`; on the GUI that is `shape_reply` in `outl-tauri-shared`'s `page_backlinks`.
The TUI reads the `Arc` from its own index and never copies it into the list.

The copy is bounded: `shape_reply` ships at most `SUBTREE_NODE_BUDGET` subtree nodes per reply, spent in display order after the sort.
Rows past the budget ship shallow, like a namespace mention, and show no "+N" (that would need a wire field).
Numbers and what remains: [`performance.md`](performance.md#a-citing-blocks-children-carried-by-the-backlinks-index).

/**
 * Keystrokes aimed at a block on **another** page: the one a focused
 * backlink row shows.
 *
 * That is a different answer to "what does this keystroke change" than
 * `block-handlers.ts` gives, which is why it is its own file along the
 * axis `docs/desktop-keybindings.md` → "`action-handlers.ts` is eight
 * files" describes. It is **not** a spread group
 * in `action-handlers.ts`, though: a group has to own its `Action` keys
 * outright, and every key here is already owned by `block-handlers.ts`
 * for the outline case. Two groups holding `IndentBlock` would make the
 * spread order precedence, and the assembly's own comment says the order
 * is readability. So this module owns the cross-page half and
 * `block-handlers.ts` consults it first — the shape Task 8 already gave
 * `enterInsertOnBacklink`, for the same reason.
 *
 * Four decisions live here, and none of them is the client's to take
 * twice:
 *
 * - **Which command a gesture goes to.** Never the `block.rs` twin the
 *   outline uses: those act on the page the user is looking at and may
 *   therefore *tolerate* a stale block id — `createBlock` by appending
 *   at the end of the page, the rest by reporting a raw `ActionError`
 *   (a ULID), and `moveBlockUp` / `moveBlockDown` / `indentBlock` by
 *   answering success while doing nothing. A backlink's `block_id` is
 *   routinely transient, so all nine route through
 *   `backlink_row_op` / `create_backlink_sibling`, which refuse in
 *   `outl_actions::refusal`'s words. `editBacklinkBlock` is the tenth
 *   and oldest member of that family.
 * - **Which `(page, block)` pair a row addresses** is
 *   `backlinkEditTargetFor`, shared with mobile; the row itself is found
 *   by `BacklinkRow.key`, never by block id.
 * - **What a cross-page reply may touch** is `backlinkCommitPlan`. The
 *   reply describes the *source* page, so it reaches the screen only when
 *   that page is the one on screen — which a page citing itself makes
 *   reachable.
 * - **When the backlinks are re-asked**: per commit, never per keystroke,
 *   and a burst of commits is one scan in flight plus one queued.
 *   `pageBacklinks` is an `O(blocks-in-workspace)` scan (invariant 15),
 *   and "per commit" is not a bound on a **held** key: every repeat of
 *   `Alt+↑` or `Tab` is a commit, so the count is `trackBacklinks`'s to
 *   keep (`lib/backlinks-fetch.ts`), not this module's to remember.
 *
 * **Nothing here nudges.** A citing block's own siblings are not drawn,
 * so indent / outdent / move on one lands on a page the user is not
 * looking at; on a **descendant** shown under it the refetch redraws the
 * subtree, so the result is visible. Shipping them for both is a recorded
 * decision
 * (`docs/superpowers/specs/2026-11-19-backlink-inline-edit-design.md`),
 * which is why `Capability::BacklinkInlineEdit` reads `Full` on every
 * client. The two messages below are for the cases where there is no
 * block to act on at all.
 *
 * **Creating is where a block can land out of sight, so it is the one
 * gesture that may say so.** `o` on a citing row makes the citing
 * block's **first child** (unfolding it), which the refetch draws under
 * the reference, so Insert opens on it right here: the user never has
 * to leave the backlink to type. `O` on a citing row still makes the
 * sibling above, which cites nothing and has no row, and that one case
 * gets `backlinkCreatedElsewhere`'s sentence. Where each lands is
 * `outl_actions::backlinks_create::RowLanding`'s decision, not this
 * module's.
 */

import {
  type BacklinkRowOp,
  backlinkRowOp,
  createBacklinkSibling,
} from "@outl/shared/api/commands";
import {
  type BacklinkCommitPlan,
  backlinkCommitPlan,
  backlinkCreatedElsewhere,
  type BacklinkEditTarget,
  backlinkEditTargetFor,
} from "@outl/shared/backlink-edit";
import type {
  Backlink,
  BlockNode,
  PageMeta,
  PageView,
} from "@outl/shared/api/types";

import {
  backlinkCursor,
  backlinkRowByKey,
  backlinkRowIds,
  startBacklinkEdit,
} from "./cursor-region";
import { type HandlerCtx } from "./handler-context";
import { trackBacklinks } from "./backlinks-fetch";
import { appState, setAppState } from "./store";

/** The cursor names an id the list no longer holds — the backlinks were
 *  re-asked while it sat here, and the row it pointed at is gone. Named
 *  without a chord in it, because `j` / `k` and the arrows both move
 *  this cursor and only one of the two is a vim user's. */
const ROW_GONE =
  "That reference left the list while the cursor was on it — pick another row and try again";

/** `source_page` is null: the citing block lives outside any page, which
 *  is what legacy and migrated workspaces hold. There is no document to
 *  send a mutation to, and guessing one writes to the wrong page. */
const ORPHAN =
  "This reference has no page of its own, so there is nothing to write the change to";

/** The row is a page-level property: its "block" is the page itself. */
const PAGE_PROPERTY =
  "This reference is a page property, so there is no block here to change";

/** The cross-page half of the structural chords. Each method answers
 *  `false` when the cursor is in the outline, which is the caller's cue
 *  to fall through; `true` covers a refusal too, because falling through
 *  from a backlink row acts on `appState.selectedBlockId`, and that is
 *  `null` here by construction. */
export interface BacklinkRowOps {
  /** Park Insert on the row, writing the `(page, block)` pair the editor
   *  commits to. Three chords reach it — `i` and its `Shift+I` / `a`
   *  aliases, and `Enter` — so a second copy of the lookup is how one of
   *  them starts disagreeing about which rows are editable. Synchronous:
   *  `Enter` parks Insert in the tick it was pressed. */
  enterInsert(): boolean;
  /** Run one of the catalog's cross-page ops against the cited block.
   *
   *  **The op is a tag, not the outline's own command.** Every structure
   *  op and both task-state ops go through the single
   *  `backlink_row_op` command, which is what makes the refusal one
   *  sentence instead of nine: its `BacklinkRowOp` is an exhaustive
   *  `match` in Rust, so a tenth gesture cannot ship printing a raw
   *  `ActionError`. Routed through `indentBlock` / `toggleTodo` / … —
   *  the page-the-user-is-looking-at twins — these printed a ULID, and
   *  `MoveBlockUp` / `MoveBlockDown` / `IndentBlock` answered success
   *  while doing nothing. */
  run(op: BacklinkRowOp): Promise<boolean>;
  /** `ToggleCollapsed` on the row: an explicit `"collapse"` or
   *  `"expand"`, read off the row the user is looking at, written to the
   *  block's own page so the fold syncs. A leaf has nothing to fold and
   *  is a silent no-op, as it is in the outline. */
  fold(): Promise<boolean>;
  /** Delete it, and step the cursor off the row that is about to vanish. */
  del(): Promise<boolean>;
  /** `o` / `O` on the row, on its own page. Below a citing row (depth 0)
   *  the new block is the citing block's first child and Insert opens on
   *  it in the section; above a citing row it is a sibling no row draws,
   *  so the user is told where it went; on a descendant row both are
   *  siblings inside the drawn subtree. Rust decides which
   *  (`RowLanding::for_row`), from the `depth` sent along.
   *
   *  Its own method rather than a `run`, because the reply carries
   *  `new_id` — and its own *command*, because `createBlock`'s
   *  stale-anchor fallback appends at the end of the page it is given. */
  createSibling(side: "below" | "above"): Promise<boolean>;
}

export function backlinkRowOps(ctx: HandlerCtx): BacklinkRowOps {
  // Plain record, not Solid props — see `HandlerCtx`.
  const { deps, safeCall } = ctx;

  /** Install what the reply is allowed to touch, and re-ask for the rows
   *  the mutation may have changed. Hands the plan back because creating
   *  a sibling needs to know whether the new block is on screen. */
  function settle(
    sourcePageId: string,
    view: PageView,
  ): { plan: BacklinkCommitPlan; refetched: Promise<void> } {
    const plan = backlinkCommitPlan({
      sourcePageId,
      openPageId: appState.page?.id,
    });
    if (plan.applyView) deps.applyView(view);
    // Not awaited: the outline keeps the caret and the keystrokes while
    // the scan runs, and the section keeps its rows across it
    // (`lateSectionVisible`).
    //
    // Asked unconditionally, and that is safe because the ask is
    // coalesced by its owner rather than counted here: a held `Alt+↑`
    // commits once per key repeat, and `trackBacklinks` turns the burst
    // into one scan in flight plus one queued. Naming no page is the
    // other half — by the time this runs, the page the user is on is
    // the only one that can be asked about.
    const refetched = plan.refetchBacklinks
      ? trackBacklinks()
      : Promise.resolve();
    return { plan, refetched };
  }

  /** Where the cursor goes once the row `key` leaves the list: the row
   *  above, else the one below, else nowhere. Read **before** the
   *  mutation, since the refetch is what drops the row.
   *
   *  Skips every row the delete takes with it: the block's own subtree,
   *  and any *other* drawn copy of a block in it (a descendant that also
   *  cites the page is its own row, so deleting its ancestor drops that
   *  row too). A key is a path of block ids, so a row is gone when any
   *  segment names a deleted block.
   *
   *  A cursor left on a vanished key answers no keystroke —
   *  `SelectionUp` / `SelectionDown` look it up by `indexOf` and stay put
   *  on `-1`, so the section would hold the keyboard with nothing to
   *  move. `null` releases it instead: with neither cursor set, `j`
   *  enters the outline at the top. */
  function neighbourRow(key: string): string | null {
    const ids = backlinkRowIds();
    const idx = ids.indexOf(key);
    const doomed = backlinkRowByKey(key);
    if (idx < 0 || !doomed) return null;
    const gone = new Set<string>();
    const collect = (n: BlockNode) => {
      gone.add(n.id);
      n.children.forEach(collect);
    };
    collect(doomed.node);
    const survives = (k: string) => !k.split(">").some((id) => gone.has(id));
    const above = ids.slice(0, idx).reverse().find(survives);
    const below = ids.slice(idx + 1).find(survives);
    return above ?? below ?? null;
  }

  /** A row key is the path of ids down to the block, so an indent or an
   *  outdent changes the key of the block the cursor is on. Once the
   *  rows are back, point the cursor at the block again: left on the old
   *  key it names nothing, which answers no keystroke (see
   *  `neighbourRow`) and reads as the highlight vanishing.
   *
   *  Only when the cursor is still where the chord started: a user who
   *  moved on while the scan ran keeps where they went. */
  function followBlock(key: string, blockId: string): void {
    if (appState.selectedBacklinkBlockId !== key) return;
    const ids = backlinkRowIds();
    if (ids.includes(key)) return;
    const moved = ids.find((k) => backlinkRowByKey(k)?.node.id === blockId);
    if (moved) setAppState("selectedBacklinkBlockId", moved);
  }

  /** Resolve the focused row, surfacing the refusal on the way. **The one
   *  place that decides whether this module answers a keystroke at all**,
   *  and it is synchronous because one of its callers must be: parking
   *  Insert is a store write with no round-trip, and a microtask in front
   *  of it would leave `Enter` landing a frame after the keystroke. */
  function resolveRow():
    | { kind: "outline" }
    | { kind: "refused" }
    | {
        kind: "row";
        key: string;
        link: Backlink;
        node: BlockNode;
        depth: number;
        page: PageMeta;
        target: BacklinkEditTarget;
      } {
    const key = backlinkCursor();
    if (key === null) return { kind: "outline" };
    const found = backlinkRowByKey(key);
    if (!found) {
      deps.setError(ROW_GONE);
      return { kind: "refused" };
    }
    const { link, node, depth } = found;
    const target = backlinkEditTargetFor(link, node);
    // `target` is the verdict; `page` is the same fact narrowed, so the
    // row can carry a title no caller has to re-check for null. The
    // policy stays `backlinkEditTarget`'s — if it ever stops keying on
    // `source_page`, `!target` still gates.
    const page = link.source_page;
    if (!target || !page) {
      deps.setError(page && node.id === page.id ? PAGE_PROPERTY : ORPHAN);
      return { kind: "refused" };
    }
    return { kind: "row", key, link, node, depth, page, target };
  }

  /** Send one `backlink_row_op` for the row at `key` and settle it. */
  async function commit(
    key: string,
    target: BacklinkEditTarget,
    op: BacklinkRowOp,
  ): Promise<void> {
    const view = await safeCall(
      backlinkRowOp(target.pageId, target.blockId, op),
    );
    if (!view) return;
    const { refetched } = settle(target.pageId, view);
    // Not awaited: the chord returns now and the scan keeps its
    // fire-and-forget contract (`settle`), so a held key is never
    // queued behind a scan. The cursor follows when the rows land.
    void refetched.then(() => followBlock(key, target.blockId));
  }

  /** Hand the focused row to `act`, or report that there is no row here
   *  for the caller to fall through on. */
  async function onRow(
    act: (row: {
      key: string;
      node: BlockNode;
      depth: number;
      target: BacklinkEditTarget;
      page: PageMeta;
    }) => Promise<void>,
  ): Promise<boolean> {
    const row = resolveRow();
    if (row.kind === "outline") return false;
    if (row.kind === "row") await act(row);
    return true;
  }

  return {
    enterInsert: () => {
      const row = resolveRow();
      if (row.kind === "outline") return false;
      if (row.kind === "row") startBacklinkEdit(row.target, row.key);
      return true;
    },

    run: (op) => onRow((row) => commit(row.key, row.target, op)),

    fold: () =>
      onRow(async ({ key, node, target }) => {
        if (node.children.length === 0) return;
        await commit(key, target, node.collapsed ? "expand" : "collapse");
      }),

    del: () =>
      onRow(async ({ key, target }) => {
        const next = neighbourRow(key);
        const view = await safeCall(
          backlinkRowOp(target.pageId, target.blockId, "delete"),
        );
        if (!view) return;
        setAppState("selectedBacklinkBlockId", next);
        settle(target.pageId, view);
      }),

    createSibling: (side) =>
      onRow(async ({ depth, target, page }) => {
        const reply = await safeCall(
          createBacklinkSibling(target.pageId, target.blockId, side, depth),
        );
        if (!reply) return;
        const { plan, refetched } = settle(target.pageId, reply.view);
        // Every landing but one is inside a drawn subtree: `o` on a
        // citing row makes its first child (depth 1), and a sibling of a
        // shown descendant sits beside it. Once the refetch lands it has
        // a row, so park Insert there, as `o` does in the outline. That
        // holds on a page citing itself too, where the block is also in
        // the outline: the user pressed the key in the section, so the
        // section keeps the caret, as it does on the TUI and the phone.
        await refetched;
        const created = backlinkRowIds()
          .map((k) => backlinkRowByKey(k))
          .find((r) => r?.node.id === reply.new_id && r.depth > 0);
        if (created) {
          const t = backlinkEditTargetFor(created.link, created.node);
          if (t) {
            startBacklinkEdit(t, created.key);
            return;
          }
        }
        if (plan.applyView) {
          // Not drawn in the section (`O` on a citing row), but the source
          // page *is* the page on screen, so the block is in the outline:
          // do what `O` does there, and say nothing —
          // `backlinkCreatedElsewhere` is `null` here too.
          setAppState({
            selectedBacklinkBlockId: null,
            selectedBlockId: reply.new_id,
            editingBlockId: reply.new_id,
          });
          return;
        }
        // The one landing not on screen (`O` on a citing row: a sibling
        // that cites nothing) gets the catalog's sentence, which owns
        // that decision and is `null` for every drawn landing.
        const notice = backlinkCreatedElsewhere(
          page,
          side,
          appState.page?.id,
          depth,
        );
        if (notice !== null) setAppState("notice", [notice]);
      }),
  };
}

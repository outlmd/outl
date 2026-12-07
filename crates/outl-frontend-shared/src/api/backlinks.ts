/**
 * The backlinks panel's commands: read the list, change its direction,
 * and mutate a block through one of its rows.
 *
 * Split out of `commands.ts` under the file-size ratchet, the same move
 * `paste.ts` made, and re-exported from there so
 * `@outl/shared/api/commands` stays the one import path. They belong
 * together because two of them return the same `PageBacklinks` and the
 * third is the only mutation that acts on a row of it.
 *
 * Nothing here decides anything. What counts as a backlink is
 * `outl_actions::backlinks`, the order is `outl_actions::sort_backlinks`
 * behind the backend's persisted preference, and how a cross-page
 * mutation recovers — refuse, never re-target — is
 * `outl_tauri_shared::commands::backlink_edit`, for all ten gestures.
 */

import { invoke } from "@tauri-apps/api/core";

import type {
  Backlink,
  BacklinksOrder,
  CreateBlockReply,
  FoldableSection,
  NamespaceChild,
  PageView,
  SectionFolds,
} from "./types";

/** Mirrors `outl_actions::BacklinkFilterFacet` (tagged on `kind`). */
export type BacklinkFilterFacet =
  | { kind: "page"; slug: string; label: string; page_id: string | null }
  | { kind: "text"; query: string };

/** Mirrors `outl_actions::BacklinkFilterClause`. */
export interface BacklinkFilterClause {
  facet: BacklinkFilterFacet;
  exclude: boolean;
}

/** Mirrors `outl_actions::BacklinkFilter`. Clauses AND. */
export interface BacklinkFilter {
  clauses: BacklinkFilterClause[];
}

/** Mirrors `outl_actions::BacklinkFacet`: one popover candidate. */
export interface BacklinkFacet {
  slug: string;
  page_id: string | null;
  label: string;
  is_journal: boolean;
  count: number;
}

/**
 * Reply from `pageBacklinks(slug)`, `setBacklinksOrder(...)` and
 * `setBacklinksFilter(...)`.
 *
 * Backlinks are fetched lazily, decoupled from {@link PageView}, so the
 * O(blocks-in-workspace) `backlinks_for_page` scan never blocks the
 * journal appearing. Mirrors the Rust `BacklinksReply`.
 */
export interface PageBacklinks {
  backlinks: Backlink[];
  backlinks_order: BacklinksOrder;
  /** The filter this reply was narrowed by; `{ clauses: [] }` when none. */
  backlinks_filter: BacklinkFilter;
  /**
   * The page's synced filter as stored: not relabelled, and the page's own
   * clause is kept. The phone compares it with the reopened view to notice
   * a peer's change; the desktop sends `backlinks_filter` back as `base`.
   */
  saved_backlinks_filter: BacklinkFilter;
  /** Direct backlinks before the filter ("12 of 312"). */
  backlinks_total: number;
  /**
   * Blocks that reached this page only through a descendant —
   * `#os/linux` arriving at `os` (issue #275). **Capped** server-side;
   * `namespace_backlinks_total` is the real count, so a client can say
   * "showing 50 of 3,221" instead of implying the list is complete.
   *
   * Its own field rather than mixed into `backlinks` because the set
   * has no natural size: on a real workspace `buser` names 448 sources
   * and collects 3,221 more this way. Render it as a collapsed section.
   */
  namespace_backlinks: Backlink[];
  /** Blocks reaching this page through a descendant, before the cap. */
  namespace_backlinks_total: number;
  /**
   * Pages nested under this one's namespace — `os` gets `os/linux` and
   * `os/linux/debian` (issue #275). Title-sorted, every level, each row
   * carrying its `depth` so no client splits a title on `/` itself.
   */
  namespace_children: NamespaceChild[];
}

/**
 * Compute a page's backlinks lazily, off the page-open path.
 *
 * `backlinks_for_page` is an O(blocks-in-workspace) scan, so it's no
 * longer bundled into {@link PageView} — computing it there blocked the
 * first journal paint on a large workspace. Call this after the outline
 * renders (keyed on the current page slug) and fill the backlinks panel
 * when it resolves. Mirrors the TUI's lazy/cached backlinks.
 */
export function pageBacklinks(slug: string): Promise<PageBacklinks> {
  return invoke<PageBacklinks>("page_backlinks", { slug });
}

/**
 * Write the backlinks-list direction (issue #142) and get `slug`'s
 * backlinks back re-sorted under it. The value is workspace state: it
 * converges between devices (RFC 0683), and `config.toml` is only the
 * default for a workspace that never set one. Returns only the re-sorted
 * backlinks (not a whole `PageView`): the panel already has the outline.
 */
export function setBacklinksOrder(
  order: BacklinksOrder,
  slug: string,
): Promise<PageBacklinks> {
  return invoke<PageBacklinks>("set_backlinks_order", { order, slug });
}

/**
 * Save the backlinks filter for `slug` (synced, RFC 0683) and get its
 * backlinks back narrowed by it. `base` is the filter the user was looking
 * at (the last reply's `backlinks_filter`), `filter` the edited one: the
 * backend applies only the difference to the stored value, so a clause a
 * peer wrote in the meantime survives. Rejects with the backend's sentence
 * for a blank text, an invalid slug or the page's own clause.
 */
export function setBacklinksFilter(
  slug: string,
  base: BacklinkFilter,
  filter: BacklinkFilter,
): Promise<PageBacklinks> {
  return invoke<PageBacklinks>("set_backlinks_filter", { slug, base, filter });
}

/**
 * Write one section's fold (RFC 0683): a root-level `SetProp`, so it syncs
 * and the other device's section follows. Resolves to all three folds as
 * stored after the write. Not `setSectionFolded` (`@outl/shared/section-fold`),
 * which is the UI-facing, optimistic name.
 */
export function persistSectionFold(
  section: FoldableSection,
  folded: boolean,
): Promise<SectionFolds> {
  return invoke<SectionFolds>("set_section_folded", { section, folded });
}

/**
 * The popover's candidates with counts, over the unfiltered direct hits.
 * Ask only while the filter popover is open (root `CLAUDE.md` invariant 15).
 */
export function backlinkFacets(slug: string): Promise<BacklinkFacet[]> {
  return invoke<BacklinkFacet[]>("backlink_facets", { slug });
}

/**
 * Replace the text of a block shown in a **backlink row**, on the page
 * it lives on. `pageId` is the backlink's *source* page, never the page
 * on screen.
 *
 * Not `editBlock` with a different argument: the two differ in how they
 * recover. `editBlock` tolerates a block that has left the tree by
 * appending the text at the end of the page, which keeps it visible when
 * that page is the one you are reading. A backlink's `block_id` can be a
 * transient id the tree never had, and appending there would move the
 * user's text to a page they are not looking at — so this one **rejects**
 * instead, and rejects a source page that has stopped syncing with the
 * same wording the "this page isn't syncing" banner carries.
 *
 * So a rejection here is a message to show, not a Retry to pin: nothing
 * was written, and retrying the same id cannot succeed.
 *
 * The resolved {@link PageView} describes the source page. Apply it only
 * when that page is the one on screen (a page can cite itself).
 */
export function editBacklinkBlock(
  pageId: string,
  id: string,
  text: string,
): Promise<PageView> {
  return invoke<PageView>("edit_backlink_block", { pageId, id, text });
}

/**
 * Which structural or task-state mutation a backlink row is asking for.
 *
 * Mirror of `outl_tauri_shared::commands::backlink_edit::BacklinkRowOp`,
 * pinned by that crate's `wire_enums.rs`. A create is not here — it
 * replies with a new block's id, so it is
 * {@link createBacklinkSibling}.
 */
export type BacklinkRowOp =
  | "toggle-todo"
  | "mark-done"
  | "delete"
  | "indent"
  | "outdent"
  | "move-up"
  | "move-down"
  // Explicit, never a toggle: a toggle aimed at a stale view flips the
  // wrong way. Writes `Op::SetCollapsed` on the **source** page.
  | "collapse"
  | "expand";

/** Which side of the citing block a new sibling lands on. */
export type BacklinkSide = "below" | "above";

/**
 * Mutate the block a **backlink row** shows, on the page it lives on.
 * `pageId` is the backlink's *source* page, never the page on screen.
 *
 * Not the `block.rs` twin (`toggleTodo`, `deleteBlock`, `indentBlock`,
 * …) with a different page id. Those act on the page the user is
 * looking at and may therefore *tolerate* a block id the tree no
 * longer holds; a backlink's `block_id` is routinely transient, so this
 * one **rejects** instead — and rejects in the words
 * `outl_actions::refusal` owns, rather than `ActionError`'s `Display`,
 * which is a raw id and an implementation noun.
 *
 * So a rejection is a message to show, never a Retry to pin: nothing
 * was written, and retrying the same id cannot succeed.
 *
 * The resolved `PageView` describes the source page. Apply it only when
 * that page is the one on screen (a page can cite itself) —
 * `backlinkCommitPlan` in `@outl/shared/backlink-edit` is the owner of
 * that question.
 */
export function backlinkRowOp(
  pageId: string,
  id: string,
  op: BacklinkRowOp,
): Promise<PageView> {
  return invoke<PageView>("backlink_row_op", { pageId, id, op });
}

/**
 * Create an empty block for `o` / `O` on a backlink row, on its own
 * page. `rowDepth` is the row's depth in the drawn subtree (0 for the
 * citing block).
 *
 * Where it lands is decided in Rust
 * (`outl_actions::backlinks_create::RowLanding::for_row`), never here:
 * below a citing row it is the citing block's **first child**, so the
 * next `pageBacklinks` draws it under the reference; everywhere else it
 * is the outline's sibling. The one case no row draws is the sibling
 * above a citing row, and `backlinkCreatedElsewhere` is what tells the
 * user where that one went.
 *
 * Not `createBlock` with the source page's id: `create_block` recovers
 * from a stale anchor by **appending at the end of the page**, which is
 * documented for the open page and is a silent move to a page the user
 * is not looking at from here. This one refuses, in the same sentence
 * every other cross-page gesture uses.
 */
export function createBacklinkSibling(
  pageId: string,
  id: string,
  side: BacklinkSide,
  rowDepth: number,
): Promise<CreateBlockReply> {
  return invoke<CreateBlockReply>("create_backlink_sibling", {
    pageId,
    id,
    side,
    rowDepth,
  });
}

/**
 * Open every folded block between block `id` and `pageId`, and get the
 * page's `PageView` back with them open.
 *
 * The reveal half of landing on a block ("open this page at the
 * backlink's parent"). Fold is op-log state, so this **writes** (and
 * syncs) one `SetCollapsed(false)` per folded ancestor, and nothing when
 * none is folded; `needsUnfold` (`@outl/shared/outline`) lets a client
 * skip the call in that case. Pass the block that cites, so the parent
 * and everything above it open and the reference shows under the parent.
 *
 * Rejects, writing nothing, a block that is not live on `pageId`
 * (trashed, unknown, moved to another page). `outl_actions::unfold_ancestors`
 * owns which blocks open.
 */
export function unfoldAncestors(pageId: string, id: string): Promise<PageView> {
  return invoke<PageView>("unfold_ancestors", { pageId, id });
}

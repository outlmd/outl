/**
 * The backlinks filter's client state, and the one writer of it.
 *
 * What a clause matches is Rust's (`outl_actions::backlinks_filter`);
 * this module only holds what the user asked for and keeps the asks in
 * order. It lives here and not in `store.ts`, which sits at its size
 * ratchet and documents that new state goes elsewhere.
 *
 * ## Optimistic, serialized, latest wins
 *
 * {@link changeBacklinksFilter} writes the next filter to the signal
 * **before** the command goes out, so the chips, the popover rows and the
 * *next* click all build on what the user just did. Without that, two
 * quick clicks both start from the old filter and the second silently
 * undoes the first.
 *
 * The backend writes the filter inside `set_backlinks_filter`, so two
 * sets in flight could land out of order and leave the workspace
 * disagreeing with the screen. One set therefore runs at a time, and the
 * queue holds only the newest unsent filter (the shape `trackBacklinks`
 * has for reads, `backlinks-fetch.ts`). A reply is applied only if no newer
 * change has been made since and the page is the one it was asked for.
 *
 * No page-level load state: the rows stay until a reply replaces them,
 * and the header's own `loading…` mark reads {@link filterSetInFlight}
 * (`UX.md` → Never block a keystroke).
 *
 * ## The filter syncs (RFC 0683)
 *
 * It is the workspace's, not this device's: a hidden page property that
 * travels in the op log, so a peer's change reaches this screen with the
 * next `page_backlinks` reply (`applyBacklinksReply`), never through a
 * channel of its own. Every set sends `base`, the filter the user had on
 * screen when they clicked, next to `filter`, the one they want: the
 * backend merges the two against whatever a peer wrote meanwhile, so a
 * click never erases a clause it could not see. A burst coalesced into
 * one ask keeps the base of its first click.
 */

import { createSignal } from "solid-js";

import { setBacklinksFilter } from "@outl/shared/api/backlinks";
import { EMPTY_BACKLINK_FILTER, askVerdict, sameTarget } from "@outl/shared/backlink-filter";
import { backlinksKeyOf, sameBacklinksKey } from "@outl/shared/namespace";
import { flattenVisible } from "@outl/shared/outline";
import { sectionFolded } from "@outl/shared/section-fold";

import type { BacklinkFilter } from "@outl/shared/api/backlinks";
import type { BacklinksKey } from "@outl/shared/namespace";

import { applyBacklinksReply, trackBacklinks } from "./backlinks-fetch";
import { backlinkRowIds } from "./cursor-region";
import { appState, setAppState, visibleRoots } from "./store";

const [filter, setFilter] = createSignal<BacklinkFilter>(EMPTY_BACKLINK_FILTER);
const [total, setTotal] = createSignal(0);
const [inFlight, setInFlight] = createSignal(false);
let generation = 0;

/** The filter the user currently has. Reactive and optimistic. */
export function backlinksFilter(): BacklinkFilter {
  return filter();
}

/** Direct backlinks before the filter (the "M" of "N of M"). Reactive. */
export function backlinksTotal(): number {
  return total();
}

export function backlinksFilterActive(): boolean {
  return filter().clauses.length > 0;
}

/** Bumps on every local change (and every reset), never on a reply. */
export function filterGeneration(): number {
  return generation;
}

/** True while the serialized set chain runs. Reactive. */
export function filterSetInFlight(): boolean {
  return inFlight();
}

/**
 * What a reply says about the filter: the single writer besides a change.
 *
 * A reply's clauses are freshly deserialized, and the chips are keyed by
 * object identity, so taking them as they come would rebuild every chip
 * on every reply and drop the focus of a keyboard user resting on one ×.
 * A clause the reply agrees with is therefore kept as the object already
 * on screen; only a clause that differs (a new label, say) is replaced.
 */
export function setFilterFromReply(next: BacklinkFilter, count: number): void {
  const prev = filter().clauses;
  setFilter({
    clauses: next.clauses.map(
      (c) =>
        prev.find(
          (p) =>
            sameTarget(p.facet, c.facet) &&
            p.exclude === c.exclude &&
            JSON.stringify(p.facet) === JSON.stringify(c.facet),
        ) ?? c,
    ),
  });
  setTotal(count);
}

/**
 * The one owner of "is this reply still wanted".
 *
 * Three commands answer with rows, and the backend runs them
 * concurrently (`page_backlinks`, `set_backlinks_filter`,
 * `set_backlinks_order`): whichever reply lands last wins the screen,
 * whatever order the backend computed them in. So every reply path takes
 * an {@link openAsk} ticket when its ask goes out and settles it with
 * {@link replyWanted} when the reply lands. A reply is refused when:
 *
 * - the page (or its key) is no longer the open one;
 * - the filter changed locally since the ask (`generation`);
 * - the sort direction moved since the ask;
 * - a filter set **for the same page** was in flight at the ask or is
 *   now: its own reply carries fresher rows, and the reply being judged
 *   may have been computed before the set wrote. A set for another page
 *   says nothing about this one.
 *
 * A refused reply is never just dropped: the state that outdated it is
 * the state the screen should show, so the page is asked again
 * ({@link reaskAfterDrop}), once the running set ends if there is one.
 */
export interface ReplyAsk {
  key: BacklinksKey;
  generation: number;
  order: string;
  setPending: boolean;
}

export function openAsk(key: BacklinksKey): ReplyAsk {
  return {
    key,
    generation,
    order: appState.backlinksOrder,
    setPending: setPendingFor(key),
  };
}

/**
 * `own` is true for the set chain judging its own reply, which by
 * definition is not behind a set.
 */
export function replyWanted(ask: ReplyAsk, own = false): boolean {
  // The ask carries what it saw, `now` what is true: the verdict itself
  // is `@outl/shared`'s, so the phone's reply guards cannot drift from this.
  const key = backlinksKeyOf(appState.page);
  const verdict = key
    ? askVerdict(
        { key: ask.key, seq: ask.generation, order: ask.order },
        {
          key,
          latestSeq: generation,
          order: appState.backlinksOrder,
          writePending: ask.setPending || setPendingFor(ask.key),
        },
        own,
        sameBacklinksKey,
      )
    : "drop";
  // A moved direction is refused without a re-ask: the toggle that moved
  // it asks again itself when its own reply was refused, and one that was
  // applied scanned after this ask went out.
  if (verdict === "reask") reaskAfterDrop(ask.key, own);
  return verdict === "apply";
}

let reaskAfterSet = false;

/** For a caller that refused a reply on its own account (the order toggle). */
export function reaskAfterRefusedReply(key: BacklinksKey): void {
  reaskAfterDrop(key, false);
}

/**
 * A set's own superseded reply needs no scan while a newer set is queued
 * behind it (a burst of clicks would otherwise pay one per burst): that
 * set's reply carries the rows.
 */
function reaskAfterDrop(key: BacklinksKey, own: boolean): void {
  if (!setPendingFor(key)) void trackBacklinks();
  else if (!own) reaskAfterSet = true;
}

/** The key of the set on the wire; the queued one is read from `queued`. */
let onWire: BacklinksKey | undefined;

function setPendingFor(key: BacklinksKey): boolean {
  return (
    (onWire !== undefined && sameBacklinksKey(onWire, key)) ||
    (queued !== undefined && sameBacklinksKey(queued.key, key))
  );
}

interface Queued {
  key: BacklinksKey;
  /** What the user had on screen when the first coalesced click landed. */
  base: BacklinkFilter;
  filter: BacklinkFilter;
}

let queued: Queued | undefined;
let chain: Promise<void> | null = null;

/** Navigation or a workspace switch: nothing of the old page's filter survives. */
export function resetBacklinksFilter(): void {
  generation += 1;
  queued = undefined;
  setFilter(EMPTY_BACKLINK_FILTER);
  setTotal(0);
}

/**
 * Ask for `next` to be the open page's filter. See the module doc for
 * the ordering rules; this never awaits and never throws.
 */
export function changeBacklinksFilter(next: BacklinkFilter): void {
  const key = backlinksKeyOf(appState.page);
  if (!key) return;
  generation += 1;
  // Read before the optimistic write: it is the filter this click was
  // made against, and what the backend merges a peer's change around.
  // A coalesced ask keeps the base of the first click it replaces, so the
  // merge sees every change the burst made.
  const base = queued && sameBacklinksKey(queued.key, key) ? queued.base : filter();
  setFilter(next);
  queued = { key, base, filter: next };
  chain ??= drain();
}

/** `queued` is reassigned by `changeBacklinksFilter` while `drain` awaits, so read it here. */
function rebaseQueuedOnto(failed: Queued): void {
  if (queued && sameBacklinksKey(queued.key, failed.key)) {
    queued = { ...queued, base: failed.base };
  }
}

async function drain(): Promise<void> {
  setInFlight(true);
  let failed = false;
  try {
    while (queued !== undefined) {
      const ask = queued;
      queued = undefined;
      if (!sameBacklinksKey(ask.key, backlinksKeyOf(appState.page))) continue;
      const ticket = openAsk(ask.key);
      onWire = ask.key;
      try {
        const reply = await setBacklinksFilter(ask.key.slug, ask.base, ask.filter);
        onWire = undefined;
        if (replyWanted(ticket, true)) {
          applyBacklinksReply(reply);
          landCursorAfterFilter();
        }
      } catch (e) {
        failed = true;
        // The backend never got this ask: a follow-up coalesced behind it
        // was based on the optimistic filter, so rebase it or the merge
        // would treat this ask's change as already written.
        rebaseQueuedOnto(ask);
        setAppState("lastError", e instanceof Error ? e.message : String(e));
      } finally {
        onWire = undefined;
      }
    }
  } finally {
    // Cleared before the mark is lowered, as `drainBacklinks` does: an
    // effect that re-asks on the mark must find the chain joinable.
    chain = null;
    setInFlight(false);
  }
  // After the mark is down. The stored filter comes back with the rows,
  // and so does any reply a set made us refuse.
  const reask = failed || reaskAfterSet;
  reaskAfterSet = false;
  if (reask) void trackBacklinks();
}

/**
 * A filter that removes the row under the keyboard cursor must not leave
 * the cursor naming nothing: `j` would stay put and every row chord would
 * answer "row gone". Land on the first remaining row, else on the last
 * outline block. Only this writer does it: a peer refetch keeps today's
 * behaviour. A cursor in the outline is not ours to move.
 */
function landCursorAfterFilter(): void {
  const key = appState.selectedBacklinkBlockId;
  // `selectedBacklinkBlockId` may be stale behind an outline cursor
  // (`cursor-region.ts`), and a folded section has no cursor at all.
  if (key === null || appState.selectedBlockId !== null || sectionFolded("backlinks")) return;
  const rows = backlinkRowIds();
  if (rows.includes(key)) return;
  const editing = appState.editingBacklink;
  const editorGone = editing !== null && !rows.includes(editing.key ?? editing.blockId);
  if (rows.length > 0) {
    setAppState({
      selectedBacklinkBlockId: rows[0],
      ...(editorGone ? { editingBacklink: null } : {}),
    });
    return;
  }
  const outline = flattenVisible(visibleRoots());
  setAppState({
    selectedBacklinkBlockId: null,
    editingBacklink: null,
    selectedBlockId: outline[outline.length - 1] ?? null,
  });
}

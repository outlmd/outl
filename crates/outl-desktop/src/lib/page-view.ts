/**
 * The one owner of "a `PageView` landed — what does the store now say
 * about the page?".
 *
 * Four facts come off a reply and are **not** derivable from anything
 * else on screen: the page itself, its own `key:: value` properties, the
 * parser's recovery records, and whether it has stopped syncing. They
 * used to be written in one `applyView` (`<OutlineView />`) while a
 * second `applyView` (`<AppShell />`) wrote the page and the outline and
 * nothing else.
 *
 * That second one is every navigation the chrome owns — the sidebar, the
 * picker, Today, a task row, a trash row, a deep link, "Open With" — so
 * opening a page that way left the **previous** page's property chips
 * under the new title, its parse warnings above the outline, and its
 * "this page isn't syncing" banner on a page that syncs. The chips were
 * what the user saw (a `type:: person` row pinned under every journal
 * day), and the banner was the dangerous half: invariant 8's notice is
 * only useful if it names the page it is about.
 *
 * So the split is by **question**, not by caller: this answers "what is
 * on screen", and a caller adds only what is its own — cursor repair in
 * the shell, auto-run blocks and embed resolution in the outline.
 */

import { blockRefCounts } from "@outl/shared/api/block-refs";
import { resolveEmbeds, resolvePageEmbeds } from "@outl/shared/api/commands";
import { hydrateSectionFolds, type FoldTicket } from "@outl/shared/section-fold";
import { reconcile } from "solid-js/store";

import type { BlockNode, PageView } from "@outl/shared/api/types";

import { createTransclusionOps, type TransclusionOps } from "./outline-transclusions";
import { discardHeldReconcile } from "./journal-stream-store";
import { appState, setAppState, setOutline } from "./store";

/**
 * "Is this page still not syncing?", carried across same-page refreshes
 * — but only across the replies that cannot answer.
 *
 * Only the open commands attempt the re-projection that discovers the
 * condition; a mutation reply is built from the tree and never carries
 * the flag. Reading it straight off every view would therefore clear the
 * banner on the user's first edit — the exact action the banner warns
 * against, since a local edit re-projects the page and overwrites the
 * unlogged lines.
 *
 * `md_ahead_of_log_checked` is what separates the two: a reply that ran
 * the check is authoritative in **both** directions, so an absent notice
 * means the page is healthy again (the user ran
 * `outl reconcile --ahead-of-log`) and the banner clears. Sticking past
 * that would leave a permanent "this page isn't syncing" on a page that
 * syncs — the mirror of the silence the banner exists to end, and a
 * banner users learn to ignore.
 */
function stickyAheadOfLog(view: PageView): PageView["md_ahead_of_log"] {
  if (view.md_ahead_of_log_checked) return view.md_ahead_of_log;
  if (view.md_ahead_of_log) return view.md_ahead_of_log;
  return appState.page?.id === view.page.id ? appState.mdAheadOfLog : undefined;
}

/**
 * Fold a reply into the page's store state.
 *
 * Reads `appState.page` before writing it (`stickyAheadOfLog` needs the
 * page that was on screen), so the order of the writes below is
 * load-bearing.
 */
/**
 * The resolver, bound to the store once, **built on first use**.
 *
 * Lazily, not at module scope: this module is imported by `App.tsx`,
 * `AppShell.tsx` and `<OutlineView />`, and running a factory during
 * module evaluation puts it inside whatever import cycle those form.
 * It did — `ReferenceError: Can't find variable: createTransclusionOps`,
 * a white window, and nothing in the Rust log, because the failure is
 * in the webview.
 *
 * The factory itself lives in `./outline-transclusions` (pure,
 * dependency-injected, with its own test). This is the single instance
 * the app writes through, which is what keeps the skip keys meaningful
 * across navigations.
 */
let transclusions: TransclusionOps | null = null;

/** The patch a reply makes to an embed map. A Solid store merges an object
 *  into what is there, so a key that has to go is written as `undefined`
 *  (which deletes it): what was asked and not answered is dangling now,
 *  and must not keep the text it had when it last resolved. */
function answerPatch<T>(
  answered: Record<string, T>,
  asked: string[],
): Record<string, T> {
  const patch: Record<string, T | undefined> = {};
  for (const key of asked) patch[key] = undefined;
  return { ...patch, ...answered } as Record<string, T>;
}

function transclusionOps(): TransclusionOps {
  transclusions ??= createTransclusionOps({
    slug: () => appState.page?.slug,
    resolveEmbeds,
    resolvePageEmbeds,
    blockRefCounts,
    // Merge, never replace: the "Linked from" rows resolve their own
    // handles into the same maps, and a page resolve that replaced them
    // would drop those until the next backlinks fetch.
    setEmbeds: (map, asked) => setAppState("embeds", answerPatch(map, asked)),
    setPageEmbeds: (map, asked) =>
      setAppState("pageEmbeds", answerPatch(map, asked)),
    setBlockRefCounts: (map, asked) =>
      setAppState("blockRefCounts", answerPatch(map, asked)),
  });
  return transclusions;
}

/** Resolve what the "Linked from" rows transclude (they are not part of
 *  the outline `applyPageState` resolves). */
export function resolveBacklinkTransclusions(nodes: BlockNode[]): void {
  transclusionOps().resolve(nodes, "backlinks");
}

let bootFoldTicket: FoldTicket | null = null;

/**
 * Arm the one hydration of the synced section folds a cold start owes
 * (boot, or a workspace switch), taken **before** the first open is sent.
 * Whatever produced the first view that carries folds (today, a deep
 * link, an open-file) consumes it, and after that `applyPageState` touches no fold: a stream
 * `activate`, a held reconcile or a snapshot carries folds built before
 * the user's last click (RFC 0683, P6). A peer reload hydrates from
 * `refreshActivePage`, not from here.
 */
export function armBootFoldHydration(ticket: FoldTicket): void {
  bootFoldTicket = ticket;
}

export function applyPageState(view: PageView): void {
  // A view that carries no folds (a stream day, a preview) is not the
  // open the ticket was taken for: it keeps the arm for the one that does.
  if (bootFoldTicket && view.section_folds) {
    const ticket = bootFoldTicket;
    bootFoldTicket = null;
    hydrateSectionFolds(view.section_folds, ticket);
  }
  // A newer view of the page supersedes a read held back for the editor.
  discardHeldReconcile();
  // Counts belong to the page they were asked on; a block id on the page
  // being left would only linger as dead weight.
  if (appState.page?.id !== view.page.id) setAppState("blockRefCounts", reconcile({}));
  if (view.projection_error) setAppState("lastError", view.projection_error);
  setAppState({
    page: view.page,
    parseWarnings: view.warnings ?? [],
    mdAheadOfLog: stickyAheadOfLog(view),
    pageProperties: view.page_properties ?? [],
  });
  setAppState("pagePropertyTokens", reconcile(view.page_property_tokens ?? {}));
  // Reconcile the outline (see `setOutline`): only the block that
  // actually changed re-renders, not all N rows.
  setOutline(view.outline);
  // Resolve what the page transcludes, here and nowhere else.
  //
  // This sits beside `setOutline` because that is the one write it has
  // to follow, and being the single writer is the only reason this is
  // correct. Two things were tried first and are both wrong:
  //
  // - Hanging it off `<OutlineView />`'s `applyView`. `<AppShell />`
  //   has its own, and that one is every navigation the chrome owns —
  //   boot included — so an *opened* page never asked, and every
  //   transclusion showed its unresolved fallback until some later
  //   mutation happened to run the other one.
  // - A `createEffect(on(() => appState.outline, …))`. `setOutline`
  //   writes through `reconcile(…, { key: "id" })`, which patches in
  //   place, so the top-level reference the effect tracks does not
  //   change and it never fires again.
  //
  // The resolve is cheap to over-call: `createTransclusionOps` skips a
  // kind whose page and key both match the last answer.
  transclusionOps().resolve(view.outline);
}

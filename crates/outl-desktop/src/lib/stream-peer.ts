import { openExistingPage } from "@outl/shared/api/graph";
import type { PageMeta, PageView } from "@outl/shared/api/types";
import { batch } from "solid-js";

import {
  anchorSlug,
  daySnapshots,
  dropSnapshot,
  recordSnapshot,
  setFocusedSlug,
  streamEnabled,
} from "./journal-stream-store";
import { navRecorder } from "./nav-history";
import { applyPageState } from "./page-view";
import { appState, setAppState } from "./store";

/**
 * What a peer-driven reload and the day clock's wake need to know about the
 * journal stream, and nothing else of it.
 *
 * The stream model lives inside `<JournalStream />`; the shell lives above
 * it. The component registers these hooks while it is mounted and clears
 * them on cleanup, so "the stream is mounted" is exactly "hooks are set".
 */
export interface StreamPeerHooks {
  /** Days the stream has loaded, including the focused one. */
  mountedDays: () => string[];
  /** Re-read these days in one `journalStreamDays` batch. */
  refreshDays: (slugs: string[]) => Promise<void>;
  /** Fetch the spine again and merge it. Shown days stay. */
  refreshSpine: () => Promise<void>;
}

/** A burst of peer events costs one spine scan, after the burst. */
export const SPINE_DEBOUNCE_MS = 500;

let hooks: StreamPeerHooks | null = null;
let spineTimer: ReturnType<typeof setTimeout> | undefined;

export function setStreamPeerHooks(next: StreamPeerHooks | null): void {
  hooks = next;
  if (!next) {
    clearTimeout(spineTimer);
    spineTimer = undefined;
  }
}

/** The stream is on and its component is on screen. */
function active(): boolean {
  return streamEnabled() && hooks !== null;
}

/**
 * The slug the day clock compares with today. With the stream mounted that
 * is the anchor: focusing yesterday and leaving for 30 minutes must not jump
 * to today, because the stream already starts there.
 */
export function wakeSlug(): string | null {
  if (active()) return anchorSlug();
  return appState.page?.slug ?? null;
}

function isPageNotFound(e: unknown): boolean {
  return /not found/i.test(e instanceof Error ? e.message : String(e));
}

/**
 * Re-read the open page after a peer reload.
 *
 * A focused day other than the anchor is read with `openExistingPage`,
 * never `openJournalFor`: the latter creates a page, and a peer that deleted
 * the day must not get it back. When it is gone, focus returns to the anchor.
 * Anything else goes through `openDefault`, the shell's own rule.
 */
export async function peerRefreshView(
  page: PageMeta,
  openDefault: () => Promise<PageView>,
): Promise<PageView> {
  const anchor = anchorSlug();
  if (!active() || page.kind !== "journal" || !anchor || page.slug === anchor) {
    return openDefault();
  }
  try {
    return await openExistingPage(page.slug);
  } catch (e) {
    if (!isPageNotFound(e)) throw e;
    const view = await openExistingPage(anchor);
    // The user may have moved to another day while this loaded: then the
    // gone day is no longer theirs to rewrite, and the caller drops the view.
    if (appState.page?.id !== page.id) return view;
    const move = () =>
      batch(() => {
        dropSnapshot(page.slug);
        setFocusedSlug(anchor);
        // The page moves in the same batch as the focus: with the focus
        // alone, the location reads as the gone day for one microtask and
        // the recorder files a visit nobody made.
        applyPageState(view);
        setAppState("lastError", `${page.slug} no longer exists, back to ${anchor}`);
      });
    // Not a visit: this is the stream falling back, not the user going.
    const nav = navRecorder();
    if (nav) nav.suppress(move);
    else move();
    return view;
  }
}

/**
 * After the open page was refreshed: one batch over the other mounted days,
 * and a debounced spine refresh. No-op when the stream is not mounted, so a
 * workspace on a plain page pays nothing for the feature.
 */
export async function refreshStreamAfterPeer(focused: string): Promise<void> {
  const h = hooks;
  if (!h || !streamEnabled()) return;
  const others = h.mountedDays().filter((s) => s !== focused);
  await Promise.all([
    others.length > 0 ? h.refreshDays(others) : undefined,
    refreshSnapshots(focused),
  ]);
  clearTimeout(spineTimer);
  spineTimer = setTimeout(() => {
    spineTimer = undefined;
    if (hooks === h) void h.refreshSpine().catch(() => undefined);
  }, SPINE_DEBOUNCE_MS);
}

/**
 * A day that lost focus is shown from its snapshot, which wins over the
 * stream model, so `refreshDays` cannot reach it (the anchor is never in
 * the model at all). Re-read each one, or the preview keeps the day as it
 * was when focus left it.
 */
async function refreshSnapshots(focused: string): Promise<void> {
  const slugs = [...daySnapshots().keys()].filter((s) => s !== focused);
  await Promise.all(
    slugs.map(async (slug) => {
      try {
        const view = await openExistingPage(slug);
        // Focus may have come back while this read was in flight: the
        // live outline is the truth then.
        if (!daySnapshots().has(slug)) return;
        recordSnapshot(slug, { page: view.page, outline: view.outline });
      } catch (e) {
        if (isPageNotFound(e)) dropSnapshot(slug);
      }
    }),
  );
}

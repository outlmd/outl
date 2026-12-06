/**
 * Desktop wiring for the shared navigation recorder.
 *
 * `[` / `]` (except on a journal with no zoom, where they step days)
 * and the mouse back / forward buttons walk the places the user has
 * been. The recorder (`@outl/shared/navigation`) observes
 * `appState`, and `createLocationOpener` reopens an entry; this module
 * says what "where I am" is on the desktop and wires the mouse buttons.
 */
import type { PageView } from "@outl/shared/api/types";
import {
  createLocationOpener,
  createNavRecorder,
  navLocationEq,
  type NavLocation,
  type NavRecorder,
} from "@outl/shared/navigation";

import { resetForNavigation } from "./page-change";
import { markHistoryArrival, streamLocationSlug } from "./stream-nav";
import { appState, setAppState } from "./store";

export function currentLocation(): NavLocation | null {
  const page = appState.page;
  if (!page) return null;
  return {
    kind: page.kind === "journal" ? "journal" : "page",
    // In the journal stream "where I am" is the day it was entered on, not
    // whichever day has focus: moving focus is not a place change.
    slug: streamLocationSlug() ?? page.slug,
    focusBlockId: appState.focusBlockId,
  };
}

export function createDesktopNav(applyView: (view: PageView) => void): NavRecorder {
  return createNavRecorder<NavLocation>({
    location: currentLocation,
    eq: navLocationEq,
    open: createLocationOpener({
      apply: (view) => {
        resetForNavigation();
        // A stream mounted by this reopen gives focus back to its old day.
        markHistoryArrival(view.page.slug, () => applyView(view));
      },
      setFocus: (id) => setAppState("focusBlockId", id),
    }),
  });
}

let active: NavRecorder | null = null;

/** The shell's recorder, for the few readers outside the handler map. */
export function navRecorder(): NavRecorder | null {
  return active;
}

export function setNavRecorder(nav: NavRecorder | null): void {
  active = nav;
}

/** Run `fn` without filing a history visit: a programmatic move, not the user going. */
export function inNav(fn: () => void): void {
  if (active) active.suppress(fn);
  else fn();
}

/**
 * Mouse back / forward buttons (`MouseEvent.button` 3 / 4), the browser
 * convention. Returns the cleanup.
 */
export function installMouseNav(nav: () => NavRecorder | null): () => void {
  const onMouseUp = (e: MouseEvent) => {
    if (e.button !== 3 && e.button !== 4) return;
    e.preventDefault();
    const n = nav();
    if (!n) return;
    void (e.button === 3 ? n.back() : n.forward());
  };
  window.addEventListener("mouseup", onMouseUp);
  return () => window.removeEventListener("mouseup", onMouseUp);
}

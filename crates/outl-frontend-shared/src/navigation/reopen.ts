/**
 * How a GUI client reopens a history entry: the `open` both clients hand
 * to `createNavRecorder`.
 *
 * One owner because the two copies had already drifted on the one rule
 * that matters, "does this entry still open": the desktop shipped every
 * page in the workspace over IPC on each `[`, the phone trusted
 * `resolveRef`, whose last rung is a case-insensitive title match and so
 * can answer with a *different* page.
 */
import { openJournalFor, openPageBySlug, resolveRef } from "../api/commands";
import type { PageView } from "../api/types";
import type { NavLocation } from "./nav-recorder";

export interface ReopenDeps {
  /** The client's navigation opener: drops the old view state, then applies. */
  apply: (view: PageView) => void;
  setFocus: (id: string | null) => void;
}

/**
 * Back must never create a page, and `open_page_by_slug` creates a missing
 * one. A journal day always reopens, as every journal path seeds it.
 */
async function stillOpens(target: NavLocation): Promise<boolean> {
  if (target.kind === "journal") return true;
  return (await resolveRef(target.slug))?.slug === target.slug;
}

export function createLocationOpener(deps: ReopenDeps) {
  return async (target: NavLocation, current: NavLocation | null): Promise<boolean> => {
    if (current && current.kind === target.kind && current.slug === target.slug) {
      deps.setFocus(target.focusBlockId);
      return true;
    }
    try {
      if (!(await stillOpens(target))) return false;
      const view =
        target.kind === "journal"
          ? await openJournalFor(target.slug)
          : await openPageBySlug(target.slug);
      deps.apply(view);
      // After the apply: a page switch clears the zoom, so it lands last.
      deps.setFocus(target.focusBlockId);
      return true;
    } catch (e) {
      console.warn("nav: could not reopen", target.slug, e);
      return false;
    }
  };
}

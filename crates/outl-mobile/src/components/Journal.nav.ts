/**
 * Back / forward over visited locations (day, page, zoom).
 *
 * The recorder watches `view()` + `focusBlockId()`, so no call site that
 * opens a page needs to know history exists. The stack rule and how an
 * entry reopens are `@outl/shared/navigation`; this file says where the
 * phone keeps its location.
 *
 * Must be created from inside the `Journal` component body (the recorder
 * arms a Solid effect).
 */

import type { PageView } from "@outl/shared/api/types";
import {
  createLocationOpener,
  createNavRecorder,
  navLocationEq,
  type NavLocation,
  type NavRecorder,
} from "@outl/shared/navigation";

export interface JournalNavDeps {
  view: () => PageView | null;
  focusBlockId: () => string | null;
  /** The navigation opener (drops zoom + selection), never `applyView`. */
  openView: (v: PageView) => void;
  setFocusBlockId: (id: string | null) => void;
}

export function createJournalNav(deps: JournalNavDeps) {
  return createNavRecorder<NavLocation>({
    location: () => {
      const v = deps.view();
      if (!v) return null;
      return {
        kind: v.page.kind,
        slug: v.page.slug,
        focusBlockId: deps.focusBlockId(),
      };
    },
    eq: navLocationEq,
    open: createLocationOpener({ apply: deps.openView, setFocus: deps.setFocusBlockId }),
  });
}

/** The chrome's history props, as getters so Solid keeps them reactive. */
export function navChromeProps(nav: NavRecorder) {
  return {
    get canBack() {
      return nav.canBack();
    },
    get canForward() {
      return nav.canForward();
    },
    onBack: () => void nav.back(),
    onForward: () => void nav.forward(),
  };
}

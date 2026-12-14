/**
 * Keeps a plugin page view's frame on the document the host gave it.
 *
 * CSP has no usable `navigate-to` (no browser ships it), so a sandboxed
 * `srcdoc` frame can still send itself elsewhere with `location`, a meta
 * refresh or a link. A frame drawn from `srcdoc` loads once per srcdoc, so a
 * second `load` of the same srcdoc means it left (or reloaded itself). The
 * first time the original srcdoc is put back; the next time the frame gets a
 * script-free notice, so a plugin that navigates on every load cannot loop.
 *
 * The sandbox is untouched: this is a second layer, not a replacement.
 */

import { PAGE_VIEW_CSP_META } from "./page-view-csp";

/** What the frame shows after it escaped twice: no script, so it cannot loop. */
export const PAGE_VIEW_BLOCKED_DOC =
  `${PAGE_VIEW_CSP_META}<p>This view tried to open another address and was stopped.</p>`;

export interface PageViewFrameGuardOptions {
  onEscape?: (outcome: "restored" | "blocked") => void;
}

/** Installs the guard on `frame`; the returned function removes it. */
export function guardPageViewFrame(
  frame: HTMLIFrameElement,
  opts: PageViewFrameGuardOptions = {},
): () => void {
  // The srcdoc whose load was accepted; `undefined` until the first load.
  let accepted: string | null | undefined;
  let restoresLeft = 1;
  let restoring = false;

  const onLoad = () => {
    const current = frame.getAttribute("srcdoc");
    if (restoring || current !== accepted) {
      // New content from the host, or the load of our own restore.
      if (current !== accepted) restoresLeft = 1;
      accepted = current;
      restoring = false;
      return;
    }
    if (restoresLeft > 0) {
      restoresLeft -= 1;
      restoring = true;
      // Setting the attribute re-navigates even to the same value.
      frame.setAttribute("srcdoc", accepted ?? "");
      opts.onEscape?.("restored");
      return;
    }
    frame.setAttribute("srcdoc", PAGE_VIEW_BLOCKED_DOC);
    opts.onEscape?.("blocked");
  };

  frame.addEventListener("load", onLoad);
  return () => frame.removeEventListener("load", onLoad);
}

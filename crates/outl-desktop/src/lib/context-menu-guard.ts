/**
 * The webview's own right-click menu, kept off everything but text fields.
 *
 * WKWebView and WebView2 answer a right-click with Reload, Inspect and
 * Look Up, which is a web page's menu, not an app's. A capture-phase
 * listener on `window` cancels it, so the OS menus this client opens
 * (`lib/native-menu.ts`) are the only ones the user sees.
 *
 * This is the **only** place that calls `preventDefault` on a
 * `contextmenu`. Components open their menu and leave the event alone,
 * so one rule decides when the webview's menu may show:
 *
 * - **In a text field** it stays: spelling suggestions, Cut / Copy /
 *   Paste and Look Up are what a user expects there.
 * - **In a dev build, Alt+right-click** reaches Inspect, and the event
 *   stops here so no app menu opens over the inspector's.
 *
 * It never calls `stopPropagation` otherwise, so the app's own handlers
 * still see the event.
 *
 * Cancelling the webview's menu also takes its Copy away, so when no app
 * menu opened for the event and the user right-clicked text they had
 * selected in an `.outl-selectable` element (an error toast, a backlink
 * row), the guard opens the OS menu with the predefined Copy row itself.
 * It listens on `window` in the bubble phase, after Solid's delegated
 * handlers on `document` have had their turn.
 */

import { nativeMenuRequests, openNativeMenu } from "./native-menu";
import { setAppState } from "./store";

/** A target whose right-click belongs to the webview's text menu. */
export function isTextFieldTarget(target: EventTarget | null): boolean {
  return (
    target instanceof HTMLTextAreaElement ||
    target instanceof HTMLInputElement ||
    (target instanceof HTMLElement && target.isContentEditable)
  );
}

/**
 * Install the guard on `window` in the capture phase. Returns the
 * cleanup. The app passes `import.meta.env.DEV` as `dev`.
 */
export function installContextMenuGuard(opts: { dev: boolean }): () => void {
  const menusBefore = new WeakMap<Event, number>();
  const onContextMenu = (e: MouseEvent) => {
    if (opts.dev && e.altKey) {
      e.stopPropagation();
      return;
    }
    if (isTextFieldTarget(e.target)) return;
    e.preventDefault();
    menusBefore.set(e, nativeMenuRequests());
  };
  const offerCopy = (e: MouseEvent) => {
    // No entry (the guard let the event through) never equals a count.
    if (menusBefore.get(e) !== nativeMenuRequests()) return;
    if (!selectionInSelectable(e.target)) return;
    openNativeMenu([{ predefined: "Copy" }]).catch((err: unknown) =>
      setAppState("lastError", err instanceof Error ? err.message : String(err)),
    );
  };
  window.addEventListener("contextmenu", onContextMenu, { capture: true });
  window.addEventListener("contextmenu", offerCopy);
  return () => {
    window.removeEventListener("contextmenu", onContextMenu, { capture: true });
    window.removeEventListener("contextmenu", offerCopy);
  };
}

/** Does the current selection hold text inside the `.outl-selectable`
 *  element the right-click landed in? */
function selectionInSelectable(target: EventTarget | null): boolean {
  const host = target instanceof Element ? target.closest(".outl-selectable") : null;
  const sel = window.getSelection();
  if (!host || !sel || sel.rangeCount === 0 || sel.isCollapsed) return false;
  for (let i = 0; i < sel.rangeCount; i++) {
    if (sel.getRangeAt(i).intersectsNode(host)) return true;
  }
  return false;
}

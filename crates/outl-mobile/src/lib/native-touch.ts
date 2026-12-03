/**
 * The webview's touch behaviour, cut back to what a native app does.
 *
 * A long-press on text in a WKWebView or an Android WebView opens the
 * system's selection callout, and it races the app's own hold
 * (`lib/long-press.ts`): the user gets the loupe or "Copy | Look Up" on
 * a journal title instead of the page's menu. The CSS baseline
 * (`@outl/shared/native/styles`) stops the selection; this stops the
 * callout, which the selection rules do not reach on Android.
 *
 * Fields are the exception on purpose: inside a textarea the long-press
 * is select, the loupe and Paste, and taking that away would make the
 * editor worse than a plain notes app.
 */

const TEXT_FIELD = 'textarea, input, [contenteditable]:not([contenteditable="false"])';

/** Does `target` sit in something the user types into? */
export function isTextField(target: EventTarget | null): boolean {
  if (!target || typeof (target as Element).closest !== "function") return false;
  return (target as Element).closest(TEXT_FIELD) !== null;
}

function refuseCallout(e: Event) {
  if (isTextField(e.target)) return;
  e.preventDefault();
}

/** iOS paints `:active` only once some touch listener exists on the page. */
function noop() {}

/**
 * Install both listeners on `doc`. Returns the uninstall, for tests;
 * the app installs once at boot and never removes them.
 */
export function installNativeTouch(doc: Document): () => void {
  doc.addEventListener("contextmenu", refuseCallout);
  doc.addEventListener("touchstart", noop, { passive: true });
  return () => {
    doc.removeEventListener("contextmenu", refuseCallout);
    doc.removeEventListener("touchstart", noop);
  };
}

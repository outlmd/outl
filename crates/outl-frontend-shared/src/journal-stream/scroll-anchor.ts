/**
 * Keep one element where the user sees it while the DOM around it changes.
 *
 * `overflow-anchor` is not enough: WKWebView ignores it, and the browsers
 * that honour it pick their own anchor, which is not the block the user
 * just clicked. The caller names the anchor, we measure its offset inside
 * the scroller before and after `mutate`, and correct `scrollTop` by the
 * difference.
 */

export type AnchorSource = HTMLElement | (() => HTMLElement | null);

const resolve = (src: AnchorSource): HTMLElement | null => (typeof src === "function" ? src() : src);

const offsetIn = (scroller: HTMLElement, el: HTMLElement) =>
  el.getBoundingClientRect().top - scroller.getBoundingClientRect().top;

/**
 * Run `mutate`, then restore `anchor`'s offset inside `scroller`.
 *
 * `after` resolves the anchor again when `mutate` replaces the element
 * (a focus swap turns a preview row into a live one). Without it the
 * original element is reused if it is still attached. A vanished anchor
 * skips the correction rather than guessing.
 */
export async function preserveScrollAnchor(
  scroller: HTMLElement,
  anchor: AnchorSource,
  mutate: () => void | Promise<void>,
  after?: AnchorSource,
): Promise<void> {
  const el = resolve(anchor);
  const before = el ? offsetIn(scroller, el) : null;
  await mutate();
  if (before === null) return;
  const next = after ? resolve(after) : el && scroller.contains(el) ? el : null;
  if (!next) return;
  const drift = offsetIn(scroller, next) - before;
  // Under a pixel is rounding between a spacer's stored height and the
  // section it stood for; a `scrollTop` write mid-fling stops iOS momentum.
  if (Math.abs(drift) >= 1) scroller.scrollTop += drift;
}

/** The row for block `id`: the live one when a day is focused, else its preview twin. */
export function findBlockAnchor(root: ParentNode, id: string): HTMLElement | null {
  const esc = (v: string) => (typeof CSS !== "undefined" && CSS.escape ? CSS.escape(v) : v.replace(/"/g, '\\"'));
  return (
    root.querySelector<HTMLElement>(`[data-block-id="${esc(id)}"]`) ??
    root.querySelector<HTMLElement>(`[data-stream-block-id="${esc(id)}"]`)
  );
}

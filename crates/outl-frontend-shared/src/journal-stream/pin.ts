/**
 * The pinned day header of the journal stream.
 *
 * Each day's heading is `position: sticky; top: 0` inside its own day
 * section (`.outl-stream-pin`, `polish/styles.css`), so the section bounds
 * the stick and the next day's heading pushes the previous one off. A
 * pinned heading covers the top of the scroller, so anything the scroller
 * is asked to reveal (`scrollIntoView`, keyboard motion) has to stop below
 * it: rows carry `scroll-margin-top: calc(var(--outl-stream-pin) + 1rem)`
 * (on the rows, like `.outl-cursor-room`, because that is the form engines
 * agree on) and that variable is the measured height of the heading.
 *
 * Measured rather than fixed because the heading's height is the client's
 * type scale plus its own padding, and a constant here would drift from
 * both the first time either changed.
 */

/** Custom property on the scroller: the height the pinned heading covers. */
export const STREAM_PIN_VAR = "--outl-stream-pin";
/** Marks the sticky unit of a day. */
export const STREAM_PIN_ATTR = "data-stream-pin";
/** Put on the scroller while a stream is mounted in it; the CSS keys on it. */
export const STREAM_SCROLLER_CLASS = "outl-stream-scroller";

/** Whole pixels, never negative: a fractional pad would leave a 1px sliver of row under the heading. */
export function pinOffset(height: number): number {
  return Number.isFinite(height) && height > 0 ? Math.ceil(height) : 0;
}

/** The pin height published on `root`, in px; 0 when nothing is pinned. */
export function readStreamPin(root: HTMLElement | null | undefined): number {
  const v = parseFloat(root?.style.getPropertyValue(STREAM_PIN_VAR) ?? "");
  return Number.isFinite(v) && v > 0 ? v : 0;
}

/**
 * Is a row hidden from the reader? `box` is the scroller's visible box and
 * `pin` the height of the heading stuck over its top. A row under the
 * heading, even half of it, is as unseen as one scrolled off: with a pin
 * the row's top has to clear the heading, without one only a row wholly
 * above the box is gone.
 */
export function needsReveal(
  rect: { top: number; bottom: number },
  box: { top: number; bottom: number },
  pin: number,
): boolean {
  if (rect.top > box.bottom) return true;
  return pin > 0 ? rect.top < box.top + pin : rect.bottom < box.top;
}

/** Write the current heading height onto the scroller, only when it changed. */
export function syncStreamPin(root: HTMLElement): void {
  const unit = root.querySelector<HTMLElement>(`[${STREAM_PIN_ATTR}]`);
  const next = `${pinOffset(unit?.getBoundingClientRect().height ?? 0)}px`;
  if (root.style.getPropertyValue(STREAM_PIN_VAR) !== next) root.style.setProperty(STREAM_PIN_VAR, next);
}

/**
 * Mark `root` as a stream scroller and keep its pin offset current.
 * Returns the cleanup, which leaves the scroller as it was found.
 */
export function installStreamPin(root: HTMLElement): () => void {
  root.classList.add(STREAM_SCROLLER_CLASS);
  syncStreamPin(root);
  return () => {
    root.classList.remove(STREAM_SCROLLER_CLASS);
    root.style.removeProperty(STREAM_PIN_VAR);
  };
}

/**
 * How a peer reload reaches the journal stream.
 *
 * The reload (`Journal.boot`'s `pullAndReload`) lives above the stream
 * component and must not import its state, so the mounted stream registers
 * one hook here and the reload calls it. "The stream is mounted" is exactly
 * "the hook is set".
 */

let hook: ((focusedSlug: string) => void) | null = null;

/** Register (or, with `null`, clear) the mounted stream's refresh. */
export function setStreamReloadHook(next: ((focusedSlug: string) => void) | null): void {
  hook = next;
}

/** A reload landed; `focusedSlug` is the page it reopened. No-op with no stream. */
export function notifyStreamReload(focusedSlug: string): void {
  hook?.(focusedSlug);
}

/**
 * "Is the visual viewport still moving?", for the one thing that must not
 * happen during it: loading a batch of days.
 *
 * Raising or dropping the iOS keyboard animates `visualViewport` for a few
 * hundred milliseconds. A batch that lands in the middle of it re-lays-out
 * the page under a viewport that is itself changing, which is the jump a
 * user sees right after tapping into a block. The batch waits instead.
 *
 * Without a `visualViewport` (a plain browser, a test) nothing ever moves,
 * so the wait is zero.
 */
export function createViewportSettle(quietMs = 200) {
  const vv = typeof window === "undefined" ? undefined : (window.visualViewport ?? undefined);
  let lastMove = Number.NEGATIVE_INFINITY;
  const onMove = () => {
    lastMove = Date.now();
  };
  vv?.addEventListener("resize", onMove);

  return {
    /** Resolves once the viewport has been quiet for `quietMs`. */
    whenSettled(): Promise<void> {
      return new Promise((resolve) => {
        const check = () => {
          const left = lastMove + quietMs - Date.now();
          if (left <= 0) resolve();
          else setTimeout(check, left);
        };
        check();
      });
    },
    dispose() {
      vv?.removeEventListener("resize", onMove);
    },
  };
}

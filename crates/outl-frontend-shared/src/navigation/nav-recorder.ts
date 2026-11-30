/**
 * Records navigation by **observing the location**, not by instrumenting
 * call sites.
 *
 * The desktop has ~20 places that swap the view and ~7 that write
 * `focusBlockId`; instrumenting each is tomorrow's drift. Instead a client
 * hands the recorder a `location()` accessor and the recorder commits a
 * history entry when it changes. Recording is deferred to a microtask and
 * compares against the last *committed* location, so the intermediate
 * states of one navigation (`resetForNavigation` zeroing `focusBlockId`
 * before `applyView` lands, the page-change effect clearing zoom) collapse
 * into one entry. A reload that keeps the location (peer sync, quick
 * capture) never records: nothing changed.
 *
 * The stack rule itself is `NavHistory`, mirrored from Rust.
 */
import { createEffect, createSignal, untrack } from "solid-js";
import { createNavHistory } from "./nav-history";

/** What a GUI client considers "where the user is". */
export interface NavLocation {
  kind: "journal" | "page";
  slug: string;
  /** Zoomed block, or `null` for the whole page. */
  focusBlockId: string | null;
}

export function navLocationEq(a: NavLocation, b: NavLocation): boolean {
  return (
    a.kind === b.kind && a.slug === b.slug && a.focusBlockId === b.focusBlockId
  );
}

export interface NavRecorderOptions<L> {
  /** Tracked. `null` while nothing is open; null never records. */
  location: () => L | null;
  eq: (a: L, b: L) => boolean;
  /**
   * Navigate to `target`. Resolve `true` once the location is applied,
   * `false` when the entry can no longer be opened (page deleted): the
   * recorder drops it and tries the next. Must never create a page.
   */
  open: (target: L, current: L | null) => Promise<boolean>;
}

export interface NavRecorder {
  canBack(): boolean;
  canForward(): boolean;
  /** Resolves `true` when a location was restored. */
  back(): Promise<boolean>;
  forward(): Promise<boolean>;
  /**
   * Forget the trail (workspace switch). The location current at the next
   * microtask becomes the baseline, so call it in the same tick as the
   * switch or after it.
   */
  clear(): void;
  /**
   * Run a location change that is not a navigation (stale-zoom self-heal).
   * Changes made by `fn` are adopted as the baseline without an entry.
   */
  suppress(fn: () => void): void;
}

export function createNavRecorder<L>(
  opts: NavRecorderOptions<L>,
): NavRecorder {
  const history = createNavHistory<L>(opts.eq);
  const [version, bump] = createSignal(0, { equals: false });
  let committed: L | null = null;
  let restoring = false;
  let suppressing = false;
  let pending = false;

  const commit = () => {
    pending = false;
    if (restoring) return;
    const cur = untrack(opts.location);
    if (cur === null) return;
    if (suppressing || committed === null) {
      suppressing = false;
      committed = cur;
      return;
    }
    if (opts.eq(committed, cur)) return;
    history.visit(committed, cur);
    committed = cur;
    bump(0);
  };

  const schedule = () => {
    if (pending) return;
    pending = true;
    queueMicrotask(commit);
  };

  createEffect(() => {
    opts.location();
    schedule();
  });

  const step = async (dir: "back" | "forward"): Promise<boolean> => {
    if (restoring) return false;
    const current = untrack(opts.location) ?? committed;
    if (current === null) return false;
    restoring = true;
    try {
      for (;;) {
        const target =
          dir === "back" ? history.back(current) : history.forward(current);
        if (target === undefined) return false;
        const ok = await opts.open(target, current);
        if (ok) {
          committed = untrack(opts.location) ?? target;
          return true;
        }
        // The move stashed `current` on the opposite stack; the entry did
        // not open, so undo that and try the next one.
        if (dir === "back") history.dropForward();
        else history.dropBack();
      }
    } finally {
      restoring = false;
      bump(0);
    }
  };

  return {
    canBack: () => (version(), history.canBack()),
    canForward: () => (version(), history.canForward()),
    back: () => step("back"),
    forward: () => step("forward"),
    clear() {
      history.clear();
      committed = null;
      bump(0);
      schedule();
    },
    suppress(fn) {
      // The flag is consumed by the next commit, never by a timer: called
      // from inside an effect (the desktop's stale-zoom heal), Solid runs
      // the location effect only after the caller's run, so a reset queued
      // here would land before the commit and record the heal.
      suppressing = true;
      try {
        fn();
      } finally {
        schedule();
      }
    },
  };
}

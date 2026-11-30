/**
 * Back / forward stacks over visited locations — a **declared mirror** of
 * `outl_actions::NavHistory` (`crates/outl-actions/src/nav_history.rs`),
 * which owns the rule.
 *
 * The rule: `visit(from, to)` pushes `from` on `back` and clears `forward`
 * (a new navigation branches history), no-op when `from == to`, skips the
 * push when `from` already tops `back`. `back` / `forward` move the
 * current location onto the opposite stack.
 *
 * Both sides run `crates/outl-actions/tests/fixtures/nav_history_scenarios.json`
 * (`nav-history.parity.test.ts` here), so a drift fails in either language.
 * The instance is per-client UI state; only the rule is shared.
 */

/** Mirror of `DEFAULT_NAV_CAP`. */
export const DEFAULT_NAV_CAP = 100;

export interface NavHistory<T> {
  visit(from: T, to: T): void;
  back(current: T): T | undefined;
  forward(current: T): T | undefined;
  dropBack(): T | undefined;
  dropForward(): T | undefined;
  canBack(): boolean;
  canForward(): boolean;
  clear(): void;
  /** Oldest first. A copy, so a test can compare without aliasing. */
  backEntries(): T[];
  forwardEntries(): T[];
}

export function createNavHistory<T>(
  eq: (a: T, b: T) => boolean,
  cap: number = DEFAULT_NAV_CAP,
): NavHistory<T> {
  let back: T[] = [];
  let forward: T[] = [];

  const pushCapped = (stack: T[], item: T) => {
    stack.push(item);
    if (stack.length > cap) stack.shift();
  };

  return {
    visit(from, to) {
      if (eq(from, to)) return;
      const top = back[back.length - 1];
      if (back.length === 0 || !eq(top as T, from)) pushCapped(back, from);
      forward = [];
    },
    back(current) {
      if (back.length === 0) return undefined;
      const target = back.pop() as T;
      pushCapped(forward, current);
      return target;
    },
    forward(current) {
      if (forward.length === 0) return undefined;
      const target = forward.pop() as T;
      pushCapped(back, current);
      return target;
    },
    dropBack: () => back.pop(),
    dropForward: () => forward.pop(),
    canBack: () => back.length > 0,
    canForward: () => forward.length > 0,
    clear() {
      back = [];
      forward = [];
    },
    backEntries: () => [...back],
    forwardEntries: () => [...forward],
  };
}

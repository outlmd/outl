/**
 * The one way the shared prefs reach `localStorage`.
 *
 * Per-device view state (the journal stream switch, the section folds)
 * lives here, never in an `Op` and never in `config.toml`: two devices
 * disagreeing about their own scroll or fold state is not a conflict to
 * reconcile (root `CLAUDE.md` invariant 7).
 */
export type PrefStore = Pick<Storage, "getItem" | "setItem">;

/** `localStorage`, or `null` when it is absent or throws on access. */
export function safeStore(): PrefStore | null {
  try {
    return typeof localStorage === "undefined" ? null : localStorage;
  } catch {
    return null;
  }
}

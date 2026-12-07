/**
 * The one way the shared prefs reach `localStorage`.
 *
 * Per-device view state (the journal stream switch) lives here, never in an
 * `Op` and never in `config.toml`: two devices disagreeing about their own
 * scroll position is not a conflict to reconcile. State that should follow
 * the user (the section folds, the backlinks filter and order) is the
 * opposite case and goes through the op log (RFC 0683, root `CLAUDE.md`
 * invariant 7).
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

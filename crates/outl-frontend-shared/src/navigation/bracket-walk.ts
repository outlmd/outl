/**
 * What `[` / `]` walk from where the user stands: journal days on a
 * journal with no zoom, the navigation history anywhere else.
 *
 * A declared mirror of `outl_actions::BracketWalk::at`, which owns the
 * rule and its reasoning; both read
 * `crates/outl-actions/tests/fixtures/bracket_walk_cases.json`.
 */
export type BracketWalk = "days" | "history";

export function bracketWalk(journal: boolean, zoomed: boolean): BracketWalk {
  return journal && !zoomed ? "days" : "history";
}

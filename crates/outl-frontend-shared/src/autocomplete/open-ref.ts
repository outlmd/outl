/**
 * Is the caret inside a `[[` / `((` ref the user is still typing?
 *
 * Its own file because two triggers ask it from two files, and
 * `index.ts` re-exports `slash.ts`: holding the answer in either one
 * would make the other import back across that edge.
 */

/**
 * The `[[` / `((` ref the caret sits inside, or `null`.
 *
 * One owner for "is the caret inside a bracketed ref", because every
 * openerless trigger asks it: `detectRefContext`'s page/block context,
 * its two pre-passes (`#`, `@`) deciding whether to stand down, and
 * `detectSlashContext`.
 *
 * A bracketed ref outranks all of those. `#` inside `[[Issue #42` is
 * part of a page title, and a tag pre-pass that claimed it spliced
 * from the `#` instead of the `[[` — turning `[[Issue #42` into
 * `[[Issue #deep-work]]` and making any page whose title holds a `#`
 * after a space impossible to complete. A `/` after a space is the
 * same trap one trigger over: `[[Read / Watch` is a title, and a slash
 * menu over it runs a command where the user meant to pick a page.
 */
export function openRefAt(
  value: string,
  selection: number,
): { kind: "page" | "block"; openIndex: number } | null {
  for (let i = selection - 1; i >= 1; i -= 1) {
    const pair = value.slice(i - 1, i + 1);
    if (pair === "]]" || pair === "))") return null;
    if (value[i] === "\n") return null;
    if (pair === "[[") return { kind: "page", openIndex: i - 1 };
    if (pair === "((") return { kind: "block", openIndex: i - 1 };
  }
  return null;
}

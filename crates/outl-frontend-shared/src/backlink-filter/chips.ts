/**
 * What a filter chip looks like and says, for every client that draws one.
 *
 * Tokens are `--color-outl-*` only (root `CLAUDE.md` invariant 13). The
 * desktop's `bg-selected` / `text-selected-fg` are an alias that the phone
 * does not declare, so an include chip written with them would paint with no
 * fill there. The exclude chip is deliberately neutral: its polarity is the
 * "not " text marker, and `destructive` is reserved for "cannot be undone"
 * (`DESIGN.md`), which an exclude chip is not: one × undoes it.
 */
import type { BacklinkFilterClause } from "../api/backlinks";

export type FilterChipState = "off" | "on" | "exclude";

const CHIP_BASE = "rounded-full px-2.5 py-0.5";

export function filterChipClass(state: FilterChipState): string {
  switch (state) {
    case "on":
      return `${CHIP_BASE} bg-(--color-outl-accent) text-(--color-outl-accent-fg)`;
    case "exclude":
      return `${CHIP_BASE} border border-(--color-outl-border)`;
    case "off":
      return `${CHIP_BASE} opacity-70 hover:opacity-100`;
  }
}

/** What a chip says: the page's label (or slug), or the quoted text query. */
export function clauseLabel(c: BacklinkFilterClause): string {
  return c.facet.kind === "page" ? c.facet.label || c.facet.slug : `"${c.facet.query}"`;
}

/**
 * The Backlinks header's count, the one owner for both clients: `"3"`, or
 * `"3 of 12"` while a filter narrows it. `total` is clamped up to `shown`
 * so a stale total never reads as "5 of 2".
 */
export function backlinksCountOf(shown: number, total: number, filtered: boolean): string {
  return filtered ? `${shown} of ${Math.max(total, shown)}` : String(shown);
}

/** A filter that hides every row. Both clients show this, never "No backlinks yet.". */
export const NO_BACKLINKS_MATCH =
  "No backlinks match these filters. Remove a filter above to see more.";

/** The toast after a × on the phone, whose Undo is the only way back. */
export const FILTER_REMOVED = "Filter removed.";

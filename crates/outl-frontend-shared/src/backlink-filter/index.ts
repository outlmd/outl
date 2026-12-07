/**
 * Pure clause edits for the backlinks filter.
 *
 * No matching decisions live here: what a clause matches is
 * `outl_actions::backlinks_filter`, which also normalizes whatever this
 * module hands it. These helpers only build the next `BacklinkFilter` a
 * client sends to `set_backlinks_filter`.
 */
import type {
  BacklinkFacet,
  BacklinkFilter,
  BacklinkFilterClause,
  BacklinkFilterFacet,
} from "../api/backlinks";

export const EMPTY_BACKLINK_FILTER: BacklinkFilter = { clauses: [] };

/** A page clause from a popover candidate; carries the `page_id` so a rename keeps it. */
export function pageClause(f: BacklinkFacet, exclude: boolean): BacklinkFilterClause {
  return {
    facet: { kind: "page", slug: f.slug, label: f.label, page_id: f.page_id },
    exclude,
  };
}

/** Same thing being filtered on: page by id when both have one, else slug; text by query. */
export function sameTarget(a: BacklinkFilterFacet, b: BacklinkFilterFacet): boolean {
  if (a.kind === "text" || b.kind === "text") {
    return a.kind === "text" && b.kind === "text" && a.query === b.query;
  }
  if (a.page_id && b.page_id) return a.page_id === b.page_id;
  return a.slug === b.slug;
}

/** Replace the clause on the same target in place, else append. */
export function withClause(f: BacklinkFilter, c: BacklinkFilterClause): BacklinkFilter {
  const at = f.clauses.findIndex((x) => sameTarget(x.facet, c.facet));
  if (at < 0) return { clauses: [...f.clauses, c] };
  return { clauses: f.clauses.map((x, i) => (i === at ? c : x)) };
}

/** Same target and polarity removes the clause; anything else is {@link withClause}. */
export function toggleClause(f: BacklinkFilter, c: BacklinkFilterClause): BacklinkFilter {
  const at = f.clauses.findIndex(
    (x) => sameTarget(x.facet, c.facet) && x.exclude === c.exclude,
  );
  if (at >= 0) return withoutClause(f, at);
  return withClause(f, c);
}

export function withoutClause(f: BacklinkFilter, index: number): BacklinkFilter {
  return { clauses: f.clauses.filter((_, i) => i !== index) };
}

/** What a chip says: the page's label (or slug), or the quoted text query. */
export function clauseLabel(c: BacklinkFilterClause): string {
  return c.facet.kind === "page" ? c.facet.label || c.facet.slug : `"${c.facet.query}"`;
}

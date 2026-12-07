import { describe, expect, it } from "vitest";

import type { BacklinkFacet, BacklinkFilter, BacklinkFilterClause } from "../api/backlinks";
import {
  EMPTY_BACKLINK_FILTER,
  NO_BACKLINKS_MATCH,
  backlinksCountOf,
  filterChipClass,
  clauseLabel,
  pageClause,
  sameTarget,
  toggleClause,
  withClause,
  withoutClause,
} from "./index";

const page = (slug: string, exclude = false, page_id: string | null = null): BacklinkFilterClause => ({
  facet: { kind: "page", slug, label: slug, page_id },
  exclude,
});
const text = (query: string, exclude = false): BacklinkFilterClause => ({
  facet: { kind: "text", query },
  exclude,
});

describe("backlink filter clause helpers", () => {
  it("with_clause_replaces_the_same_target_in_place", () => {
    const f: BacklinkFilter = { clauses: [page("a"), page("b"), text("x")] };
    const next = withClause(f, page("a", true));
    expect(next.clauses).toEqual([page("a", true), page("b"), text("x")]);
    expect(withClause(f, page("c")).clauses.at(-1)).toEqual(page("c"));
    expect(f.clauses.length).toBe(3);
  });

  it("toggle_clause_removes_the_same_polarity_and_flips_the_other", () => {
    const f: BacklinkFilter = { clauses: [page("a"), text("x")] };
    expect(toggleClause(f, page("a")).clauses).toEqual([text("x")]);
    expect(toggleClause(f, page("a", true)).clauses).toEqual([page("a", true), text("x")]);
    expect(toggleClause(EMPTY_BACKLINK_FILTER, text("y")).clauses).toEqual([text("y")]);
  });

  it("same_target_prefers_page_id", () => {
    expect(sameTarget(page("a", false, "1").facet, page("renamed", false, "1").facet)).toBe(true);
    expect(sameTarget(page("a", false, "1").facet, page("a", false, "2").facet)).toBe(false);
    expect(sameTarget(page("a", false, "1").facet, page("a", false, null).facet)).toBe(true);
    expect(sameTarget(page("a").facet, page("b").facet)).toBe(false);
    expect(sameTarget(text("x").facet, text("x").facet)).toBe(true);
    expect(sameTarget(text("x").facet, page("x").facet)).toBe(false);
  });

  it("without_clause_drops_by_index", () => {
    const f: BacklinkFilter = { clauses: [page("a"), page("b")] };
    expect(withoutClause(f, 0).clauses).toEqual([page("b")]);
    expect(withoutClause(f, 5).clauses).toEqual(f.clauses);
  });

  it("clause_label_falls_back_to_the_slug", () => {
    expect(clauseLabel({ facet: { kind: "page", slug: "ops", label: "Ops", page_id: null }, exclude: false })).toBe("Ops");
    expect(clauseLabel({ facet: { kind: "page", slug: "ops", label: "", page_id: null }, exclude: false })).toBe("ops");
    expect(clauseLabel(text("deploy prod"))).toBe('"deploy prod"');
  });

  it("page_clause_carries_the_page_id", () => {
    const facet: BacklinkFacet = {
      slug: "2026-11-20",
      page_id: "01J",
      label: "Nov 20th, 2026",
      is_journal: true,
      count: 41,
    };
    expect(pageClause(facet, true)).toEqual({
      facet: { kind: "page", slug: "2026-11-20", label: "Nov 20th, 2026", page_id: "01J" },
      exclude: true,
    });
  });

  it("count_reads_n_or_n_of_m", () => {
    expect(backlinksCountOf(3, 12, true)).toBe("3 of 12");
    expect(backlinksCountOf(3, 3, false)).toBe("3");
    expect(backlinksCountOf(5, 2, true)).toBe("5 of 5");
    expect(backlinksCountOf(3, 12, false)).toBe("3");
  });

  it("the_include_chip_uses_the_accent_pair_every_client_declares", () => {
    expect(filterChipClass("on")).toContain("bg-(--color-outl-accent) text-(--color-outl-accent-fg)");
    expect(filterChipClass("exclude")).toContain("border-(--color-outl-border)");
  });

  it("the_empty_sentence_is_one_constant", () => {
    expect(NO_BACKLINKS_MATCH).toBe(
      "No backlinks match these filters. Remove a filter above to see more.",
    );
  });
});

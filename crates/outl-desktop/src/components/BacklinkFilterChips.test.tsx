import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { setBacklinksFilter } from "@outl/shared/api/backlinks";
import type { BacklinkFilter, PageBacklinks } from "@outl/shared/api/backlinks";

vi.mock("@outl/shared/api/backlinks", () => ({
  setBacklinksFilter: vi.fn(),
  backlinkFacets: vi.fn().mockResolvedValue([]),
}));
vi.mock("@outl/shared/api/commands", () => ({
  pageBacklinks: vi.fn(),
  setBacklinksOrder: vi.fn(),
}));

import { backlinksFilter, resetBacklinksFilter, changeBacklinksFilter } from "../lib/backlinks-filter";
import { setAppState } from "../lib/store";
import { filterChipClass } from "../lib/chrome-classes";
import { BacklinksHeader } from "./BacklinksHeader";

const t = (query: string, exclude = false) => ({
  facet: { kind: "text" as const, query },
  exclude,
});

let dispose: (() => void) | undefined;
const flush = () => new Promise<void>((r) => setTimeout(r, 0));

function mount(filter: BacklinkFilter): HTMLElement {
  setAppState({
    page: { id: "open", slug: "project", title: "project", kind: "page" } as never,
    backlinks: [],
  });
  vi.mocked(setBacklinksFilter).mockImplementation(
    async (_slug, _base, f) =>
      ({
        backlinks: [],
        backlinks_order: "newest",
        backlinks_filter: structuredClone(f),
        saved_backlinks_filter: { clauses: [] },
        backlinks_total: 0,
        namespace_children: [],
        namespace_backlinks: [],
        namespace_backlinks_total: 0,
      }) as PageBacklinks,
  );
  const host = document.createElement("div");
  document.body.appendChild(host);
  dispose = render(() => <BacklinksHeader />, host);
  changeBacklinksFilter(filter);
  return host;
}

beforeEach(() => resetBacklinksFilter());
afterEach(async () => {
  await flush();
  dispose?.();
  dispose = undefined;
  vi.clearAllMocks();
  resetBacklinksFilter();
  setAppState({ page: null });
  document.body.innerHTML = "";
});

describe("the filter chips", () => {
  it("the_x_removes_its_clause_and_focus_moves_on", async () => {
    const host = mount({ clauses: [t("a"), t("b"), t("c")] });
    const xs = () => Array.from(host.querySelectorAll<HTMLElement>("[data-chip-remove]"));
    expect(xs()).toHaveLength(3);

    xs()[1].click();
    expect(backlinksFilter().clauses.map((c) => (c.facet.kind === "text" ? c.facet.query : ""))).toEqual(["a", "c"]);
    // Focus moves to the chip that took its place.
    expect(document.activeElement).toBe(xs()[1]);

    xs()[1].click();
    // The last chip went: the filter button takes focus.
    expect(xs()).toHaveLength(1);
    expect(document.activeElement).toBe(
      host.querySelector("[data-backlinks-filter-button]"),
    );
  });

  it("an_exclude_chip_differs_by_class_and_by_text", () => {
    const host = mount({ clauses: [t("keep"), t("drop", true)] });
    const [inc, exc] = Array.from(host.querySelectorAll<HTMLElement>("[data-backlink-chip]"));

    expect(inc.className).toContain(filterChipClass("on"));
    expect(exc.className).toContain(filterChipClass("exclude"));
    expect(inc.className).not.toBe(exc.className);
    expect(inc.textContent).not.toContain("not ");
    expect(exc.textContent).toContain("not ");
  });

  it("a_reply_with_the_same_clauses_keeps_the_focused_x_in_the_dom", async () => {
    const host = mount({ clauses: [t("a"), t("b"), t("c")] });
    await flush();
    const xs = () => Array.from(host.querySelectorAll<HTMLElement>("[data-chip-remove]"));
    xs()[0].click();
    const focused = xs()[0];
    expect(document.activeElement).toBe(focused);

    await flush();
    // The set's reply carries fresh, equal clause objects.
    expect(xs()[0]).toBe(focused);
    expect(document.activeElement).toBe(focused);
  });

  it("the_filter_and_order_buttons_sit_in_a_group_that_never_wraps", () => {
    const host = mount({ clauses: [t("a"), t("b"), t("c"), t("d")] });
    const group = host.querySelector<HTMLElement>("[data-backlinks-controls]");
    expect(group).not.toBeNull();
    expect(group?.className).toContain("shrink-0");
    expect(group?.className).not.toContain("flex-wrap");
    expect(group?.querySelector("[data-backlinks-filter-button]")).not.toBeNull();
    expect(group?.textContent).toMatch(/Newest|Oldest/);
    expect(group?.querySelector("[data-backlink-chip]")).toBeNull();
  });
});

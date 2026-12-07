/**
 * The filter popover: candidates fetched once on open, clauses built by
 * click, shift-click and Enter, and a keyboard that never leaks.
 */
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { backlinkFacets, setBacklinksFilter } from "@outl/shared/api/backlinks";
import type { BacklinkFacet, PageBacklinks } from "@outl/shared/api/backlinks";

vi.mock("@outl/shared/api/backlinks", () => ({
  setBacklinksFilter: vi.fn(),
  backlinkFacets: vi.fn(),
}));
vi.mock("@outl/shared/api/commands", () => ({
  pageBacklinks: vi.fn(),
  setBacklinksOrder: vi.fn(),
}));

import { resetBacklinksFilter, backlinksFilter } from "../lib/backlinks-filter";
import { appState, setAppState } from "../lib/store";
import { BacklinksHeader } from "./BacklinksHeader";

const facet = (slug: string, count: number, journal = false): BacklinkFacet => ({
  slug,
  page_id: `id-${slug}`,
  label: slug.toUpperCase(),
  is_journal: journal,
  count,
});

const FACETS = [facet("rust", 5), facet("python", 3), facet("2026-01-02", 2, true)];

function echo(): PageBacklinks {
  return {
    backlinks: [],
    backlinks_order: "newest",
    backlinks_filter: { clauses: [] },
    saved_backlinks_filter: { clauses: [] },
    backlinks_total: 0,
    namespace_children: [],
    namespace_backlinks: [],
    namespace_backlinks_total: 0,
  };
}

let dispose: (() => void) | undefined;
const flush = () => new Promise<void>((r) => setTimeout(r, 0));

function mount(): HTMLElement {
  setAppState({
    page: { id: "open", slug: "project", title: "project", kind: "page" } as never,
    backlinks: [],
    lastError: null,
  });
  const host = document.createElement("div");
  document.body.appendChild(host);
  dispose = render(() => <BacklinksHeader />, host);
  return host;
}

const button = (host: HTMLElement) =>
  host.querySelector<HTMLButtonElement>("[data-backlinks-filter-button]")!;
const popover = () =>
  document.querySelector<HTMLElement>("[data-backlink-filter-popover]");
const input = () => popover()!.querySelector<HTMLInputElement>("input")!;
const rows = () => Array.from(popover()!.querySelectorAll<HTMLElement>("[data-facet-row]"));

async function open(host: HTMLElement) {
  button(host).click();
  await flush();
}

function key(el: Element, k: string, init: KeyboardEventInit = {}) {
  const e = new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true, ...init });
  el.dispatchEvent(e);
  return e;
}

function type(el: HTMLInputElement, v: string) {
  el.value = v;
  el.dispatchEvent(new Event("input", { bubbles: true }));
}

beforeEach(() => {
  vi.mocked(backlinkFacets).mockResolvedValue(FACETS);
  vi.mocked(setBacklinksFilter).mockImplementation(async () => echo());
  resetBacklinksFilter();
});

afterEach(async () => {
  await flush();
  dispose?.();
  dispose = undefined;
  vi.clearAllMocks();
  resetBacklinksFilter();
  setAppState({ page: null });
  document.body.innerHTML = "";
});

describe("the filter popover", () => {
  it("facets_are_fetched_only_when_the_popover_opens", async () => {
    const host = mount();
    await flush();
    expect(backlinkFacets).not.toHaveBeenCalled();

    await open(host);
    expect(backlinkFacets).toHaveBeenCalledTimes(1);
    expect(backlinkFacets).toHaveBeenCalledWith("project");
    expect(rows()).toHaveLength(3);
    expect(rows()[0].textContent).toContain("RUST");
    expect(rows()[0].textContent).toContain("5");
  });

  it("shows_its_own_placeholder_while_loading", async () => {
    vi.mocked(backlinkFacets).mockReturnValueOnce(new Promise(() => {}));
    const host = mount();
    await open(host);
    expect(popover()!.textContent).toContain("Loading pages…");
    expect(appState.backlinksLoading).toBe(false);
  });

  it("enter_adds_a_text_include_and_shift_enter_an_exclude", async () => {
    const host = mount();
    await open(host);

    type(input(), "deadline");
    key(input(), "Enter");
    expect(backlinksFilter().clauses).toEqual([
      { facet: { kind: "text", query: "deadline" }, exclude: false },
    ]);
    expect(input().value).toBe("");

    type(input(), "draft");
    key(input(), "Enter", { shiftKey: true });
    expect(backlinksFilter().clauses[1]).toEqual({
      facet: { kind: "text", query: "draft" },
      exclude: true,
    });
  });

  it("a_blank_enter_adds_nothing", async () => {
    const host = mount();
    await open(host);
    type(input(), "   ");
    key(input(), "Enter");
    expect(backlinksFilter().clauses).toEqual([]);
    expect(setBacklinksFilter).not.toHaveBeenCalled();
  });

  it("click_includes_and_shift_click_excludes", async () => {
    const host = mount();
    await open(host);

    rows()[0].click();
    rows()[1].dispatchEvent(new MouseEvent("click", { bubbles: true, shiftKey: true }));

    const [a, b] = backlinksFilter().clauses;
    expect(a).toMatchObject({ facet: { kind: "page", slug: "rust", page_id: "id-rust" }, exclude: false });
    expect(b).toMatchObject({ facet: { kind: "page", slug: "python" }, exclude: true });
  });

  it("a_second_quick_click_sees_the_first", async () => {
    const host = mount();
    await open(host);
    rows()[0].click();
    rows()[1].click();
    expect(backlinksFilter().clauses).toHaveLength(2);
  });

  it("the_list_narrows_with_the_typed_words", async () => {
    const host = mount();
    await open(host);
    type(input(), "pyth");
    expect(rows().map((r) => r.textContent)).toEqual([expect.stringContaining("PYTHON")]);
  });

  it("escape_closes_and_returns_focus_to_the_button", async () => {
    const host = mount();
    await open(host);
    key(input(), "Escape");
    expect(popover()).toBeNull();
    expect(document.activeElement).toBe(button(host));
  });

  it("an_outside_mousedown_closes_without_stealing_focus", async () => {
    const host = mount();
    await open(host);
    document.body.dispatchEvent(new MouseEvent("mousedown", { bubbles: true }));
    expect(popover()).toBeNull();
  });

  it("arrows_walk_the_rows_and_enter_picks", async () => {
    const host = mount();
    await open(host);
    key(input(), "ArrowDown");
    expect(document.activeElement).toBe(rows()[0]);
    key(rows()[0], "ArrowDown");
    expect(document.activeElement).toBe(rows()[1]);
    key(rows()[1], "Enter", { shiftKey: true });
    expect(backlinksFilter().clauses[0]).toMatchObject({
      facet: { slug: "python" },
      exclude: true,
    });
  });

  it("keys_typed_in_the_popover_never_reach_the_dispatcher", async () => {
    const seen: string[] = [];
    const spy = (e: KeyboardEvent) => seen.push(e.key);
    window.addEventListener("keydown", spy);
    const host = mount();
    await open(host);

    key(input(), "j");
    key(input(), "Enter");
    key(input(), "ArrowDown");
    key(rows()[0], "ArrowDown");
    key(input(), "Escape");
    window.removeEventListener("keydown", spy);

    expect(seen).toEqual([]);
  });
});

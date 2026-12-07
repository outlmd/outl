/**
 * The Backlinks section's header under a fold and under a filter.
 *
 * The fold keeps the header, so the count is on screen when the rows are
 * not; the filter keeps the header and its chips even when nothing
 * matches, because an empty section the user cannot undo is the failure.
 * Neither may put the page in a load state (`UX.md` → Never block a
 * keystroke).
 */
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { setBacklinksFilter } from "@outl/shared/api/backlinks";
import { NO_BACKLINKS_MATCH } from "@outl/shared/backlink-filter";
import { resetSectionFolds } from "@outl/shared/section-fold";
import type { BacklinkFilter, PageBacklinks } from "@outl/shared/api/backlinks";
import type { Backlink, BlockNode } from "@outl/shared/api/types";

vi.mock("@outl/shared/api/backlinks", () => ({
  setBacklinksFilter: vi.fn(),
  backlinkFacets: vi.fn().mockResolvedValue([]),
}));
vi.mock("@outl/shared/api/commands", () => ({
  persistSectionFold: vi.fn(() => new Promise(() => {})),
  editBacklinkBlock: vi.fn(),
  listInsertCommands: vi.fn().mockResolvedValue([]),
  listTemplates: vi.fn().mockResolvedValue([]),
  openRef: vi.fn(),
  pageBacklinks: vi.fn(),
  pluginList: vi.fn().mockResolvedValue([]),
  resolveEmbeds: vi.fn().mockResolvedValue([]),
  resolvePageEmbeds: vi.fn().mockResolvedValue([]),
  searchBlocks: vi.fn().mockResolvedValue([]),
  searchEmojis: vi.fn().mockResolvedValue([]),
  searchPages: vi.fn().mockResolvedValue([]),
  searchPersons: vi.fn().mockResolvedValue([]),
  setBacklinksOrder: vi.fn(),
  toggleTodo: vi.fn(),
}));
vi.mock("@outl/shared/plugins/transformer-registry", () => ({
  runTransform: vi.fn(),
  transformerFor: vi.fn(() => null),
}));
vi.mock("@tauri-apps/plugin-clipboard-manager", () => ({ readText: vi.fn() }));

import { applyBacklinksReply } from "../lib/backlinks-fetch";
import {
  changeBacklinksFilter,
  resetBacklinksFilter,
} from "../lib/backlinks-filter";
import { appState, setAppState, setOutline } from "../lib/store";
import { InlineBacklinks } from "./InlineBacklinks";

const SOURCE = { id: "src", slug: "journal", title: "Journal", kind: "page" as const };

function block(id: string, text: string): BlockNode {
  return {
    id,
    text,
    todo: null,
    tokens: [{ kind: "plain", value: text }],
    collapsed: false,
    properties: [],
    children: [],
  };
}

function link(id: string): Backlink {
  return {
    block_id: id,
    todo: null,
    ancestors: [],
    source_page: SOURCE,
    source_block: block(id, `cite ${id}`),
    source_block_path: [],
  };
}

const textClause = (query: string, exclude = false) => ({
  facet: { kind: "text" as const, query },
  exclude,
});

function reply(
  ids: string[],
  filter: BacklinkFilter,
  total: number,
): PageBacklinks {
  return {
    backlinks: ids.map(link),
    backlinks_order: "newest",
    backlinks_filter: filter,
    saved_backlinks_filter: { clauses: [] },
    backlinks_total: total,
    namespace_children: [],
    namespace_backlinks: [],
    namespace_backlinks_total: 0,
  };
}

let dispose: (() => void) | undefined;

function mount(r: PageBacklinks): HTMLElement {
  setAppState({
    page: { id: "open", slug: "project", title: "project", kind: "page" } as never,
    backlinksLoading: false,
    backlinksOrder: "newest",
    selectedBlockId: null,
    selectedBacklinkBlockId: null,
    editingBacklink: null,
    lastError: null,
  });
  setOutline([block("o1", "outline")]);
  applyBacklinksReply(r);
  const host = document.createElement("div");
  document.body.appendChild(host);
  dispose = render(() => <InlineBacklinks />, host);
  return host;
}

const rowsDrawn = (host: HTMLElement) => host.querySelectorAll("[data-backlink-row]").length;
const header = (host: HTMLElement) =>
  host.querySelector<HTMLElement>('[data-section-fold="backlinks"]')!.textContent!;

beforeEach(() => {
  resetSectionFolds();
  resetBacklinksFilter();
});

afterEach(() => {
  dispose?.();
  dispose = undefined;
  vi.clearAllMocks();
  resetSectionFolds();
  resetBacklinksFilter();
  setAppState({ page: null, backlinks: [] });
  setOutline([]);
  document.body.innerHTML = "";
});

describe("the Backlinks header", () => {
  it("the_folded_header_keeps_the_count_and_hides_the_rows", () => {
    const host = mount(reply(["a", "b"], { clauses: [] }, 2));
    expect(rowsDrawn(host)).toBe(2);

    host.querySelector<HTMLElement>('[data-section-fold="backlinks"]')!.click();

    expect(rowsDrawn(host)).toBe(0);
    expect(header(host)).toContain("Backlinks");
    expect(header(host)).toContain("2 refs");
    expect(
      host.querySelector('[data-section-fold="backlinks"]')!.getAttribute("aria-expanded"),
    ).toBe("false");
  });

  it("the_filtered_header_reads_n_of_m", () => {
    const host = mount(reply(["a"], { clauses: [textClause("x")] }, 12));
    expect(header(host)).toContain("1 of 12 refs");
  });

  it("a_filter_matching_nothing_keeps_the_header_and_chips", () => {
    const host = mount(reply([], { clauses: [textClause("nope")] }, 4));

    expect(host.querySelector('[data-section-fold="backlinks"]')).not.toBeNull();
    expect(host.querySelectorAll("[data-backlink-chip]")).toHaveLength(1);
    expect(host.textContent).toContain(
      NO_BACKLINKS_MATCH,
    );
    expect(header(host)).toContain("0 of 4 refs");
  });

  it("a_filter_change_never_empties_the_rows_before_its_reply", async () => {
    let settle: (r: PageBacklinks) => void = () => {};
    vi.mocked(setBacklinksFilter).mockReturnValueOnce(
      new Promise<PageBacklinks>((r) => (settle = r)),
    );
    const host = mount(reply(["a", "b"], { clauses: [] }, 2));

    changeBacklinksFilter({ clauses: [textClause("a")] });

    // The chip is up at once, the rows are still the old ones.
    expect(host.querySelectorAll("[data-backlink-chip]")).toHaveLength(1);
    expect(rowsDrawn(host)).toBe(2);

    settle(reply(["a"], { clauses: [textClause("a")] }, 2));
    await vi.waitFor(() => expect(rowsDrawn(host)).toBe(1));
  });

  it("the_outline_editor_stays_mounted_through_a_filter_change", async () => {
    vi.mocked(setBacklinksFilter).mockResolvedValue(
      reply(["a"], { clauses: [textClause("a")] }, 2),
    );
    const host = mount(reply(["a", "b"], { clauses: [] }, 2));
    const outlineEditor = document.createElement("textarea");
    document.body.appendChild(outlineEditor);
    outlineEditor.focus();

    changeBacklinksFilter({ clauses: [textClause("a")] });
    await vi.waitFor(() => expect(rowsDrawn(host)).toBe(1));

    // Nothing page-level: the page is the same object, the editor kept
    // its node and its focus.
    expect(appState.page?.slug).toBe("project");
    expect(document.body.contains(outlineEditor)).toBe(true);
    expect(document.activeElement).toBe(outlineEditor);
  });

  it("the_loading_mark_shows_while_a_set_is_in_flight", async () => {
    let settle: (r: PageBacklinks) => void = () => {};
    vi.mocked(setBacklinksFilter).mockReturnValueOnce(
      new Promise<PageBacklinks>((r) => (settle = r)),
    );
    const host = mount(reply(["a", "b"], { clauses: [] }, 2));
    expect(host.querySelector("[data-backlinks-pending]")).toBeNull();

    changeBacklinksFilter({ clauses: [textClause("a")] });
    expect(host.querySelector("[data-backlinks-pending]")).not.toBeNull();
    // The page itself is not loading.
    expect(appState.backlinksLoading).toBe(false);

    settle(reply(["a"], { clauses: [textClause("a")] }, 2));
    await vi.waitFor(() => expect(host.querySelector("[data-backlinks-pending]")).toBeNull());
  });
});

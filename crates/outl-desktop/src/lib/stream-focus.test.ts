import { createRoot } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { BlockNode, PageMeta, PageView } from "@outl/shared/api/types";

const api = vi.hoisted(() => ({
  editBlock: vi.fn(),
  toggleTodo: vi.fn(),
  runAutoRunBlocks: vi.fn(),
  openJournalFor: vi.fn(),
  openExistingPage: vi.fn(),
}));

vi.mock("@outl/shared/api/commands", () => ({
  editBlock: api.editBlock,
  toggleTodo: api.toggleTodo,
  runAutoRunBlocks: api.runAutoRunBlocks,
  openJournalFor: api.openJournalFor,
  resolveEmbeds: vi.fn(async () => ({})),
  resolvePageEmbeds: vi.fn(async () => ({})),
}));
vi.mock("@outl/shared/api/graph", () => ({ openExistingPage: api.openExistingPage }));

import {
  anchorSlug,
  daySnapshots,
  focusedSlug,
  resetStreamSlice,
  setAnchorSlug,
  setFocusedSlug,
} from "./journal-stream-store";
import { setNavRecorder } from "./nav-history";
import { installPageChangeEffect } from "./page-change";
import {
  activate,
  ensureFocusedVisible,
  installStreamFocusEffect,
  scrollToFocusedDay,
  setStreamFocusHooks,
} from "./stream-focus";
import { appState, setAppState, setOutline } from "./store";

function block(id: string, text = id): BlockNode {
  return { id, text, todo: null, tokens: [], collapsed: false, properties: [], children: [] };
}

function view(slug: string, ids: string[]): PageView {
  return {
    page: { id: `id-${slug}`, slug, title: slug, kind: "journal" } as PageMeta,
    outline: ids.map((i) => block(i)),
    backlinks: [],
    backlinks_order: "newest",
    page_properties: [],
    warnings: [],
  } as unknown as PageView;
}

const TODAY = "2026-12-06";
const YESTERDAY = "2026-12-05";
const flush = () => new Promise((r) => setTimeout(r, 0));

let dispose: () => void = () => {};

function mountToday(): void {
  setAppState("page", view(TODAY, []).page);
  setOutline([block("t1"), block("t2")]);
  setAppState("selectedBlockId", "t1");
  setAppState("editingBlockId", null);
  setAppState("lastError", null as never);
  setAnchorSlug(TODAY);
}

beforeEach(() => {
  for (const f of Object.values(api)) f.mockReset();
  api.editBlock.mockImplementation(async () => view(TODAY, ["t1", "t2"]));
  api.toggleTodo.mockImplementation(async () => view(YESTERDAY, ["y1", "y2"]));
  api.runAutoRunBlocks.mockResolvedValue({ ran: 0, view: view(YESTERDAY, []) });
  api.openExistingPage.mockImplementation(async (slug: string) => view(slug, ["y1", "y2"]));
  setStreamFocusHooks({
    dayView: (slug) => (slug === YESTERDAY ? view(YESTERDAY, ["y1", "y2"]) : undefined),
  });
  resetStreamSlice();
  setNavRecorder(null);
  mountToday();
});

afterEach(() => {
  dispose();
  dispose = () => {};
  document.body.innerHTML = "";
  setStreamFocusHooks({});
  setNavRecorder(null);
});

describe("stream focus", () => {
  it("an_edit_in_a_stream_day_writes_to_that_days_page", async () => {
    activate(YESTERDAY, "y2", "toggle-todo");
    expect(appState.page?.id).toBe(`id-${YESTERDAY}`);
    expect(api.toggleTodo).toHaveBeenCalledWith(`id-${YESTERDAY}`, "y2");
    await flush();
  });

  it("switching_day_mid_edit_commits_to_the_old_day", async () => {
    setAppState("editingBlockId", "t2");
    const ta = document.createElement("textarea");
    ta.dataset.blockId = "t2";
    ta.value = "typed just now";
    document.body.append(ta);
    ta.focus();

    activate(YESTERDAY, "y1", "edit");
    expect(api.editBlock).toHaveBeenCalledWith(`id-${TODAY}`, "t2", "typed just now");
    await flush();
    // The late reply for today must not drag the screen back.
    expect(appState.page?.slug).toBe(YESTERDAY);
    expect(appState.editingBlockId).toBe("y1");
  });

  it("activate_keeps_the_clicked_block_selected", async () => {
    createRoot((d) => {
      dispose = d;
      installPageChangeEffect();
    });
    activate(YESTERDAY, "y2", "focus");
    await flush();
    expect(appState.selectedBlockId).toBe("y2");
  });

  it("auto_run_never_fires_on_stream_load_or_focus", async () => {
    activate(YESTERDAY, "y1", "focus");
    await flush();
    expect(api.runAutoRunBlocks).not.toHaveBeenCalled();
  });

  it("focusing_a_day_never_calls_open_journal_for", async () => {
    activate(YESTERDAY, "y1", "edit");
    await flush();
    expect(api.openJournalFor).not.toHaveBeenCalled();
    expect(api.openExistingPage).toHaveBeenCalledWith(YESTERDAY);
  });

  it("focus_move_is_not_a_history_entry", () => {
    const seen: Array<[string | undefined, string | undefined]> = [];
    setNavRecorder({
      suppress(fn: () => void) {
        const before = appState.page?.slug;
        fn();
        seen.push([before, appState.page?.slug]);
      },
    } as never);
    activate(YESTERDAY, "y1", "focus");
    expect(seen).toEqual([[TODAY, YESTERDAY]]);
  });

  it("keeps the old day as a preview snapshot", () => {
    activate(YESTERDAY, "y1", "focus");
    expect(daySnapshots().get(TODAY)?.outline.map((b) => b.id)).toEqual(["t1", "t2"]);
    expect(focusedSlug()).toBe(YESTERDAY);
  });

  it("background_open_reconciles_the_focused_day", async () => {
    api.openExistingPage.mockResolvedValue(view(YESTERDAY, ["y1", "y2", "y3"]));
    activate(YESTERDAY, "y1", "focus");
    await flush();
    expect(appState.outline.map((b) => b.id)).toEqual(["y1", "y2", "y3"]);
  });

  it("focused_view_ids_match_preview_ids_when_sidecar_diverges", async () => {
    const real = view(YESTERDAY, ["other1", "other2"]);
    real.md_ahead_of_log = { lines: 2 } as never;
    api.openExistingPage.mockResolvedValue(real);
    createRoot((d) => {
      dispose = d;
      installStreamFocusEffect();
    });
    activate(YESTERDAY, "y1", "edit");
    await flush();
    // The edit goes on with the tree's id; the banner still lands.
    expect(appState.editingBlockId).toBe("y1");
    expect(appState.outline.map((b) => b.id)).toEqual(["y1", "y2"]);
    expect(appState.mdAheadOfLog).toBeTruthy();
    setAppState("editingBlockId", null);
    await flush();
    expect(appState.outline.map((b) => b.id)).toEqual(["other1", "other2"]);
  });

  it("a_day_deleted_by_a_peer_falls_back_to_the_anchor", async () => {
    const gone = vi.fn();
    setStreamFocusHooks({
      dayView: (slug) => (slug === YESTERDAY ? view(YESTERDAY, ["y1"]) : undefined),
      onDayGone: gone,
    });
    api.openExistingPage.mockImplementation(async (slug: string) => {
      if (slug === YESTERDAY) throw new Error("page `2026-12-05` not found");
      return view(slug, ["t1", "t2"]);
    });
    activate(YESTERDAY, "y1", "focus");
    await flush();
    await flush();
    expect(focusedSlug()).toBe(anchorSlug());
    expect(appState.page?.slug).toBe(TODAY);
    expect(gone).toHaveBeenCalledWith(YESTERDAY);
    expect(appState.lastError).toMatch(/no longer exists/);
  });

  it("does nothing when the day has no preview yet", () => {
    expect(activate("2026-11-01", "x", "focus")).toBe(false);
    expect(appState.page?.slug).toBe(TODAY);
  });

  it("ensure_focused_visible_scrolls_an_offscreen_block_into_view", () => {
    const el = document.createElement("div");
    el.dataset.blockId = "t1";
    el.scrollIntoView = vi.fn();
    el.getBoundingClientRect = () => ({ top: -500, bottom: -470 }) as DOMRect;
    document.body.append(el);
    expect(ensureFocusedVisible()).toBe(true);
    expect(el.scrollIntoView).toHaveBeenCalledWith({ block: "nearest" });
  });

  it("ensure_focused_visible_leaves_an_onscreen_block_alone", () => {
    const el = document.createElement("div");
    el.dataset.blockId = "t1";
    el.scrollIntoView = vi.fn();
    el.getBoundingClientRect = () => ({ top: 10, bottom: 40 }) as DOMRect;
    document.body.append(el);
    expect(ensureFocusedVisible()).toBe(true);
    expect(el.scrollIntoView).not.toHaveBeenCalled();
  });
  describe("under the pinned day heading", () => {
    function pinned(rect: { top: number; bottom: number }) {
      const scroller = document.createElement("div");
      scroller.style.overflowY = "auto";
      scroller.style.setProperty("--outl-stream-pin", "110px");
      scroller.getBoundingClientRect = () => ({ top: 0, bottom: 800 }) as DOMRect;
      const el = document.createElement("div");
      el.dataset.blockId = "t1";
      el.scrollIntoView = vi.fn();
      el.getBoundingClientRect = () => rect as DOMRect;
      scroller.append(el);
      document.body.append(scroller);
      return el;
    }

    it("ensure_focused_visible_reveals_a_row_fully_under_the_pin", () => {
      const el = pinned({ top: 20, bottom: 50 });
      expect(ensureFocusedVisible()).toBe(true);
      expect(el.scrollIntoView).toHaveBeenCalledWith({ block: "nearest" });
    });

    it("ensure_focused_visible_reveals_a_row_half_under_the_pin", () => {
      const el = pinned({ top: 90, bottom: 130 });
      ensureFocusedVisible();
      expect(el.scrollIntoView).toHaveBeenCalled();
    });

    it("ensure_focused_visible_leaves_a_row_below_the_pin_alone", () => {
      const el = pinned({ top: 120, bottom: 150 });
      ensureFocusedVisible();
      expect(el.scrollIntoView).not.toHaveBeenCalled();
    });
  });
});

describe("scrollToFocusedDay", () => {
  it("scrolls the focused day's section to the top, not its (pinned) heading", () => {
    const h = document.createElement("section");
    h.dataset.streamSection = TODAY;
    h.scrollIntoView = vi.fn();
    document.body.append(h);
    setFocusedSlug(TODAY);
    scrollToFocusedDay();
    expect(h.scrollIntoView).toHaveBeenCalledWith({ block: "start" });
  });
});

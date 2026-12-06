/**
 * Keys inside the journal stream: `j` stays on the focused day, `[` / `]`
 * move focus without navigating, the anchor keeps its calendar step, and a
 * key that writes first brings the focused block on screen.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { BlockNode } from "@outl/shared/api/types";

const api = vi.hoisted(() => ({
  nextDay: vi.fn(),
  previousDay: vi.fn(),
  openJournalFor: vi.fn(),
  todaySlug: vi.fn(),
  deleteBlock: vi.fn(),
  undoPage: vi.fn(),
}));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: vi.fn(() => ({ close: vi.fn() })) }));
vi.mock("@outl/shared/api/commands", () => ({
  nextDay: api.nextDay,
  previousDay: api.previousDay,
  openJournalFor: api.openJournalFor,
  todaySlug: api.todaySlug,
  openTodayJournal: vi.fn(),
  deleteBlock: api.deleteBlock,
  editBlock: vi.fn(),
  indentBlock: vi.fn(),
  outdentBlock: vi.fn(),
  createBlock: vi.fn(),
  copyBlockMarkdown: vi.fn(),
  copyMarkdown: vi.fn(),
  deletePage: vi.fn(),
  markBlockDone: vi.fn(),
  moveBlockAfter: vi.fn(),
  moveBlockDown: vi.fn(),
  moveBlockUp: vi.fn(),
  openRef: vi.fn(),
  pasteBlockAfter: vi.fn(),
  pluginSyncHooks: vi.fn(),
  runCodeBlock: vi.fn(),
  setBlockCollapsed: vi.fn(),
  setBlockRemind: vi.fn(),
  snoozeReminder: vi.fn(),
  toggleTodo: vi.fn(),
}));
vi.mock("./api", () => ({ redoPage: vi.fn(), runCodeBlock: vi.fn(), undoPage: api.undoPage }));

const stream = vi.hoisted(() => ({
  stepInStream: vi.fn(),
  revealFocusedForKey: vi.fn(),
}));
vi.mock("./stream-nav", async (orig) => ({
  ...(await orig<typeof import("./stream-nav")>()),
  stepInStream: stream.stepInStream,
  revealFocusedForKey: stream.revealFocusedForKey,
}));

import { buildHandlers } from "./action-handlers";
import { setStreamEnabled } from "@outl/shared/journal-stream";
import { resetStreamSlice, setAnchorSlug, setFocusedSlug } from "./journal-stream-store";
import { backlinkRowIds } from "./cursor-region";
import { appState, setAppState } from "./store";

const TODAY = "2026-12-06";
const D1 = "2026-12-05";

const block = (id: string): BlockNode =>
  ({ id, text: id, todo: null, tokens: [], collapsed: false, properties: [], children: [] }) as BlockNode;

const view = (slug: string) => ({
  page: { id: `id-${slug}`, slug, title: slug, kind: "journal" },
  outline: [],
  backlinks: [],
  backlinks_order: "newest",
});

const applyView = vi.fn();
const setError = vi.fn();
const nav = { back: vi.fn(), forward: vi.fn(), suppress: vi.fn((fn: () => void) => fn()) };
const handlers = () => buildHandlers({ applyView, setError, nav: nav as never });

function focusDay(slug: string, outline: BlockNode[], selected: string) {
  setAppState({
    page: { id: `id-${slug}`, slug, title: slug, kind: "journal" },
    outline,
    backlinks: [],
    selectedBlockId: selected,
    selectedBacklinkBlockId: null,
    focusBlockId: null,
  } as never);
  setFocusedSlug(slug);
}

beforeEach(() => {
  vi.clearAllMocks();
  resetStreamSlice();
  setStreamEnabled(true, null);
  setAnchorSlug(TODAY);
  stream.stepInStream.mockResolvedValue("moved");
  api.todaySlug.mockResolvedValue(TODAY);
  api.nextDay.mockResolvedValue("2026-12-07");
  api.previousDay.mockResolvedValue(D1);
  api.openJournalFor.mockResolvedValue(view(D1));
});

afterEach(() => resetStreamSlice());

describe("vim keys in the stream", () => {
  it("vim_j_on_the_last_block_of_a_day_continues_into_the_older_day", () => {
    focusDay(D1, [block("a"), block("b")], "b");
    handlers().SelectionDown?.();
    expect(stream.stepInStream).toHaveBeenCalledWith("older", "first");
  });

  it("vim_j_on_a_day_with_no_blocks_still_continues_into_the_older_day", () => {
    focusDay(TODAY, [], null as never);
    handlers().SelectionDown?.();
    expect(stream.stepInStream).toHaveBeenCalledWith("older", "first");
  });

  it("vim_j_inside_a_day_does_not_cross", () => {
    focusDay(D1, [block("a"), block("b")], "a");
    handlers().SelectionDown?.();
    expect(appState.selectedBlockId).toBe("b");
    expect(stream.stepInStream).not.toHaveBeenCalled();
  });

  it("vim_k_on_the_first_block_returns_to_the_newer_day_last_block", () => {
    focusDay(D1, [block("a"), block("b")], "a");
    handlers().SelectionUp?.();
    expect(stream.stepInStream).toHaveBeenCalledWith("newer", "last");
  });

  it("j_inside_the_backlinks_does_not_cross_until_the_last_row", () => {
    focusDay(D1, [block("a")], "a");
    const link = (id: string) => ({ block_id: id, source_block: block(id), ancestors: [] });
    setAppState({ backlinks: [link("r1"), link("r2")], backlinksOpen: true } as never);
    const ids = backlinkRowIds();
    expect(ids.length).toBe(2);
    setAppState({ selectedBlockId: null, selectedBacklinkBlockId: ids[0] } as never);
    handlers().SelectionDown?.();
    expect(stream.stepInStream).not.toHaveBeenCalled();
    expect(appState.selectedBacklinkBlockId).toBe(ids[1]);
    handlers().SelectionDown?.();
    expect(stream.stepInStream).toHaveBeenCalledWith("older", "first");
  });

  it("k_on_the_anchor_first_block_asks_for_newer_and_stays_when_none", () => {
    focusDay(TODAY, [block("t1")], "t1");
    stream.stepInStream.mockResolvedValue("none");
    handlers().SelectionUp?.();
    expect(stream.stepInStream).toHaveBeenCalledWith("newer", "last");
    expect(appState.selectedBlockId).toBe("t1");
    expect(api.openJournalFor).not.toHaveBeenCalled();
  });

  it("vim_keys_never_cross_outside_the_stream", () => {
    setStreamEnabled(false, null);
    focusDay(D1, [block("a")], "a");
    handlers().SelectionDown?.();
    handlers().SelectionUp?.();
    expect(stream.stepInStream).not.toHaveBeenCalled();
  });
});

describe("[ and ] in the stream", () => {
  it("bracket_in_stream_moves_focus_without_navigation_or_history", async () => {
    focusDay(TODAY, [block("t1")], "t1");
    await handlers().NavigateBack?.();
    expect(stream.stepInStream).toHaveBeenCalledWith("older");
    expect(api.openJournalFor).not.toHaveBeenCalled();
    expect(nav.back).not.toHaveBeenCalled();
    expect(applyView).not.toHaveBeenCalled();
  });

  it("walks newer with ]", async () => {
    focusDay(D1, [block("a")], "a");
    await handlers().NavigateForward?.();
    expect(stream.stepInStream).toHaveBeenCalledWith("newer");
    expect(api.openJournalFor).not.toHaveBeenCalled();
  });

  it("bracket_on_the_anchor_keeps_the_calendar_step", async () => {
    focusDay(TODAY, [block("t1")], "t1");
    stream.stepInStream.mockResolvedValue("none");
    await handlers().NavigateForward?.();
    expect(api.nextDay).toHaveBeenCalledWith(TODAY);
    expect(api.openJournalFor).toHaveBeenCalledWith("2026-12-07");
  });

  it("past the first day of the journal nothing navigates", async () => {
    focusDay(D1, [block("a")], "a");
    stream.stepInStream.mockResolvedValue("end");
    await handlers().NavigateBack?.();
    expect(api.previousDay).not.toHaveBeenCalled();
    expect(api.openJournalFor).not.toHaveBeenCalled();
  });

  it("off the stream (zoomed) [ stays history, not days", async () => {
    focusDay(TODAY, [block("t1")], "t1");
    setAppState("focusBlockId", "t1");
    await handlers().NavigateBack?.();
    expect(stream.stepInStream).not.toHaveBeenCalled();
    expect(nav.back).toHaveBeenCalled();
  });

  it("g [ stays a calendar step even inside the stream", async () => {
    focusDay(D1, [block("a")], "a");
    await handlers().PrevDay?.();
    expect(stream.stepInStream).not.toHaveBeenCalled();
    expect(api.previousDay).toHaveBeenCalledWith(D1);
    expect(api.openJournalFor).toHaveBeenCalled();
  });
});

describe("keys that write", () => {
  it("a_mutating_key_reveals_an_offscreen_focused_block_first", async () => {
    focusDay(D1, [block("a")], "a");
    api.deleteBlock.mockResolvedValue(view(D1));
    const order: string[] = [];
    stream.revealFocusedForKey.mockImplementation(() => order.push("reveal"));
    api.deleteBlock.mockImplementation(async () => {
      order.push("delete");
      return view(D1);
    });
    await handlers().DeleteBlock?.();
    expect(order).toEqual(["reveal", "delete"]);
  });

  it("undo_in_the_stream_only_touches_the_focused_day", async () => {
    focusDay(D1, [block("a")], "a");
    api.undoPage.mockResolvedValue(view(D1));
    await handlers().Undo?.();
    expect(api.undoPage).toHaveBeenCalledTimes(1);
    expect(api.undoPage).toHaveBeenCalledWith(`id-${D1}`);
  });
});

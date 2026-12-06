/**
 * Keyboard and history reach of the journal stream: `[` / `]` move focus
 * between loaded days, a day not loaded yet is loaded first, and coming
 * back from history lands on the day that had focus.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { BlockNode } from "@outl/shared/api/types";

const focus = vi.hoisted(() => ({
  activate: vi.fn(() => true),
  ensureFocusedVisible: vi.fn(() => true),
}));
vi.mock("./stream-focus", () => focus);

import {
  recordSnapshot,
  resetStreamSlice,
  setAnchorSlug,
  setFocusedSlug,
  setStreamEnabled,
} from "./journal-stream-store";
import {
  canStepInStream,
  scrollToFocusedDay,
  setStreamNavModel,
  stepInStream,
  streamLocationSlug,
  streamWanted,
  type StreamNavModel,
} from "./stream-nav";
import { setAppState } from "./store";

const TODAY = "2026-12-06";
const D1 = "2026-12-05";
const D2 = "2026-12-03";
const D3 = "2026-12-01";

const node = (id: string): BlockNode =>
  ({ id, text: id, todo: null, tokens: [], collapsed: false, properties: [], children: [] }) as BlockNode;

/** A model whose spine is known and whose days load five at a time, like the real one. */
function fakeModel(spine: string[], loaded: string[]): StreamNavModel & { loadCalls: number } {
  const ready = new Set(loaded);
  const m = {
    loadCalls: 0,
    anchor: () => TODAY,
    spine: () => spine,
    exhausted: () => spine.every((s) => ready.has(s)),
    error: () => null as string | null,
    day: (slug: string) =>
      ready.has(slug)
        ? { status: "ready" as const, view: { outline: [node(`${slug}-a`)] } as never }
        : undefined,
    loadMore: async () => {
      m.loadCalls++;
      const next = spine.find((s) => !ready.has(s));
      if (next) ready.add(next);
    },
    ensureLoaded: async () => {},
  };
  return m as never;
}

function open(slug: string, kind = "journal") {
  setAppState("page", { id: `id-${slug}`, slug, title: slug, kind } as never);
}

beforeEach(() => {
  focus.activate.mockClear();
  focus.ensureFocusedVisible.mockClear();
  resetStreamSlice();
  setStreamEnabled(true, null);
  setAppState("focusBlockId", null);
  open(TODAY);
  setAnchorSlug(TODAY);
  setFocusedSlug(TODAY);
  vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => setTimeout(() => cb(0), 0));
});

afterEach(() => {
  setStreamNavModel(null);
  document.body.innerHTML = "";
  vi.unstubAllGlobals();
});

describe("stepInStream", () => {
  it("steps to the older loaded neighbour", async () => {
    setStreamNavModel(fakeModel([D1, D2], [D1, D2]));
    expect(await stepInStream("older")).toBe("moved");
    expect(focus.activate).toHaveBeenCalledWith(D1, `${D1}-a`, "focus");
  });

  it("loads until the neighbour exists", async () => {
    const m = fakeModel([D1, D2, D3], []);
    setStreamNavModel(m);
    open(D2);
    setFocusedSlug(D2);
    expect(await stepInStream("older")).toBe("moved");
    expect(m.loadCalls).toBe(3);
    expect(focus.activate).toHaveBeenCalledWith(D3, `${D3}-a`, "focus");
  });

  it("steps newer from an old day, onto the anchor from its snapshot", async () => {
    setStreamNavModel(fakeModel([D1], [D1]));
    recordSnapshot(TODAY, { page: { id: "id-t", slug: TODAY } as never, outline: [node("t1")] });
    open(D1);
    setFocusedSlug(D1);
    expect(await stepInStream("newer")).toBe("moved");
    expect(focus.activate).toHaveBeenCalledWith(TODAY, "t1", "focus");
  });

  it("leaves `]` on the anchor to the calendar step", async () => {
    setStreamNavModel(fakeModel([D1], [D1]));
    expect(await stepInStream("newer")).toBe("none");
    expect(focus.activate).not.toHaveBeenCalled();
  });

  it("stops quietly at the start of the journal", async () => {
    setStreamNavModel(fakeModel([D1], [D1]));
    open(D1);
    setFocusedSlug(D1);
    expect(await stepInStream("older")).toBe("end");
  });

  it("does nothing when the stream is not the surface", async () => {
    setStreamNavModel(fakeModel([D1], [D1]));
    setAppState("focusBlockId", "zoomed");
    expect(await stepInStream("older")).toBe("none");
    setAppState("focusBlockId", null);
    setStreamEnabled(false, null);
    expect(await stepInStream("older")).toBe("none");
  });

  it("does nothing without a mounted stream", async () => {
    expect(await stepInStream("older")).toBe("none");
  });
});

describe("a step that outlived the keystroke", () => {
  it("steps_nowhere_when_the_user_moved_during_the_load", async () => {
    const m = fakeModel([D1, D2], []);
    const load = m.loadMore;
    // The user clicks another block while the batch is on the wire.
    m.loadMore = async () => {
      await load();
      setAppState("selectedBlockId", "clicked");
    };
    setStreamNavModel(m);
    expect(await stepInStream("older")).toBe("stale");
    expect(focus.activate).not.toHaveBeenCalled();
  });

  it("does_not_take_focus_from_an_editor_opened_meanwhile", async () => {
    const m = fakeModel([D1], []);
    const load = m.loadMore;
    m.loadMore = async () => {
      await load();
      setAppState("editingBlockId", "typing");
    };
    setStreamNavModel(m);
    expect(await stepInStream("older")).toBe("stale");
    expect(focus.activate).not.toHaveBeenCalled();
    setAppState("editingBlockId", null);
  });

  it("lands_on_an_empty_day_with_nothing_selected", async () => {
    const m = fakeModel([D1], [D1]);
    setStreamNavModel(m);
    recordSnapshot(TODAY, { page: { id: "id-t", slug: TODAY } as never, outline: [] });
    open(D1);
    setFocusedSlug(D1);
    expect(await stepInStream("newer", "last")).toBe("moved");
    expect(focus.activate).toHaveBeenCalledWith(TODAY, null, "focus");
  });
});

describe("canStepInStream", () => {
  it("has_no_newer_day_above_the_anchor_and_no_older_one_past_the_end", () => {
    setStreamNavModel(fakeModel([D1], [D1]));
    expect(canStepInStream("newer")).toBe(false);
    expect(canStepInStream("older")).toBe(true);
    open(D1);
    setFocusedSlug(D1);
    expect(canStepInStream("newer")).toBe(true);
    expect(canStepInStream("older")).toBe(false);
  });
});

describe("streamWanted", () => {
  it("is the condition OutlineView mounts the stream on", () => {
    expect(streamWanted()).toBe(true);
    open("a-page", "page");
    expect(streamWanted()).toBe(false);
  });
});

describe("streamLocationSlug", () => {
  it("names the anchor while a later day has focus, so history records one entry per visit", () => {
    open(D1);
    setFocusedSlug(D1);
    expect(streamLocationSlug()).toBe(TODAY);
  });

  it("names the open page when the slice is stale (a fresh arrival)", () => {
    open(D2);
    expect(streamLocationSlug()).toBe(D2);
  });
});

describe("scrollToFocusedDay", () => {
  it("scrolls the focused day's section to the top, not its (pinned) heading", () => {
    const h = document.createElement("section");
    h.dataset.streamSection = TODAY;
    h.scrollIntoView = vi.fn();
    document.body.append(h);
    scrollToFocusedDay();
    expect(h.scrollIntoView).toHaveBeenCalledWith({ block: "start" });
  });
});

import { createRoot } from "solid-js";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { PageView } from "@outl/shared/api/types";

const api = vi.hoisted(() => ({
  nextDay: vi.fn(),
  openJournalFor: vi.fn(),
  openTodayJournal: vi.fn(),
  previousDay: vi.fn(),
  todaySlug: vi.fn(),
}));
vi.mock("@outl/shared/api/commands", () => api);
vi.mock("../lib/haptics", () => ({ haptic: () => {} }));

import { setStreamReading, setStreamRevealHook } from "../lib/stream-anchor";
import { createDayNav } from "./Journal.day-nav";

const view = (slug: string, kind: "journal" | "page") =>
  ({ page: { slug, kind } }) as unknown as PageView;

function mount(v: PageView | null) {
  const openView = vi.fn();
  const nav = createRoot(() =>
    createDayNav({
      view: () => v,
      editingId: () => null,
      openView,
      withError: (fn) => fn(),
    }),
  );
  return { nav, openView };
}

beforeEach(() => {
  setStreamReading(null);
  setStreamRevealHook(null);
  Object.values(api).forEach((f) => f.mockReset());
  api.todaySlug.mockResolvedValue("2026-11-30");
  api.previousDay.mockImplementation(async (s: string) => `prev(${s})`);
  api.nextDay.mockImplementation(async (s: string) => `next(${s})`);
  api.openJournalFor.mockImplementation(async (s: string) => view(s, "journal"));
});

describe("day step", () => {
  it("steps from the open journal", async () => {
    const { nav } = mount(view("2020-01-05", "journal"));
    await nav.prevDay();
    expect(api.previousDay).toHaveBeenCalledWith("2020-01-05");
  });

  it("anchors on today when a page is open", async () => {
    const { nav, openView } = mount(view("some-tag", "page"));
    await nav.prevDay();
    expect(api.previousDay).toHaveBeenCalledWith("2026-11-30");
    await nav.nextDay();
    expect(api.nextDay).toHaveBeenCalledWith("2026-11-30");
    expect(openView).toHaveBeenCalledTimes(2);
  });
});

describe("the day the chrome names", () => {
  it("is the open journal with no stream", () => {
    const { nav } = mount(view("2026-12-07", "journal"));
    expect(nav.shownDay()).toBe("2026-12-07");
  });

  it("is the day being read when the stream scrolled past the open one", () => {
    const { nav } = mount(view("2026-12-07", "journal"));
    setStreamReading("2026-12-04");
    expect(nav.shownDay()).toBe("2026-12-04");
  });

  it("is nothing off a journal, whatever the stream last read", () => {
    setStreamReading("2026-12-04");
    const { nav } = mount(view("some-tag", "page"));
    expect(nav.shownDay()).toBeNull();
  });

  it("steps from the day being read, not from the open page", async () => {
    const { nav } = mount(view("2026-12-07", "journal"));
    setStreamReading("2026-12-04");
    await nav.prevDay();
    expect(api.previousDay).toHaveBeenCalledWith("2026-12-04");
  });

  it("asks the stream to reveal the day it landed on", async () => {
    const reveal = vi.fn();
    setStreamRevealHook(reveal);
    api.openTodayJournal.mockResolvedValue(view("2026-12-07", "journal"));
    const { nav } = mount(view("2026-12-07", "journal"));
    await nav.jumpToday();
    expect(reveal).toHaveBeenCalledWith("2026-12-07");
    await nav.pickDay("2026-12-03");
    expect(reveal).toHaveBeenCalledWith("2026-12-03");
  });
});

describe("showOpenDay", () => {
  it("scrolls back only when the reader is on another day", () => {
    const reveal = vi.fn();
    setStreamRevealHook(reveal);
    const { nav } = mount(view("2026-12-07", "journal"));
    setStreamReading("2026-12-07");
    nav.showOpenDay();
    expect(reveal).not.toHaveBeenCalled();
    setStreamReading("2026-12-04");
    nav.showOpenDay();
    expect(reveal).toHaveBeenCalledWith("2026-12-07");
  });
});

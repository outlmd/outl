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

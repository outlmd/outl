import { createRoot } from "solid-js";
import { describe, expect, it, vi, type Mock } from "vitest";

import type { BlockNode, PageView } from "../api/types";
import {
  createJournalStream,
  LRU_DAYS,
  MAX_MOUNTED_DAYS,
  MAX_MOUNTED_ROWS,
  STREAM_BATCH,
  type StreamDayReply,
} from "./model";

function block(i: number): BlockNode {
  return { id: `b${i}`, text: `row ${i}`, children: [] } as unknown as BlockNode;
}

function view(slug: string, rows: number): PageView {
  return {
    page: { slug },
    outline: Array.from({ length: rows }, (_, i) => block(i)),
  } as unknown as PageView;
}

/** `n` slugs, newest first, all older than the anchor. */
function spineOf(n: number): string[] {
  return Array.from({ length: n }, (_, i) => `d${String(i).padStart(4, "0")}`);
}

interface Harness {
  fetchSpine: Mock<(before: string) => Promise<string[]>>;
  fetchDays: Mock<(slugs: string[]) => Promise<StreamDayReply[]>>;
}

function harness(spine: string[], rows = 3): Harness {
  return {
    fetchSpine: vi.fn(async () => spine),
    fetchDays: vi.fn(async (slugs: string[]): Promise<StreamDayReply[]> =>
      slugs.map((slug) => ({ slug, view: view(slug, rows), hidden_rows: 0 })),
    ),
  };
}

function make(h: Harness, spineAnchor = "2026-12-06") {
  return createRoot((dispose) => {
    const stream = createJournalStream({
      fetchSpine: h.fetchSpine,
      fetchDays: h.fetchDays,
      anchorSlug: spineAnchor,
    });
    return { stream, dispose };
  });
}

describe("journal stream model", () => {
  it("spine is fetched once per anchor", async () => {
    const h = harness(spineOf(20));
    const { stream, dispose } = make(h);
    await stream.loadMore();
    await stream.loadMore();
    await stream.loadMore();
    expect(h.fetchSpine).toHaveBeenCalledTimes(1);
    expect(h.fetchSpine).toHaveBeenCalledWith("2026-12-06");
    dispose();
  });

  it("loads the spine in batches of STREAM_BATCH, newest first", async () => {
    const h = harness(spineOf(20));
    const { stream, dispose } = make(h);
    await stream.loadMore();
    expect(h.fetchDays).toHaveBeenCalledWith(spineOf(STREAM_BATCH));
    expect(stream.shown()).toEqual(spineOf(STREAM_BATCH));
    expect(stream.cursor()).toBe(STREAM_BATCH);
    dispose();
  });

  it("reanchor refetches the spine and resets the window", async () => {
    const h = harness(spineOf(20));
    const { stream, dispose } = make(h);
    await stream.loadMore();
    h.fetchSpine.mockResolvedValueOnce(["x1", "x2"]);
    await stream.reanchor("2025-01-01");
    expect(h.fetchSpine).toHaveBeenCalledTimes(2);
    expect(h.fetchSpine).toHaveBeenLastCalledWith("2025-01-01");
    expect(stream.anchor()).toBe("2025-01-01");
    expect(stream.shown()).toEqual([]);
    expect(stream.cursor()).toBe(0);
    expect(stream.spine()).toEqual(["x1", "x2"]);
    dispose();
  });

  it("one batch in flight however often load more is called", async () => {
    const h = harness(spineOf(20));
    let release: () => void = () => {};
    h.fetchDays.mockImplementation(
      (slugs: string[]) =>
        new Promise<StreamDayReply[]>((resolve) => {
          release = () => resolve(slugs.map((slug) => ({ slug, view: view(slug, 1), hidden_rows: 0 })));
        }),
    );
    const { stream, dispose } = make(h);
    const a = stream.loadMore();
    const b = stream.loadMore();
    const c = stream.loadMore();
    await vi.waitFor(() => expect(h.fetchDays).toHaveBeenCalledTimes(1));
    release();
    await Promise.all([a, b, c]);
    expect(h.fetchDays).toHaveBeenCalledTimes(1);
    expect(stream.shown().length).toBe(STREAM_BATCH);
    dispose();
  });

  it("end of history stops requesting", async () => {
    const h = harness(spineOf(7));
    const { stream, dispose } = make(h);
    await stream.loadMore();
    await stream.loadMore();
    expect(stream.exhausted()).toBe(true);
    await stream.loadMore();
    await stream.loadMore();
    expect(h.fetchDays).toHaveBeenCalledTimes(2);
    dispose();
  });

  it("a day that vanished between spine and batch is dropped, not an error", async () => {
    const h = harness(spineOf(3));
    h.fetchDays.mockResolvedValueOnce([
      { slug: "d0000", view: view("d0000", 1), hidden_rows: 0 },
      { slug: "d0001", view: null, hidden_rows: 0 },
      { slug: "d0002", view: view("d0002", 1), hidden_rows: 4 },
    ]);
    const { stream, dispose } = make(h);
    await stream.loadMore();
    expect(stream.shown()).toEqual(["d0000", "d0002"]);
    expect(stream.day("d0002")?.hiddenRows).toBe(4);
    expect(stream.exhausted()).toBe(true);
    dispose();
  });

  it("a failed batch leaves the cursor and allows a retry", async () => {
    const h = harness(spineOf(10));
    h.fetchDays.mockRejectedValueOnce(new Error("boom"));
    const { stream, dispose } = make(h);
    await stream.loadMore();
    expect(stream.shown()).toEqual([]);
    expect(stream.error()).toBe("boom");
    await stream.loadMore();
    expect(stream.shown().length).toBe(STREAM_BATCH);
    expect(stream.error()).toBeNull();
    dispose();
  });

  it("refresh merges without moving the cursor", async () => {
    const h = harness(spineOf(20));
    const { stream, dispose } = make(h);
    await stream.loadMore();
    const before = stream.cursor();
    h.fetchDays.mockClear();
    await stream.refresh(["d0000", "d0001"]);
    expect(h.fetchDays).toHaveBeenCalledTimes(1);
    expect(h.fetchDays).toHaveBeenCalledWith(["d0000", "d0001"]);
    expect(stream.cursor()).toBe(before);
    expect(stream.shown().length).toBe(STREAM_BATCH);
    dispose();
  });

  it("mergeSpine keeps shown days and drops ones the spine lost", async () => {
    const h = harness(spineOf(20));
    const { stream, dispose } = make(h);
    await stream.loadMore();
    const next = ["dNEW", ...spineOf(20).filter((s) => s !== "d0001")];
    stream.mergeSpine(next);
    expect(stream.shown()).toEqual(["d0000", "d0002", "d0003", "d0004"]);
    expect(stream.spine()).toEqual(next);
    // the new day sits above what is shown, so the next batch fills it first
    h.fetchDays.mockClear();
    await stream.loadMore();
    expect(h.fetchDays.mock.calls[0][0][0]).toBe("dNEW");
    dispose();
  });

  it("days far off screen unmount", async () => {
    const h = harness(spineOf(200), 20);
    const { stream, dispose } = make(h);
    for (let i = 0; i < 40; i++) await stream.loadMore();
    expect(stream.shown().length).toBe(200);
    const win = stream.windowFor(["d0100", "d0101"], null);
    const mounted = win.filter((w) => w.kind === "mounted");
    const rows = mounted.reduce((n, w) => n + stream.rowsOf(w.slug), 0);
    expect(rows).toBeLessThanOrEqual(MAX_MOUNTED_ROWS);
    expect(mounted.length).toBeLessThanOrEqual(MAX_MOUNTED_DAYS);
    expect(win.length).toBe(200);
    expect(mounted.map((w) => w.slug)).toEqual(expect.arrayContaining(["d0100", "d0101"]));
    dispose();
  });

  it("the focused day is never a spacer", async () => {
    const h = harness(spineOf(200), 20);
    const { stream, dispose } = make(h);
    for (let i = 0; i < 40; i++) await stream.loadMore();
    const win = stream.windowFor(["d0150"], "d0000");
    const focused = win.find((w) => w.slug === "d0000");
    expect(focused?.kind).toBe("mounted");
    // even when the focused day alone is over the row budget
    h.fetchDays.mockResolvedValueOnce([{ slug: "d0000", view: view("d0000", 2000), hidden_rows: 0 }]);
    await stream.refresh(["d0000"]);
    expect(stream.windowFor([], "d0000").find((w) => w.slug === "d0000")?.kind).toBe("mounted");
    dispose();
  });

  it("spacer height uses the measured height, else an estimate from rows", async () => {
    const h = harness(spineOf(10), 5);
    const { stream, dispose } = make(h);
    await stream.loadMore();
    stream.setHeight("d0004", 321);
    const win = stream.windowFor([], null);
    const measured = win.find((w) => w.slug === "d0004");
    const estimated = win.find((w) => w.slug === "d0003");
    expect(measured).toEqual({ slug: "d0004", kind: "spacer", height: 321 });
    expect(estimated?.kind === "spacer" && estimated.height > 0).toBe(true);
    dispose();
  });

  it("keeps at most LRU_DAYS views in memory and the focused day still mounts", async () => {
    const h = harness(spineOf(100), 2);
    const { stream, dispose } = make(h);
    for (let i = 0; i < 20; i++) await stream.loadMore();
    stream.touch("d0000");
    const win = stream.windowFor([], "d0000");
    expect(win.find((w) => w.slug === "d0000")?.kind).toBe("mounted");
    expect(stream.cachedViews()).toBeLessThanOrEqual(LRU_DAYS);
    expect(stream.shown().length).toBe(100);
    dispose();
  });

  it("ensureLoaded refetches an evicted day that is about to mount", async () => {
    const h = harness(spineOf(100), 2);
    const { stream, dispose } = make(h);
    for (let i = 0; i < 20; i++) await stream.loadMore();
    const evicted = stream.shown().find((s) => !stream.day(s)?.view);
    expect(evicted).toBeDefined();
    h.fetchDays.mockClear();
    await stream.ensureLoaded([evicted as string]);
    expect(h.fetchDays).toHaveBeenCalledWith([evicted]);
    expect(stream.day(evicted as string)?.view).not.toBeNull();
    dispose();
  });

  it("refetching an evicted day never evicts a neighbour that is on screen", async () => {
    const h = harness(spineOf(100), 2);
    const { stream, dispose } = make(h);
    for (let i = 0; i < 7; i++) await stream.loadMore();
    // Days 0-4 were committed first and are gone; the reader scrolls back up.
    const evicted = stream.shown().filter((s) => !stream.day(s)?.view);
    expect(evicted.length).toBeGreaterThan(0);
    const onScreen = [evicted[evicted.length - 1], stream.shown()[evicted.length]];
    stream.windowFor(onScreen, null);
    await stream.ensureLoaded(onScreen);
    for (const slug of onScreen) {
      expect(stream.day(slug)?.view, `${slug} must still hold its tree`).not.toBeNull();
    }
    expect(stream.cachedViews()).toBeLessThanOrEqual(LRU_DAYS + onScreen.length);
    dispose();
  });

  it("a placeholder for an evicted day cannot overwrite the height it keeps", async () => {
    const h = harness(spineOf(100), 2);
    const { stream, dispose } = make(h);
    for (let i = 0; i < 7; i++) await stream.loadMore();
    const evicted = stream.shown().find((s) => !stream.day(s)?.view) as string;
    const before = stream.spacerHeight(evicted);
    stream.setHeight(evicted, 12);
    expect(stream.spacerHeight(evicted)).toBe(before);
    dispose();
  });
});

/**
 * Peer refresh and the day clock's wake while the journal stream is mounted.
 * The seam to the stream model (`setStreamPeerHooks`) is stubbed here; the
 * model's own behaviour is covered by `JournalStream.test.tsx`.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { PageMeta, PageView } from "@outl/shared/api/types";
import { shouldWakeToToday } from "@outl/shared/journal";

const api = vi.hoisted(() => ({ openExistingPage: vi.fn() }));
vi.mock("@outl/shared/api/graph", () => ({ openExistingPage: api.openExistingPage }));

import {
  anchorSlug,
  daySnapshots,
  recordSnapshot,
  focusedSlug,
  resetStreamSlice,
  setAnchorSlug,
  setFocusedSlug,
} from "./journal-stream-store";
import { setStreamEnabled } from "@outl/shared/journal-stream";
import {
  peerRefreshView,
  refreshStreamAfterPeer,
  setStreamPeerHooks,
  wakeSlug,
} from "./stream-peer";
import { appState, setAppState } from "./store";

const TODAY = "2026-12-06";
const D1 = "2026-12-05";
const D2 = "2026-12-03";

const meta = (slug: string, kind: PageMeta["kind"] = "journal") =>
  ({ id: `id-${slug}`, slug, title: slug, kind }) as PageMeta;
const view = (slug: string) =>
  ({ page: meta(slug), outline: [], backlinks: [], backlinks_order: "newest" }) as unknown as PageView;

function hooks(mounted: string[]) {
  const h = {
    mountedDays: vi.fn(() => mounted),
    refreshDays: vi.fn(async (_: string[]) => {}),
    refreshSpine: vi.fn(async () => {}),
  };
  setStreamPeerHooks(h);
  return h;
}

beforeEach(() => {
  vi.useFakeTimers();
  api.openExistingPage.mockReset();
  api.openExistingPage.mockImplementation(async (s: string) => view(s));
  resetStreamSlice();
  setStreamEnabled(true, null);
  setStreamPeerHooks(null);
  setAnchorSlug(TODAY);
  setFocusedSlug(D1);
  setAppState("page", meta(D1));
  setAppState("lastError", null);
});
afterEach(() => {
  setStreamPeerHooks(null);
  vi.useRealTimers();
});

describe("peerRefreshView", () => {
  it("a_peer_change_to_an_unfocused_day_keeps_focus_and_scroll", async () => {
    hooks([D1, D2]);
    const openDefault = vi.fn(async () => view("created"));
    const v = await peerRefreshView(meta(D1), openDefault);
    expect(v.page.slug).toBe(D1);
    expect(api.openExistingPage).toHaveBeenCalledWith(D1);
    expect(openDefault).not.toHaveBeenCalled();
    expect(focusedSlug()).toBe(D1);
    expect(anchorSlug()).toBe(TODAY);
  });

  it("focused_old_day_deleted_by_peer_is_not_recreated", async () => {
    hooks([D1]);
    const openDefault = vi.fn(async () => view("created"));
    api.openExistingPage.mockImplementation(async (s: string) => {
      if (s === D1) throw new Error(`page \`${D1}\` not found`);
      return view(s);
    });
    const v = await peerRefreshView(meta(D1), openDefault);
    expect(openDefault).not.toHaveBeenCalled();
    expect(v.page.slug).toBe(TODAY);
    expect(focusedSlug()).toBe(TODAY);
    expect(appState.lastError).toContain(D1);
  });

  it("other_errors_still_reject", async () => {
    hooks([D1]);
    api.openExistingPage.mockRejectedValue(new Error("boom"));
    await expect(peerRefreshView(meta(D1), vi.fn())).rejects.toThrow("boom");
  });

  it("the_anchor_a_non_journal_page_and_a_stream_that_is_off_use_the_default_open", async () => {
    const openDefault = vi.fn(async () => view("x"));
    hooks([D1]);
    await peerRefreshView(meta(TODAY), openDefault);
    await peerRefreshView(meta("notes", "page"), openDefault);
    setStreamEnabled(false, null);
    await peerRefreshView(meta(D1), openDefault);
    setStreamEnabled(true, null);
    setStreamPeerHooks(null);
    await peerRefreshView(meta(D1), openDefault);
    expect(openDefault).toHaveBeenCalledTimes(4);
    expect(api.openExistingPage).not.toHaveBeenCalled();
  });
});

describe("refreshStreamAfterPeer", () => {
  it("peer_refresh_is_one_batch_over_mounted_days", async () => {
    const h = hooks([D1, D2, "2026-12-01"]);
    await refreshStreamAfterPeer(D1);
    expect(h.refreshDays).toHaveBeenCalledTimes(1);
    expect(h.refreshDays).toHaveBeenCalledWith([D2, "2026-12-01"]);
  });

  it("spine_refresh_is_debounced_across_a_burst_of_peer_events", async () => {
    const h = hooks([D1, D2]);
    await refreshStreamAfterPeer(D1);
    await refreshStreamAfterPeer(D1);
    await refreshStreamAfterPeer(D1);
    expect(h.refreshSpine).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1000);
    expect(h.refreshSpine).toHaveBeenCalledTimes(1);
  });

  it("does_nothing_when_the_stream_is_not_mounted", async () => {
    const h = hooks([D1, D2]);
    setStreamPeerHooks(null);
    await refreshStreamAfterPeer(D1);
    await vi.advanceTimersByTimeAsync(1000);
    expect(h.refreshDays).not.toHaveBeenCalled();
    expect(h.refreshSpine).not.toHaveBeenCalled();
  });

  it("a_spine_refresh_queued_before_unmount_is_cancelled", async () => {
    const h = hooks([D1, D2]);
    await refreshStreamAfterPeer(D1);
    setStreamPeerHooks(null);
    await vi.advanceTimersByTimeAsync(1000);
    expect(h.refreshSpine).not.toHaveBeenCalled();
  });
});

describe("snapshots of days that lost focus", () => {
  it("a_peer_edit_reaches_the_preview_of_an_unfocused_day", async () => {
    hooks([D1]);
    recordSnapshot(TODAY, { page: meta(TODAY), outline: [] });
    api.openExistingPage.mockImplementation(async (s: string) => ({
      ...view(s),
      outline: [{ id: "peer-block" }],
    }));
    await refreshStreamAfterPeer(D1);
    expect(daySnapshots().get(TODAY)?.outline).toEqual([{ id: "peer-block" }]);
  });

  it("a_peer_delete_drops_the_snapshot", async () => {
    hooks([D1]);
    recordSnapshot(TODAY, { page: meta(TODAY), outline: [] });
    api.openExistingPage.mockRejectedValue(new Error("page not found"));
    await refreshStreamAfterPeer(D1);
    expect(daySnapshots().has(TODAY)).toBe(false);
  });
});

describe("wake", () => {
  const away = (currentSlug: string | null, today: string, last: string | null, ms: number) =>
    shouldWakeToToday({ lastSeenToday: last, today, currentSlug, hiddenForMs: ms, editing: false });

  it("wake_after_30min_on_focused_old_day: the anchor, not the focused day, is asked", () => {
    hooks([D1]);
    expect(wakeSlug()).toBe(TODAY);
    expect(away(wakeSlug(), TODAY, TODAY, 31 * 60_000)).toBe(false);
  });

  it("wake_when_the_day_turned_reanchors", () => {
    hooks([D1]);
    setAnchorSlug(D1);
    expect(away(wakeSlug(), TODAY, D1, 60_000)).toBe(true);
  });

  it("without_a_stream_the_open_page_is_asked", () => {
    expect(wakeSlug()).toBe(D1);
    hooks([D1]);
    setStreamEnabled(false, null);
    expect(wakeSlug()).toBe(D1);
  });
});

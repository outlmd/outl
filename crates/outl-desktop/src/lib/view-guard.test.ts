import { beforeEach, describe, expect, it, vi } from "vitest";

import type { PageMeta, PageView } from "@outl/shared/api/types";

import {
  applyPluginReply,
  applyPluginView,
  applyViewIfCurrent,
  applyViewIfShown,
  clearEditingIfStill,
  takeDeferredRefresh,
} from "./view-guard";
import { daySnapshots, recordSnapshot, resetStreamSlice } from "./journal-stream-store";
import { appState, setAppState } from "./store";

const playPluginViews = vi.hoisted(() => vi.fn());
vi.mock("./plugin-views", () => ({ playPluginViews }));
vi.mock("./outline-navigation", () => ({
  applyView: vi.fn((v: PageView) => setAppState("page", v.page)),
}));

function view(slug: string): PageView {
  return {
    page: { id: `id-${slug}`, slug, title: slug, kind: "journal" } as PageMeta,
    outline: [],
    backlinks: [],
    backlinks_order: "newest",
    page_properties: [],
    warnings: [],
  } as unknown as PageView;
}

describe("view guard", () => {
  beforeEach(() => {
    setAppState("page", view("2026-12-06").page);
    setAppState("editingBlockId", null);
  });

  it("applies a reply that still belongs to the open page", () => {
    const applied = applyViewIfCurrent("id-2026-12-06", view("2026-12-06"));
    expect(applied).toBe(true);
    expect(appState.page?.id).toBe("id-2026-12-06");
  });

  it("stale_commit_reply_does_not_steal_focus", () => {
    // Edit today, click yesterday: the page in the store is now yesterday
    // when today's commit reply lands.
    setAppState("page", view("2026-12-05").page);
    const applied = applyViewIfCurrent("id-2026-12-06", view("2026-12-06"));
    expect(applied).toBe(false);
    expect(appState.page?.id).toBe("id-2026-12-05");
  });

  it("stale_commit_reply_keeps_the_new_editing_id", () => {
    setAppState("editingBlockId", "blk-yesterday");
    clearEditingIfStill("blk-today");
    expect(appState.editingBlockId).toBe("blk-yesterday");
  });

  it("clears editing when it is still the committed block", () => {
    setAppState("editingBlockId", "blk-today");
    clearEditingIfStill("blk-today");
    expect(appState.editingBlockId).toBeNull();
  });

  it("stale_plugin_hook_reply_is_dropped", () => {
    setAppState("page", view("2026-12-05").page);
    const hooked = { view: view("2026-12-06") };
    const applied = hooked.view
      ? applyViewIfCurrent("id-2026-12-06", hooked.view)
      : false;
    expect(applied).toBe(false);
    expect(appState.page?.id).toBe("id-2026-12-05");
  });

  it("a_reply_about_another_page_is_dropped_by_applyViewIfShown", () => {
    setAppState("page", view("2026-12-05").page);
    expect(applyViewIfShown(view("2026-12-06"))).toBe(false);
    expect(appState.page?.id).toBe("id-2026-12-05");
    expect(applyViewIfShown(view("2026-12-05"))).toBe(true);
  });

  it("a_refused_reply_refreshes_the_snapshot_of_its_day", () => {
    resetStreamSlice();
    const stale = view("2026-12-06");
    recordSnapshot("2026-12-06", { page: stale.page, outline: [] });
    setAppState("page", view("2026-12-05").page);
    const fresh = {
      ...view("2026-12-06"),
      outline: [{ id: "b1", text: "call dentist" }],
    } as unknown as PageView;
    expect(applyViewIfShown(fresh)).toBe(false);
    expect(daySnapshots().get("2026-12-06")?.outline).toHaveLength(1);
    // No snapshot, nothing is invented for a day that was never previewed.
    resetStreamSlice();
    applyViewIfShown(fresh);
    expect(daySnapshots().has("2026-12-06")).toBe(false);
  });
});

describe("plugin replies that land late", () => {
  beforeEach(() => {
    setAppState("page", view("2026-12-06").page);
    setAppState("editingBlockId", null);
    setAppState("lastError", null);
    takeDeferredRefresh();
    playPluginViews.mockClear();
  });

  const reply = (over = {}) => ({
    applied: 1,
    notifications: [] as string[],
    errors: [] as string[],
    views: [] as string[],
    view: view("2026-12-06"),
    ...over,
  });

  it("a_late_reply_after_navigation_is_dropped", () => {
    setAppState("page", view("2026-12-05").page);
    const apply = vi.fn();
    expect(applyPluginView(view("2026-12-06"), apply)).toBe("dropped");
    expect(apply).not.toHaveBeenCalled();
    // Navigating away is not an edit: nothing to catch up on.
    expect(takeDeferredRefresh()).toBe(false);
  });

  it("a_late_reply_while_editing_does_not_apply_and_catches_up_after", () => {
    setAppState("editingBlockId", "blk-1");
    const apply = vi.fn();
    expect(applyPluginView(view("2026-12-06"), apply)).toBe("deferred");
    expect(apply).not.toHaveBeenCalled();
    expect(appState.editingBlockId).toBe("blk-1");
    // The shell drains this once the edit ends, once.
    expect(takeDeferredRefresh()).toBe(true);
    expect(takeDeferredRefresh()).toBe(false);
  });

  it("applies when the page is shown and nothing is edited", () => {
    const apply = vi.fn();
    expect(applyPluginView(view("2026-12-06"), apply)).toBe("applied");
    expect(apply).toHaveBeenCalledTimes(1);
  });

  it("notifications_and_errors_show_whatever_page_is_open", () => {
    setAppState("page", view("2026-12-05").page);
    setAppState("editingBlockId", "blk-1");
    const apply = vi.fn();
    applyPluginReply(
      reply({ notifications: ["synced"], errors: ["boom"], views: ["<p>x</p>"] }),
      apply,
    );
    expect(appState.lastError).toBe("plugin: boom");
    expect(apply).not.toHaveBeenCalled();
    expect(playPluginViews).toHaveBeenCalledWith(["<p>x</p>"]);
  });
});

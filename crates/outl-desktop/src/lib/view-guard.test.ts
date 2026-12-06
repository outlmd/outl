import { beforeEach, describe, expect, it, vi } from "vitest";

import type { PageMeta, PageView } from "@outl/shared/api/types";

import { applyViewIfCurrent, applyViewIfShown, clearEditingIfStill } from "./view-guard";
import { daySnapshots, recordSnapshot, resetStreamSlice } from "./journal-stream-store";
import { appState, setAppState } from "./store";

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

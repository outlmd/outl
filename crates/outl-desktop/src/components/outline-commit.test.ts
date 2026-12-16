import { afterEach, describe, expect, it, vi } from "vitest";

import type { PageView } from "@outl/shared/api/types";

vi.mock("@outl/shared/api/commands", () => ({
  editBlock: vi.fn(),
  pluginSyncHooks: vi.fn(),
}));

import { editBlock, pluginSyncHooks } from "@outl/shared/api/commands";
import { createCommitOps, type CommitOpsDeps } from "./outline-commit";

function makeView(over: Partial<PageView> = {}): PageView {
  return {
    page: { id: "page-1", slug: "today", kind: "journal", title: "", icon: null },
    outline: [],
    warnings: [],
    page_properties: [],
    backlinks: [],
    ...over,
  } as unknown as PageView;
}

async function handleError<T>(p: Promise<T>): Promise<T | undefined> {
  try {
    return await p;
  } catch {
    return undefined;
  }
}

function makeDeps(): CommitOpsDeps {
  return {
    pageId: vi.fn(() => "page-1"),
    handleError,
    applyViewIfCurrent: vi.fn(() => true),
    clearEditingIfStill: vi.fn(),
    markSaved: vi.fn(),
    setLastError: vi.fn(),
    playPluginViews: vi.fn(),
  };
}

afterEach(() => vi.clearAllMocks());

describe("createCommitOps — onSaveDraft", () => {
  it("writes the draft and leaves the outline and the edit alone", async () => {
    vi.mocked(editBlock).mockResolvedValue(makeView());
    const deps = makeDeps();

    await createCommitOps(deps).onSaveDraft("blk-1", "amanhã");

    expect(editBlock).toHaveBeenCalledWith("page-1", "blk-1", "amanhã");
    expect(deps.markSaved).toHaveBeenCalledWith("blk-1");
    expect(
      deps.applyViewIfCurrent,
      "applying the reply re-renders the row under the caret",
    ).not.toHaveBeenCalled();
    expect(deps.clearEditingIfStill).not.toHaveBeenCalled();
    expect(pluginSyncHooks, "plugin hooks wait for the commit").not.toHaveBeenCalled();
  });

  it("ends the edit when the block left the tree meanwhile", async () => {
    // The backend kept the text in a new block. Staying would re-target
    // the next commit as well and keep the text twice.
    const view = makeView({
      dropped_edit: { block: "blk-1", kept_as: "blk-2", message: "kept" },
    } as Partial<PageView>);
    vi.mocked(editBlock).mockResolvedValue(view);
    const deps = makeDeps();

    await createCommitOps(deps).onSaveDraft("blk-1", "amanhã");

    expect(deps.applyViewIfCurrent).toHaveBeenCalledWith("page-1", view);
    expect(deps.clearEditingIfStill).toHaveBeenCalledWith("blk-1");
    expect(deps.markSaved).not.toHaveBeenCalled();
  });

  it("stays in the block when the save fails", async () => {
    vi.mocked(editBlock).mockRejectedValue(new Error("disk full"));
    const deps = makeDeps();

    await createCommitOps(deps).onSaveDraft("blk-1", "amanhã");

    expect(deps.markSaved).not.toHaveBeenCalled();
    expect(deps.clearEditingIfStill).not.toHaveBeenCalled();
  });
});

describe("createCommitOps — onCommit", () => {
  it("applies the reply, marks it saved and leaves edit mode", async () => {
    const view = makeView();
    vi.mocked(editBlock).mockResolvedValue(view);
    vi.mocked(pluginSyncHooks).mockResolvedValue(undefined as never);
    const deps = makeDeps();

    await createCommitOps(deps).onCommit("blk-1", "texto");

    expect(deps.applyViewIfCurrent).toHaveBeenCalledWith("page-1", view);
    expect(deps.markSaved).toHaveBeenCalledWith("blk-1");
    expect(deps.clearEditingIfStill).toHaveBeenCalledWith("blk-1");
    expect(pluginSyncHooks).toHaveBeenCalledWith("page-1");
  });
});

import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@outl/shared/api/commands", () => ({ pluginSyncHooks: vi.fn() }));

import { pluginSyncHooks } from "@outl/shared/api/commands";
import { syncHooks } from "./sync-hooks";

afterEach(() => vi.clearAllMocks());

describe("syncHooks", () => {
  it("runs one more sweep after the one in flight, so an edit committed meanwhile is dispatched", async () => {
    let release!: (v: unknown) => void;
    vi.mocked(pluginSyncHooks)
      .mockReturnValueOnce(new Promise((r) => (release = r)) as never)
      .mockResolvedValueOnce({ errors: [], views: [] } as never);

    const first = syncHooks("page-1");
    const second = syncHooks("page-1");
    const third = syncHooks("page-2");
    expect(pluginSyncHooks).toHaveBeenCalledTimes(1);

    release({ errors: [], views: [] });
    await Promise.all([first, second, third]);
    expect(pluginSyncHooks).toHaveBeenCalledTimes(2);
    expect(pluginSyncHooks).toHaveBeenLastCalledWith("page-2");
  });

  it("copes with a call that does not return a promise", async () => {
    vi.mocked(pluginSyncHooks).mockReturnValue(undefined as never);
    await expect(syncHooks("page-1")).resolves.toBeUndefined();
    await expect(syncHooks("page-1")).resolves.toBeUndefined();
  });

  it("plays a hook's overlay and errors once, however many commits waited for the sweep", async () => {
    let release!: (v: unknown) => void;
    vi.mocked(pluginSyncHooks)
      .mockReturnValueOnce(new Promise((r) => (release = r)) as never)
      .mockResolvedValueOnce({ errors: ["boom"], views: ["<b>confetti</b>"] } as never);

    const first = syncHooks("page-1");
    const waiters = [syncHooks("page-1"), syncHooks("page-1"), syncHooks("page-1")];
    release({ errors: [], views: [] });
    await first;
    const replies = await Promise.all(waiters);
    expect(replies.flatMap((r) => r.views)).toEqual(["<b>confetti</b>"]);
    expect(replies.flatMap((r) => r.errors)).toEqual(["boom"]);
  });
});

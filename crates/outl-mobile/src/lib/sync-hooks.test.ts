import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@outl/shared/api/commands", () => ({ pluginSyncHooks: vi.fn() }));

import { pluginSyncHooks } from "@outl/shared/api/commands";
import { syncHooks } from "./sync-hooks";

afterEach(() => vi.clearAllMocks());

describe("syncHooks (phone)", () => {
  it("starts one sync call for 50 commits against a host that never answers", () => {
    vi.mocked(pluginSyncHooks).mockReturnValue(new Promise(() => {}));
    for (let i = 0; i < 50; i++) void syncHooks("p1");
    expect(pluginSyncHooks).toHaveBeenCalledTimes(1);
  });

  it("runs exactly one trailing sweep for commits during one, and plays its overlay once", async () => {
    // Fresh module: the test above leaves its sweep pending for good.
    vi.resetModules();
    const { pluginSyncHooks } = await import("@outl/shared/api/commands");
    const { syncHooks } = await import("./sync-hooks");
    let release!: (v: unknown) => void;
    vi.mocked(pluginSyncHooks)
      .mockReset()
      .mockReturnValueOnce(new Promise((r) => (release = r)) as never)
      .mockResolvedValueOnce({ errors: [], views: ["<b>confetti</b>"] } as never);
    const first = syncHooks("p1");
    const waiters = [syncHooks("p1"), syncHooks("p1"), syncHooks("p1")];
    release({ errors: [], views: [] });
    await first;
    const replies = await Promise.all(waiters);
    expect(pluginSyncHooks).toHaveBeenCalledTimes(2);
    expect(replies.flatMap((r) => r.views)).toEqual(["<b>confetti</b>"]);
  });
});

describe("Journal.tsx", () => {
  it("sweeps through the coalesced syncHooks, never pluginSyncHooks directly", async () => {
    const { readFileSync } = await import("node:fs");
    const src = readFileSync("src/components/Journal.tsx", "utf8");
    expect(src).toMatch(/import \{ syncHooks \} from "\.\.\/lib\/sync-hooks"/);
    expect(src).toMatch(/await syncHooks\(/);
    expect(src).not.toMatch(/pluginSyncHooks/);
  });
});

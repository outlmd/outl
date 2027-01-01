import { beforeEach, describe, expect, it, vi } from "vitest";
import { pluginList } from "@outl/shared/api/commands";

import { MOBILE_ACTIONS } from "./palette-actions";
import { builtinCommandDescriptors, loadToolbarCommands } from "./toolbar-commands";

vi.mock("@outl/shared/api/commands", () => ({ pluginList: vi.fn() }));

describe("toolbar command descriptors", () => {
  beforeEach(() => {
    vi.mocked(pluginList).mockReset();
  });

  it("has one entry per mobile action, without asking the backend", () => {
    const list = builtinCommandDescriptors();
    expect(list.map((c) => c.id)).toEqual(MOBILE_ACTIONS.map((a) => `cmd:${a.action}`));
    expect(list[0].keywords).toEqual(["journal", "day"]);
    expect(pluginList).not.toHaveBeenCalled();
  });

  it("appends the installed plugins' commands", async () => {
    vi.mocked(pluginList).mockResolvedValue([
      { plugin_id: "words", command_id: "count", title: "Count words" },
    ]);
    const list = await loadToolbarCommands();
    expect(list).toHaveLength(MOBILE_ACTIONS.length + 1);
    expect(list.at(-1)).toEqual({
      id: "plugin:words:count",
      label: "Count words",
      keywords: ["words", "count"],
    });
  });

  it("names a plugin command with a blank title after its id", async () => {
    vi.mocked(pluginList).mockResolvedValue([
      { plugin_id: "words", command_id: "count", title: "  " },
    ]);
    const list = await loadToolbarCommands();
    expect(list.at(-1)?.label).toBe("count");
  });

  it("rejects when the plugin list fails", async () => {
    vi.mocked(pluginList).mockRejectedValue(new Error("host down"));
    await expect(loadToolbarCommands()).rejects.toThrow("host down");
  });
});

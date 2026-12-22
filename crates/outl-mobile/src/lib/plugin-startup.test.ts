import { afterEach, describe, expect, it, vi } from "vitest";

const core = vi.hoisted(() => ({ invoke: vi.fn(async () => []) }));
vi.mock("@tauri-apps/api/core", () => core);
vi.mock("@tauri-apps/api/event", () => ({ listen: async () => () => {} }));

import { installPluginStartup } from "./plugin-startup";

afterEach(() => core.invoke.mockClear());

describe("installPluginStartup", () => {
  it("reports the foreground and starts the update check", async () => {
    const stop = installPluginStartup();
    await vi.waitFor(() => expect(core.invoke).toHaveBeenCalledWith("plugin_updates_recheck"));
    expect(core.invoke).toHaveBeenCalledWith("plugin_set_foreground", { active: true });
    stop();
  });
});

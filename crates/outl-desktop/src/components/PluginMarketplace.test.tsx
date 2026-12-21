/**
 * A plugin the device paused stays listed with its reason and a Resume button,
 * which asks the host to lift the pause. Removing the button leaves a paused
 * plugin with no way back but the CLI, which the desktop app does not read.
 */
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

import { invoke } from "@tauri-apps/api/core";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => []), isTauri: () => false }));

import { PluginMarketplace } from "./PluginMarketplace";
import { setAppState } from "../lib/store";

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  document.body.innerHTML = "";
  setAppState("marketplaceOpen", false);
});

const row = {
  id: "app.outl.demo",
  name: "Demo",
  description: "Demo",
  author: null,
  category: null,
  capabilities: [],
  permissions: [],
  latest: "1.0.0",
  installed: true,
  enabled: true,
  compatible: true,
  incompatible_reason: null,
  paused: "Demo (app.outl.demo) is paused: it was stopped 3 times in a row. Resume it in Settings, Plugins.",
};

describe("PluginMarketplace paused plugin", () => {
  it("shows why it is paused and Resume asks the host to lift it", async () => {
    const calls: string[] = [];
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      calls.push(cmd);
      return cmd === "plugin_registry_list" ? [row] : [];
    });
    setAppState("marketplaceOpen", true);
    const host = document.createElement("div");
    document.body.appendChild(host);
    dispose = render(() => <PluginMarketplace />, host);

    await vi.waitFor(() => expect(document.body.textContent).toContain("is paused"));
    const resume = [...document.querySelectorAll("button")].find((b) => b.textContent?.trim() === "Resume");
    expect(resume).toBeDefined();
    resume!.click();

    await vi.waitFor(() => expect(calls).toContain("plugin_resume"));
  });
});

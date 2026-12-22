/**
 * A plugin the device paused stays listed with its reason and a Resume button,
 * which asks the host to lift the pause. Removing the button leaves a paused
 * plugin with no way back but the CLI, which the desktop app does not read.
 */
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

import { invoke } from "@tauri-apps/api/core";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => []), isTauri: () => false }));

vi.mock("../lib/confirm", () => ({ askConfirm: vi.fn(async () => true) }));

import { pluginUpdateCount } from "@outl/shared/plugins";
import { askConfirm } from "../lib/confirm";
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
  installed_version: "1.0.0",
  update: null,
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

describe("PluginMarketplace update", () => {
  const upd = { installed_version: "0.1.0", update: "0.2.0", paused: null };
  const btn = (label: string) =>
    [...document.querySelectorAll("button")].find((b) => b.textContent?.trim() === label);
  const buttons = () => [...document.querySelectorAll("button")].map((b) => b.textContent?.trim());

  async function open(rows: unknown[], reply?: (cmd: string, args: unknown) => unknown) {
    const calls: Array<[string, unknown]> = [];
    vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
      calls.push([cmd, args]);
      if (cmd === "plugin_registry_list") return rows;
      const out = reply?.(cmd, args);
      if (out instanceof Error) throw out;
      return out ?? [];
    });
    setAppState("marketplaceOpen", true);
    const host = document.createElement("div");
    document.body.appendChild(host);
    dispose = render(() => <PluginMarketplace />, host);
    await vi.waitFor(() => expect(document.body.textContent).toContain("Demo"));
    return calls;
  }

  it("shows the installed version and the Update button first", async () => {
    await open([{ ...row, ...upd }]);
    expect(document.body.textContent).toContain("installed 0.1.0");
    const list = buttons();
    expect(list[list.indexOf("Update to 0.2.0") + 1]).toBe("Settings");
    expect(list.indexOf("Update to 0.2.0")).toBeLessThan(list.indexOf("Disable"));
  });

  it("asks before updating and calls nothing on cancel", async () => {
    vi.mocked(askConfirm).mockResolvedValueOnce(false);
    const calls = await open([{ ...row, ...upd }]);
    btn("Update to 0.2.0")!.click();
    await vi.waitFor(() => expect(askConfirm).toHaveBeenCalled());
    expect(vi.mocked(askConfirm).mock.calls.at(-1)![0]).toMatchObject({
      title: "Update Demo to 0.2.0?",
      message: "0.1.0 → 0.2.0. Settings, secrets and stored data are kept.",
    });
    await new Promise((r) => setTimeout(r, 20));
    expect(calls.map(([c]) => c)).not.toContain("plugin_update");
  });

  it("shows the version and an Update button in the Settings panel", async () => {
    const calls = await open([{ ...row, ...upd }], (cmd) =>
      cmd === "plugin_update" ? { status: "updated", name: "Demo", version: "0.2.0" } : undefined,
    );
    btn("Settings")!.click();
    await vi.waitFor(() => expect(document.body.textContent).toContain("Version 0.1.0"));
    expect(document.body.textContent).toContain("0.2.0 available");
    btn("Update")!.click();
    await vi.waitFor(() => expect(calls).toContainEqual(["plugin_update", { id: "app.outl.demo", approved: [] }]));
  });

  it("has the auto-update switch, off, wired to the backend", async () => {
    const calls = await open([{ ...row, ...upd }], (cmd) => (cmd === "plugin_auto_update_get" ? false : undefined));
    const box = document.querySelector<HTMLInputElement>('input[type="checkbox"]')!;
    expect(document.body.textContent).toContain("Update plugins automatically");
    await vi.waitFor(() => expect(calls.map(([c]) => c)).toContain("plugin_auto_update_get"));
    expect(box.checked).toBe(false);
    box.checked = true;
    box.dispatchEvent(new Event("change", { bubbles: true }));
    await vi.waitFor(() => expect(calls).toContainEqual(["plugin_auto_update_set", { enabled: true }]));
  });

  it("marks a disabled plugin with its version", async () => {
    await open([{ ...row, ...upd, enabled: false }]);
    expect(document.body.textContent).toContain("disabled 0.1.0");
  });

  it("updates in place and refreshes the list", async () => {
    const calls = await open([{ ...row, ...upd }], (cmd) =>
      cmd === "plugin_update" ? { status: "updated", name: "Demo", version: "0.2.0" } : undefined,
    );
    btn("Update to 0.2.0")!.click();
    await vi.waitFor(() => expect(calls.filter(([c]) => c === "plugin_registry_list")).toHaveLength(2));
    expect(calls).toContainEqual(["plugin_update", { id: "app.outl.demo", approved: [] }]);
  });

  it("the dot's count follows the rows: gone after the update", async () => {
    const rows = [{ ...row, ...upd }];
    await open(rows, (cmd) => {
      if (cmd !== "plugin_update") return undefined;
      rows[0] = { ...row, paused: "", installed_version: "0.2.0", update: null } as never;
      return { status: "updated", name: "Demo", version: "0.2.0" };
    });
    await vi.waitFor(() => expect(pluginUpdateCount()).toBe(1));
    btn("Update to 0.2.0")!.click();
    await vi.waitFor(() => expect(pluginUpdateCount()).toBe(0));
  });

  it("reopening drops an ask left open", async () => {
    await open([{ ...row, ...upd }], (cmd) =>
      cmd === "plugin_update"
        ? { status: "needs_approval", name: "Demo", version: "0.2.0", permissions: ["network:x"] }
        : undefined,
    );
    btn("Update to 0.2.0")!.click();
    await vi.waitFor(() => expect(btn("Allow and update")).toBeDefined());
    setAppState("marketplaceOpen", false);
    setAppState("marketplaceOpen", true);
    await vi.waitFor(() => expect(btn("Update to 0.2.0")).toBeDefined());
    expect(btn("Allow and update")).toBeUndefined();
  });

  it("asks before new permissions and installs only after Allow and update", async () => {
    let n = 0;
    const calls = await open([{ ...row, ...upd }], (cmd) =>
      cmd === "plugin_update"
        ? ++n === 1
          ? { status: "needs_approval", name: "Demo", version: "0.2.0", permissions: ["network:api.example.com"] }
          : { status: "updated", name: "Demo", version: "0.2.0" }
        : undefined,
    );
    btn("Update to 0.2.0")!.click();
    await vi.waitFor(() => expect(document.body.textContent).toContain("Version 0.2.0 asks for new permissions:"));
    expect(document.body.textContent).toContain("network:api.example.com");
    expect(calls.filter(([c]) => c === "plugin_update")).toHaveLength(1);
    await vi.waitFor(() => expect(btn("Allow and update")!.disabled).toBe(false));
    btn("Allow and update")!.click();
    await vi.waitFor(() =>
      expect(calls).toContainEqual(["plugin_update", { id: "app.outl.demo", approved: ["network:api.example.com"] }]),
    );
    await vi.waitFor(() => expect(document.body.textContent).not.toContain("asks for new permissions"));
  });

  it("Not now closes the question and never calls the backend again", async () => {
    const calls = await open([{ ...row, ...upd }], (cmd) =>
      cmd === "plugin_update"
        ? { status: "needs_approval", name: "Demo", version: "0.2.0", permissions: ["network:x"] }
        : undefined,
    );
    btn("Update to 0.2.0")!.click();
    await vi.waitFor(() => expect(btn("Not now")).toBeDefined());
    btn("Not now")!.click();
    await vi.waitFor(() => expect(document.body.textContent).not.toContain("asks for new permissions"));
    expect(calls.filter(([c]) => c === "plugin_update")).toHaveLength(1);
    expect(btn("Update to 0.2.0")).toBeDefined();
  });

  it("shows a line, not a button, when this outl cannot run the update", async () => {
    await open([{ ...row, ...upd, compatible: false, incompatible_reason: "needs plugin API 1.3" }]);
    expect(btn("Update to 0.2.0")).toBeUndefined();
    expect(document.body.textContent).toContain("Update 0.2.0 needs a newer outl · needs plugin API 1.3");
    expect(btn("Disable")).toBeDefined();
  });

  it("puts a failure in the error area and keeps the old row", async () => {
    await open([{ ...row, ...upd }], (cmd) => (cmd === "plugin_update" ? new Error("download failed") : undefined));
    btn("Update to 0.2.0")!.click();
    await vi.waitFor(() => expect(document.body.textContent).toContain("download failed"));
    expect(document.body.textContent).toContain("installed 0.1.0");
    expect(btn("Update to 0.2.0")).toBeDefined();
  });

  it("lists rows with an update first when not searching", async () => {
    await open([
      { ...row, id: "a", name: "Alpha" },
      { ...row, ...upd, id: "b", name: "Demo" },
    ]);
    const text = document.body.textContent ?? "";
    expect(text.indexOf("Demo")).toBeLessThan(text.indexOf("Alpha"));
  });
});

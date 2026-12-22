import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => undefined), isTauri: () => false }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));

import { invoke } from "@tauri-apps/api/core";
import type { RegistryItem } from "../api/plugins";
import { AutoUpdateToggle } from "./AutoUpdateToggle";
import { PluginUpdateInfo } from "./PluginUpdateInfo";
import { syncPluginUpdateCount } from "./update-check";

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  document.body.innerHTML = "";
  syncPluginUpdateCount([]);
});

const row = { id: "p", name: "P", installed: true, installed_version: "1.0.0", update: "1.1.0", compatible: true } as RegistryItem;

function mount(ui: () => import("solid-js").JSX.Element) {
  const host = document.createElement("div");
  document.body.appendChild(host);
  dispose = render(ui, host);
}
const button = () => document.querySelector("button");

describe("PluginUpdateInfo", () => {
  it("shows only the version when nothing is waiting", () => {
    mount(() => <PluginUpdateInfo pluginId="p" installed="1.0.0" onUpdate={() => {}} />);
    expect(document.body.textContent).toContain("Version 1.0.0");
    expect(button()).toBeNull();
  });

  it("offers the update and reports what to confirm", () => {
    syncPluginUpdateCount([row]);
    const onUpdate = vi.fn();
    mount(() => <PluginUpdateInfo pluginId="p" installed="1.0.0" onUpdate={onUpdate} />);
    expect(document.body.textContent).toContain("1.1.0 available");
    button()!.click();
    expect(onUpdate).toHaveBeenCalledWith({ id: "p", name: "P", from: "1.0.0", to: "1.1.0" });
  });

  it("disables the button while busy", () => {
    syncPluginUpdateCount([row]);
    mount(() => <PluginUpdateInfo pluginId="p" installed="1.0.0" busy onUpdate={() => {}} />);
    expect(button()!.disabled).toBe(true);
  });
});

describe("AutoUpdateToggle", () => {
  it("reads the setting, off by default, and writes a change", async () => {
    const calls: Array<[string, unknown]> = [];
    vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
      calls.push([cmd, args]);
      return cmd === "plugin_auto_update_get" ? false : undefined;
    });
    mount(() => <AutoUpdateToggle onError={() => {}} />);
    const box = document.querySelector("input")!;
    await vi.waitFor(() => expect(calls).toContainEqual(["plugin_auto_update_get", undefined]));
    expect(box.checked).toBe(false);
    expect(document.body.textContent).toContain("Only updates that ask for no new permissions.");
    box.checked = true;
    box.dispatchEvent(new Event("change", { bubbles: true }));
    await vi.waitFor(() => expect(calls).toContainEqual(["plugin_auto_update_set", { enabled: true }]));
  });

  it("reports a failed write and stays off", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "plugin_auto_update_set") throw new Error("disk full");
      return false;
    });
    const onError = vi.fn();
    mount(() => <AutoUpdateToggle onError={onError} />);
    const box = document.querySelector("input")!;
    box.checked = true;
    box.dispatchEvent(new Event("change", { bubbles: true }));
    await vi.waitFor(() => expect(onError).toHaveBeenCalledWith("disk full"));
    expect(box.checked).toBe(false);
  });
});

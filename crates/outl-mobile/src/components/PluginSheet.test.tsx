/**
 * The plugin sheet closes with the same drag-down gesture as every other
 * bottom sheet (#364: consistent gestures), and shows a plugin this outl
 * cannot run as disabled, with the reason.
 */
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

import { invoke } from "@tauri-apps/api/core";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => []), isTauri: () => false }));

import { PluginSheet } from "./PluginSheet";

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  document.body.innerHTML = "";
});

function mount() {
  const onClose = vi.fn();
  const host = document.createElement("div");
  document.body.appendChild(host);
  dispose = render(
    () => (
      <PluginSheet open pageId={null} onClose={onClose} onMessage={() => {}} onView={() => {}} onViews={() => {}} />
    ),
    host,
  );
  return { onClose, handle: document.querySelector<HTMLElement>('[aria-label="Drag to close"]') };
}

const pointer = (type: string, clientY: number) =>
  new MouseEvent(type, { bubbles: true, clientY }) as unknown as PointerEvent;

describe("PluginSheet drag", () => {
  it("closes past the threshold", () => {
    const { onClose, handle } = mount();
    expect(handle).not.toBeNull();
    handle!.dispatchEvent(pointer("pointerdown", 100));
    handle!.dispatchEvent(pointer("pointermove", 300));
    handle!.dispatchEvent(pointer("pointerup", 300));
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("springs back on a short drag", () => {
    const { onClose, handle } = mount();
    handle!.dispatchEvent(pointer("pointerdown", 100));
    handle!.dispatchEvent(pointer("pointermove", 130));
    handle!.dispatchEvent(pointer("pointerup", 130));
    expect(onClose).not.toHaveBeenCalled();
  });
});

describe("PluginSheet marketplace", () => {
  it("shows an incompatible plugin disabled, with why", async () => {
    const row = {
      id: "app.outl.examples.reader",
      name: "Reader",
      description: "Read later",
      author: null,
      category: null,
      capabilities: ["page-view"],
      permissions: [],
      latest: "1.0.0",
      installed: false,
      enabled: false,
      installed_version: null,
      update: null,
      compatible: false,
      incompatible_reason: "unknown capability page-view",
    };
    vi.mocked(invoke).mockImplementation(async (cmd: string) =>
      cmd === "plugin_registry_list" ? [row] : [],
    );
    mount();
    await vi.waitFor(() => expect(document.body.textContent).toContain("Reader"));
    const install = [...document.querySelectorAll("button")].find((b) => b.textContent === "Install");
    expect(install).toBeDefined();
    expect(install!.disabled).toBe(true);
    expect(document.body.textContent).toContain("Needs a newer outl");
    expect(document.body.textContent).toContain("unknown capability page-view");
  });

  it("shows a paused plugin with what happened and a Resume that lifts it", async () => {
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
    const calls: string[] = [];
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      calls.push(cmd);
      return cmd === "plugin_registry_list" ? [row] : [];
    });
    mount();
    await vi.waitFor(() => expect(document.body.textContent).toContain("is paused"));
    const resume = [...document.querySelectorAll("button")].find((b) => b.textContent === "Resume");
    expect(resume).toBeDefined();
    resume!.click();
    await vi.waitFor(() => expect(calls).toContain("plugin_resume"));
  });
});

describe("PluginSheet update", () => {
  const row = {
    id: "app.outl.demo",
    name: "Demo",
    description: "Demo",
    author: null,
    category: null,
    capabilities: [],
    permissions: [],
    latest: "0.2.0",
    installed: true,
    enabled: true,
    installed_version: "0.1.0",
    update: "0.2.0",
    compatible: true,
    incompatible_reason: null,
    paused: null,
  };
  const btn = (label: string) =>
    [...document.querySelectorAll("button")].find((b) => b.textContent?.trim() === label);

  const dialogBtn = (label: string) =>
    [...document.querySelectorAll('[role="alertdialog"] button')].find((b) => b.textContent?.trim() === label) as
      | HTMLButtonElement
      | undefined;
  /** Click the row's update button and accept the confirmation. */
  async function updateYes() {
    btn("Update to 0.2.0")!.click();
    await vi.waitFor(() => expect(dialogBtn("Update")).toBeDefined());
    dialogBtn("Update")!.click();
  }

  async function open(rows: unknown[], onMessage = () => {}, reply?: (cmd: string) => unknown) {
    const calls: Array<[string, unknown]> = [];
    vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
      calls.push([cmd, args]);
      if (cmd === "plugin_registry_list") return rows;
      const out = reply?.(cmd);
      if (out instanceof Error) throw out;
      return out ?? [];
    });
    const host = document.createElement("div");
    document.body.appendChild(host);
    dispose = render(
      () => <PluginSheet open pageId={null} onClose={() => {}} onMessage={onMessage} onView={() => {}} onViews={() => {}} />,
      host,
    );
    await vi.waitFor(() => expect(document.body.textContent).toContain("Demo"));
    return calls;
  }

  it("shows the version and Update as the first button, and updates in place", async () => {
    const calls = await open([row], undefined, (cmd) =>
      cmd === "plugin_update" ? { status: "updated", name: "Demo", version: "0.2.0" } : undefined,
    );
    expect(document.body.textContent).toContain("installed 0.1.0");
    const labels = [...document.querySelectorAll("button")].map((b) => b.textContent?.trim());
    expect(labels.indexOf("Update to 0.2.0")).toBeLessThan(labels.indexOf("Settings"));
    await updateYes();
    await vi.waitFor(() => expect(calls.filter(([c]) => c === "plugin_registry_list")).toHaveLength(2));
    expect(calls).toContainEqual(["plugin_update", { id: "app.outl.demo", approved: [] }]);
  });

  it("asks first, with the versions, and Cancel calls nothing", async () => {
    const calls = await open([row]);
    btn("Update to 0.2.0")!.click();
    await vi.waitFor(() => expect(dialogBtn("Cancel")).toBeDefined());
    expect(document.querySelector('[role="alertdialog"]')!.textContent).toContain("Update Demo to 0.2.0?");
    expect(document.querySelector('[role="alertdialog"]')!.textContent).toContain(
      "0.1.0 → 0.2.0. Settings, secrets and stored data are kept.",
    );
    dialogBtn("Cancel")!.click();
    await vi.waitFor(() => expect(document.querySelector('[role="alertdialog"]')).toBeNull());
    expect(calls.map(([c]) => c)).not.toContain("plugin_update");
  });

  it("shows the version and an Update in Settings, and has the auto-update switch", async () => {
    const calls = await open([row], undefined, (cmd) => (cmd === "plugin_auto_update_get" ? false : undefined));
    expect(document.body.textContent).toContain("Update plugins automatically");
    expect(document.body.textContent).toContain("Only updates that ask for no new permissions.");
    await vi.waitFor(() => expect(calls.map(([c]) => c)).toContain("plugin_auto_update_get"));
    btn("Settings")!.click();
    await vi.waitFor(() => expect(document.body.textContent).toContain("Version 0.1.0"));
    expect(document.body.textContent).toContain("0.2.0 available");
    btn("Update")!.click();
    await vi.waitFor(() => expect(dialogBtn("Update")).toBeDefined());
  });

  it("marks a disabled plugin with its version", async () => {
    await open([{ ...row, enabled: false }]);
    expect(document.body.textContent).toContain("disabled 0.1.0");
  });

  it("asks before new permissions; Not now never calls the backend, Allow and update does", async () => {
    let n = 0;
    const calls = await open([row], undefined, (cmd) =>
      cmd === "plugin_update"
        ? ++n === 1 || n === 2
          ? { status: "needs_approval", name: "Demo", version: "0.2.0", permissions: ["network:x.com"] }
          : { status: "updated", name: "Demo", version: "0.2.0" }
        : undefined,
    );
    await updateYes();
    await vi.waitFor(() => expect(document.body.textContent).toContain("Version 0.2.0 asks for new permissions:"));
    expect(document.body.textContent).toContain("network:x.com");
    btn("Not now")!.click();
    await vi.waitFor(() => expect(document.body.textContent).not.toContain("asks for new permissions"));
    expect(calls.filter(([c]) => c === "plugin_update")).toHaveLength(1);

    await updateYes();
    await vi.waitFor(() => expect(btn("Allow and update")).toBeDefined());
    n = 2;
    await vi.waitFor(() => expect(btn("Allow and update")!.disabled).toBe(false));
    btn("Allow and update")!.click();
    await vi.waitFor(() =>
      expect(calls).toContainEqual(["plugin_update", { id: "app.outl.demo", approved: ["network:x.com"] }]),
    );
  });

  it("shows a line, not a button, when this outl cannot run the update", async () => {
    await open([{ ...row, compatible: false, incompatible_reason: "needs plugin API 1.3" }]);
    expect(btn("Update to 0.2.0")).toBeUndefined();
    expect(document.body.textContent).toContain("Update 0.2.0 needs a newer outl · needs plugin API 1.3");
  });

  it("reports a failure and keeps the old row", async () => {
    const onMessage = vi.fn();
    await open([row], onMessage, (cmd) => (cmd === "plugin_update" ? new Error("download failed") : undefined));
    await updateYes();
    await vi.waitFor(() => expect(onMessage).toHaveBeenCalledWith("download failed"));
    expect(document.body.textContent).toContain("installed 0.1.0");
    expect(btn("Update to 0.2.0")).toBeDefined();
  });
});

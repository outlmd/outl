import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const api = vi.hoisted(() => ({ pluginUpdatesRecheck: vi.fn() }));
vi.mock("../api/commands-plugins", async (orig) => ({
  ...(await orig<typeof import("../api/commands-plugins")>()),
  pluginUpdatesRecheck: api.pluginUpdatesRecheck,
}));

const events = vi.hoisted(() => ({
  handlers: [] as Array<(e: { payload: unknown }) => void>,
  unlisten: vi.fn(),
  listen: vi.fn(),
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: events.listen }));

import type { PluginUpdate, RegistryItem } from "../api/plugins";
import {
  installPluginUpdateCheck,
  pluginUpdateCount,
  pluginUpdateFor,
  recheckPluginUpdates,
  syncPluginUpdateCount,
} from "./update-check";

const upd = (n: number): PluginUpdate[] =>
  Array.from({ length: n }, (_, i) => ({
    id: `p${i}`,
    name: "P",
    installed: "1",
    latest: "2",
    new_permissions: [],
  }));
const emit = (payload: unknown) => events.handlers.forEach((h) => h({ payload }));
const flush = () => new Promise((r) => setTimeout(r, 0));

let uninstall: (() => void) | undefined;

beforeEach(() => {
  events.handlers.length = 0;
  events.unlisten.mockReset();
  events.listen.mockReset();
  events.listen.mockImplementation(async (name: string, h: (e: { payload: unknown }) => void) => {
    expect(name).toBe("plugin-updates");
    events.handlers.push(h);
    return events.unlisten;
  });
  api.pluginUpdatesRecheck.mockReset();
  api.pluginUpdatesRecheck.mockResolvedValue(undefined);
  vi.spyOn(console, "warn").mockImplementation(() => {});
});
afterEach(() => {
  uninstall?.();
  uninstall = undefined;
  vi.restoreAllMocks();
});

describe("installPluginUpdateCheck", () => {
  it("subscribes first, then asks the backend to recheck", async () => {
    uninstall = installPluginUpdateCheck();
    await flush();
    expect(events.listen).toHaveBeenCalledTimes(1);
    expect(api.pluginUpdatesRecheck).toHaveBeenCalledTimes(1);
  });

  it("publishes the list the backend emits", async () => {
    uninstall = installPluginUpdateCheck();
    await flush();
    emit(upd(2));
    expect(pluginUpdateCount()).toBe(2);
    expect(pluginUpdateFor("p1")?.latest).toBe("2");
    expect(pluginUpdateFor("nope")).toBeUndefined();
    emit([]);
    expect(pluginUpdateCount()).toBe(0);
  });

  it("ignores a payload that is not a list", async () => {
    uninstall = installPluginUpdateCheck();
    await flush();
    emit(upd(1));
    emit(null);
    expect(pluginUpdateCount()).toBe(1);
  });

  it("uninstall unlistens and forgets the list", async () => {
    uninstall = installPluginUpdateCheck();
    await flush();
    emit(upd(1));
    uninstall();
    uninstall = undefined;
    expect(events.unlisten).toHaveBeenCalledTimes(1);
    expect(pluginUpdateCount()).toBe(0);
  });

  it("uninstall before the subscription lands still unlistens", async () => {
    uninstall = installPluginUpdateCheck();
    uninstall();
    uninstall = undefined;
    await flush();
    expect(events.unlisten).toHaveBeenCalledTimes(1);
    expect(api.pluginUpdatesRecheck).not.toHaveBeenCalled();
  });

  it("survives a missing event bridge and a failed recheck, silently", async () => {
    events.listen.mockRejectedValue(new Error("no bridge"));
    uninstall = installPluginUpdateCheck();
    await flush();
    expect(pluginUpdateCount()).toBe(0);
    events.listen.mockResolvedValue(events.unlisten);
    api.pluginUpdatesRecheck.mockRejectedValue(new Error("no workspace"));
    recheckPluginUpdates();
    await flush();
    expect(console.warn).toHaveBeenCalled();
  });
});

describe("recheckPluginUpdates", () => {
  it("drops the old workspace's list and asks the backend again", async () => {
    uninstall = installPluginUpdateCheck();
    await flush();
    emit(upd(2));
    recheckPluginUpdates();
    expect(pluginUpdateCount()).toBe(0);
    await flush();
    expect(api.pluginUpdatesRecheck).toHaveBeenCalledTimes(2);
  });
});

describe("syncPluginUpdateCount", () => {
  const row = (over: Partial<RegistryItem>) =>
    ({
      id: "a",
      name: "A",
      installed: true,
      installed_version: "1",
      update: "2",
      compatible: true,
      incompatible_reason: null,
      ...over,
    }) as RegistryItem;

  afterEach(() => syncPluginUpdateCount([]));

  it("lists rows with an update this outl can run", () => {
    syncPluginUpdateCount([row({}), row({ id: "b", compatible: false }), row({ id: "c", update: null }), row({ id: "d", installed: false })]);
    expect(pluginUpdateCount()).toBe(1);
    expect(pluginUpdateFor("a")).toMatchObject({ name: "A", installed: "1", latest: "2" });
  });

  it("keeps the permissions the backend reported for the same version", () => {
    const seen = { id: "a", name: "A", installed: "1", latest: "2", new_permissions: ["secrets"] };
    installPluginUpdateCheck();
    return flush().then(() => {
      emit([seen]);
      syncPluginUpdateCount([row({})]);
      expect(pluginUpdateFor("a")?.new_permissions).toEqual(["secrets"]);
      syncPluginUpdateCount([row({ update: "3" })]);
      expect(pluginUpdateFor("a")?.new_permissions).toEqual([]);
    });
  });
});

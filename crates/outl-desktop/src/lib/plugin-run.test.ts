import { beforeEach, describe, expect, it, vi } from "vitest";

import type { PageMeta, PageView, PluginRunReply } from "@outl/shared/api/types";

const pluginRun = vi.hoisted(() => vi.fn());
vi.mock("@outl/shared/api/commands", () => ({ pluginRun }));
vi.mock("./plugin-views", () => ({ playPluginViews: vi.fn() }));
vi.mock("./outline-navigation", () => ({
  applyView: vi.fn((v: PageView) => setAppState("page", v.page)),
}));

import { runPluginCommand, runningPluginCommands } from "./plugin-run";
import { appState, setAppState } from "./store";

const meta = (slug: string) => ({ id: `id-${slug}`, slug, title: slug, kind: "page" }) as PageMeta;
const view = (slug: string) => ({ page: meta(slug), outline: [] }) as unknown as PageView;
const run = (over: Partial<PluginRunReply> = {}): PluginRunReply => ({
  applied: 1,
  notifications: [],
  errors: [],
  views: [],
  ...over,
});

beforeEach(() => {
  pluginRun.mockReset();
  setAppState("page", meta("a"));
  setAppState("editingBlockId", null);
  setAppState("lastError", null);
});

describe("runPluginCommand", () => {
  it("a_double_trigger_runs_once_and_shows_a_running_state", async () => {
    let release!: (r: PluginRunReply) => void;
    pluginRun.mockReturnValue(new Promise((r) => (release = r)));
    const first = runPluginCommand("todoist", "sync");
    const second = runPluginCommand("todoist", "sync");
    expect(runningPluginCommands()).toEqual(["todoist:sync"]);
    release(run());
    await first;
    await second;
    expect(pluginRun).toHaveBeenCalledTimes(1);
    expect(runningPluginCommands()).toEqual([]);
  });

  it("drops the page of a reply that lands after navigation", async () => {
    let release!: (r: PluginRunReply) => void;
    pluginRun.mockReturnValue(new Promise((r) => (release = r)));
    const p = runPluginCommand("todoist", "sync");
    setAppState("page", meta("b"));
    release(run({ view: view("a"), notifications: ["synced"] }));
    await p;
    expect(appState.page?.slug).toBe("b");
    expect(appState.lastError).toBe("synced");
  });

  it("shows a failure on the status line and frees the key", async () => {
    pluginRun.mockRejectedValue(new Error("offline"));
    await runPluginCommand("todoist", "sync");
    expect(appState.lastError).toBe("offline");
    expect(runningPluginCommands()).toEqual([]);
  });
});

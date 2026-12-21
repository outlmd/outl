/**
 * The `/` menu opens with the app's own rows the moment it is asked for.
 * A plugin list that is slow, or never answers, adds nothing and hides
 * nothing; its commands join the open popup when they arrive.
 */
import { createRoot } from "solid-js";
import { afterEach, describe, expect, it, vi } from "vitest";

const commands = vi.hoisted(() => ({
  pluginList: vi.fn(),
  listTemplates: vi.fn(),
  listInsertCommands: vi.fn(),
  resolveInsertCommand: vi.fn(),
  openRef: vi.fn(),
  searchBlocks: vi.fn(),
  searchEmojis: vi.fn(),
  searchPages: vi.fn(),
  searchPersons: vi.fn(),
}));
vi.mock("@outl/shared/api/commands", () => commands);
vi.mock("../lib/shortcuts", () => ({
  nativeSlashCommands: () => [
    { plugin_id: "outl.native.action", command_id: "indent", title: "Indent block" },
  ],
  runNativeSlashCommand: vi.fn(),
}));

import { createBlockSuggest } from "./block-suggest";

function setup() {
  const ta = document.createElement("textarea");
  document.body.appendChild(ta);
  ta.value = "/";
  ta.setSelectionRange(1, 1);
  let api!: ReturnType<typeof createBlockSuggest>;
  const dispose = createRoot((d) => {
    api = createBlockSuggest({
      textarea: () => ta,
      setText: vi.fn(),
      commit: vi.fn(async () => {}),
      runPluginCommand: vi.fn(async () => {}),
      pickDate: vi.fn(),
    });
    return d;
  });
  return { api, ta, dispose };
}

const titles = (api: ReturnType<typeof createBlockSuggest>) =>
  api.slashCommands().map((c) => c.title);

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  vi.clearAllMocks();
});

function seedBuiltins() {
  commands.listTemplates.mockResolvedValue([{ name: "meeting", duplicate: false }]);
  commands.listInsertCommands.mockResolvedValue([]);
}

describe("the desktop slash menu and the plugin list", () => {
  it("shows built-ins at once when pluginList never resolves", async () => {
    seedBuiltins();
    commands.pluginList.mockReturnValue(new Promise(() => {}));
    const s = setup();
    dispose = s.dispose;
    s.api.refresh();
    await vi.waitFor(() => expect(s.api.slashCommands().length).toBeGreaterThan(0));
    expect(titles(s.api)).toContain("Indent block");
  });

  it("adds plugin commands to the open popup when the list arrives", async () => {
    seedBuiltins();
    let arrive!: (v: unknown) => void;
    commands.pluginList.mockReturnValue(new Promise((r) => (arrive = r)));
    const s = setup();
    dispose = s.dispose;
    s.api.refresh();
    await vi.waitFor(() => expect(s.api.slashCommands().length).toBeGreaterThan(0));
    expect(titles(s.api)).not.toContain("Show stats");

    arrive([{ plugin_id: "acme", command_id: "stats", title: "Show stats" }]);
    await vi.waitFor(() => expect(titles(s.api)).toContain("Show stats"));
    expect(titles(s.api)).toContain("Indent block");
  });
});

describe("late plugin commands and a failed plugin list", () => {
  it("keeps the highlighted command when the plugin rows arrive", async () => {
    seedBuiltins();
    let arrive!: (v: unknown) => void;
    commands.pluginList.mockReturnValue(new Promise((r) => (arrive = r)));
    const s = setup();
    dispose = s.dispose;
    s.api.refresh();
    await vi.waitFor(() => expect(s.api.slashCommands().length).toBeGreaterThan(0));
    const target = s.api.slashCommands().findIndex((c) => c.title === "Indent block");
    expect(target).toBeGreaterThanOrEqual(0);
    s.api.setSlashIndex(target);

    arrive([
      { plugin_id: "acme", command_id: "stats", title: "Show stats" },
      { plugin_id: "acme", command_id: "other", title: "Other thing" },
    ]);
    await vi.waitFor(() => expect(titles(s.api)).toContain("Show stats"));
    expect(s.api.slashCommands()[s.api.slashIndex()].title).toBe("Indent block");
  });

  it("asks the plugin host again on the next slash after a failure", async () => {
    seedBuiltins();
    commands.pluginList.mockRejectedValueOnce(new Error("host not ready"));
    commands.pluginList.mockResolvedValue([
      { plugin_id: "acme", command_id: "stats", title: "Show stats" },
    ]);
    const s = setup();
    dispose = s.dispose;
    s.api.refresh();
    await vi.waitFor(() => expect(commands.pluginList).toHaveBeenCalledTimes(1));
    await new Promise((r) => setTimeout(r, 0));
    s.ta.value = "/s";
    s.ta.setSelectionRange(2, 2);
    s.api.refresh();
    await vi.waitFor(() => expect(titles(s.api)).toContain("Show stats"));
    expect(commands.pluginList).toHaveBeenCalledTimes(2);
  });
});

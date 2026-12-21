import { afterEach, describe, expect, it, vi } from "vitest";

import type { SlashContext } from "@outl/shared/autocomplete";
import {
  NATIVE_ACTION_PLUGIN_ID,
  NATIVE_BLOCK_PLUGIN_ID,
  NATIVE_INSERT_PLUGIN_ID,
} from "@outl/shared/slash";

const commands = vi.hoisted(() => ({
  listInsertCommands: vi.fn(),
  listTemplates: vi.fn(),
  pluginList: vi.fn(),
  listActionSupport: vi.fn(),
  resolveInsertCommand: vi.fn(),
  pluginRun: vi.fn(),
  toggleQuote: vi.fn(),
  instantiateTemplateAt: vi.fn(),
}));
vi.mock("@outl/shared/api/commands", () => commands);

import { type JournalSlashDeps, createSlashBranch } from "./Journal.slash";
import type { SuggesterShowMessage } from "../lib/native-suggester";

/**
 * The phone's `/` menu, as a branch of the chip strip.
 *
 * What it has to get right: which rows it lists (the shared universe,
 * fetched once per block in Insert), and that a pick does what the same
 * row does on the desktop — text at the caret without leaving Insert,
 * the date picker for `/date`, and everything else against the block's
 * persisted text, after a commit.
 */

const full = { kind: "full", why: null };

function seed() {
  commands.listInsertCommands.mockResolvedValue([
    { name: "date-today", description: "Insert today", needs_args: false, picks_date: false },
    { name: "date", description: "Insert a date", needs_args: true, picks_date: true },
  ]);
  commands.listTemplates.mockResolvedValue([{ name: "meeting", duplicate: false }]);
  commands.pluginList.mockResolvedValue([
    { plugin_id: "acme", command_id: "stats", title: "Show stats" },
  ]);
  commands.listActionSupport.mockResolvedValue([
    { action: { kind: "IndentBlock" }, command: "indent", tui: full, desktop: full, mobile: full },
  ]);
}

function textarea(value: string, caret = value.length): HTMLTextAreaElement {
  const el = document.createElement("textarea");
  document.body.appendChild(el);
  el.value = value;
  el.setSelectionRange(caret, caret);
  return el;
}

function harness(over: Partial<JournalSlashDeps> = {}) {
  let editing: string | null = "b1";
  const deps: JournalSlashDeps = {
    editingId: () => editing,
    setDraft: vi.fn(),
    commitEdit: vi.fn(async () => {
      editing = null;
      return true;
    }),
    pageId: () => "p1",
    applyView: vi.fn(),
    setError: vi.fn(),
    withError: async (fn) => {
      try {
        return await fn();
      } catch {
        return undefined;
      }
    },
    attachFile: vi.fn(async () => {}),
    pluginReply: vi.fn(),
    actions: { IndentBlock: vi.fn() },
    pickDate: vi.fn(),
    ...over,
  };
  const branch = createSlashBranch(deps);
  return {
    deps,
    branch,
    setEditing: (id: string | null) => (editing = id),
  };
}

/** What the strip ends up showing: the late message when plugins add one. */
async function chips(h: ReturnType<typeof harness>, value: string) {
  const q = h.branch.detect(value, value.length);
  if (!q) throw new Error(`no slash at ${JSON.stringify(value)}`);
  const first = (await q.load()) as SuggesterShowMessage;
  return ((await q.later?.()) ?? first) as SuggesterShowMessage;
}

/** Let a pick's awaits settle. */
const settle = () => new Promise((r) => setTimeout(r, 0));

afterEach(() => {
  vi.clearAllMocks();
  document.body.innerHTML = "";
});

describe("createSlashBranch — what it lists", () => {
  it("puts /date first for the query `date`", async () => {
    seed();
    const h = harness();
    const msg = await chips(h, "see /date");
    expect(msg.items[0]).toEqual({
      slug: JSON.stringify([NATIVE_INSERT_PLUGIN_ID, "date"]),
      title: "/date",
      kind: "command",
    });
    expect(msg.items.map((i) => i.title)).toContain("/date-today");
  });

  it("lists templates, plugins and the phone's actions on a bare slash", async () => {
    seed();
    const msg = await chips(harness(), "/");
    const titles = msg.items.map((i) => i.title);
    expect(titles).toEqual(
      expect.arrayContaining(["/upload", "/quote", "/meeting", "/stats", "/indent"]),
    );
  });

  it("fetches the universe once per block in Insert", async () => {
    seed();
    const h = harness();
    await chips(h, "/d");
    await chips(h, "/da");
    expect(commands.listInsertCommands).toHaveBeenCalledTimes(1);
    h.setEditing("b2");
    await chips(h, "/d");
    expect(commands.listInsertCommands).toHaveBeenCalledTimes(2);
  });

  it("shows the built-ins at once when pluginList never resolves", async () => {
    seed();
    commands.pluginList.mockReturnValue(new Promise(() => {}));
    const q = harness().branch.detect("/", 1)!;
    const msg = (await Promise.race([
      q.load(),
      new Promise((r) => setTimeout(() => r("hung"), 200)),
    ])) as SuggesterShowMessage | "hung";
    expect(msg).not.toBe("hung");
    const titles = (msg as SuggesterShowMessage).items.map((i) => i.title);
    expect(titles).toEqual(expect.arrayContaining(["/upload", "/meeting", "/indent"]));
    expect(titles).not.toContain("/stats");
  });

  it("adds the plugin rows in a later message once the list arrives", async () => {
    seed();
    let arrive!: (v: unknown) => void;
    commands.pluginList.mockReturnValue(new Promise((r) => (arrive = r)));
    const q = harness().branch.detect("/", 1)!;
    const first = (await q.load()) as SuggesterShowMessage;
    expect(first.items.map((i) => i.title)).not.toContain("/stats");
    const later = q.later!();
    arrive([{ plugin_id: "acme", command_id: "stats", title: "Show stats" }]);
    const msg = (await later) as SuggesterShowMessage;
    expect(msg.items.map((i) => i.title)).toEqual(
      expect.arrayContaining(["/stats", "/meeting", "/indent"]),
    );
  });

  it("has nothing to add later when the plugin list is empty", async () => {
    seed();
    commands.pluginList.mockResolvedValue([]);
    const q = harness().branch.detect("/", 1)!;
    await q.load();
    expect(await q.later!()).toBeNull();
  });

  it("keeps the menu when one source fails", async () => {
    seed();
    commands.pluginList.mockRejectedValue(new Error("host down"));
    const msg = await chips(harness(), "/date");
    expect(msg.items[0]?.title).toBe("/date");
  });

  it("asks again after a source failed, instead of keeping the gap", async () => {
    seed();
    commands.pluginList.mockRejectedValueOnce(new Error("sync reload"));
    const h = harness();
    expect((await chips(h, "/")).items.map((i) => i.title)).not.toContain("/stats");
    expect((await chips(h, "/s")).items.map((i) => i.title)).toContain("/stats");
    expect(commands.pluginList).toHaveBeenCalledTimes(2);
  });

  it("starts fresh in the same block once Insert has ended", async () => {
    seed();
    const h = harness();
    await chips(h, "/m");
    commands.listTemplates.mockResolvedValue([
      { name: "meeting", duplicate: false },
      { name: "standup", duplicate: false },
    ]);
    // Leave the block and come back into it: a template made (or synced
    // in) in between has to be listed.
    h.branch.reset!();
    const titles = (await chips(h, "/st")).items.map((i) => i.title);
    expect(titles).toContain("/standup");
    expect(commands.listTemplates).toHaveBeenCalledTimes(2);
  });

  it("is not a slash inside a word, so [[foo/bar stays a ref", () => {
    seed();
    expect(harness().branch.detect("[[foo/bar", 9)).toBeNull();
  });

  it("stands down inside an open ref, even after a space", () => {
    seed();
    // `[[Read / Watch` is a page title: chips here would run a command.
    expect(harness().branch.detect("[[Read /", 8)).toBeNull();
    expect(harness().branch.detect("[[Read /W", 9)).toBeNull();
  });

  it("says nothing when no block is in Insert", () => {
    const h = harness();
    h.setEditing(null);
    expect(h.branch.detect("/d", 2)).toBeNull();
  });
});

describe("createSlashBranch — picking", () => {
  const chip = (pluginId: string, commandId: string) =>
    JSON.stringify([pluginId, commandId]);

  it("leaves every non-command chip to the next branch", () => {
    const h = harness();
    expect(h.branch.pick!(textarea("/d"), "foo", "page")).toBe(false);
  });

  it("splices an insert over the token, mid-text, without leaving Insert", async () => {
    seed();
    commands.resolveInsertCommand.mockResolvedValue("[[2026-11-30]]");
    const h = harness();
    await chips(h, "a /date-t");
    const el = textarea("a /date-t b", 9);
    expect(h.branch.pick!(el, chip(NATIVE_INSERT_PLUGIN_ID, "date-today"), "command")).toBe(true);
    await settle();
    expect(commands.resolveInsertCommand).toHaveBeenCalledWith("date-today");
    expect(el.value).toBe("a [[2026-11-30]] b");
    expect(h.deps.setDraft).toHaveBeenLastCalledWith("a [[2026-11-30]] b");
    expect(h.deps.commitEdit).not.toHaveBeenCalled();
  });

  it("hands /date to the picker with the token's context, resolving nothing", async () => {
    seed();
    const h = harness();
    await chips(h, "x /date");
    const el = textarea("x /date");
    h.branch.pick!(el, chip(NATIVE_INSERT_PLUGIN_ID, "date"), "command");
    await settle();
    expect(commands.resolveInsertCommand).not.toHaveBeenCalled();
    expect(h.deps.pickDate).toHaveBeenCalledTimes(1);
    const [id, target, ctx, name] = (h.deps.pickDate as ReturnType<typeof vi.fn>).mock.calls[0];
    expect([id, target, name]).toEqual(["b1", el, "date"]);
    expect(ctx as SlashContext).toMatchObject({ openIndex: 2, query: "date" });
  });

  it("toggles /quote on the persisted block, after stripping and committing", async () => {
    seed();
    commands.toggleQuote.mockResolvedValue({ page: { id: "p1" } });
    const h = harness();
    await chips(h, "hi /quote");
    const el = textarea("hi /quote");
    h.branch.pick!(el, chip(NATIVE_BLOCK_PLUGIN_ID, "quote"), "command");
    await settle();
    expect(h.deps.setDraft).toHaveBeenCalledWith("hi ");
    expect(h.deps.commitEdit).toHaveBeenCalled();
    expect(commands.toggleQuote).toHaveBeenCalledWith("p1", "b1");
    expect(h.deps.applyView).toHaveBeenCalled();
  });

  it("runs a plugin command and hands its reply on", async () => {
    seed();
    const reply = { applied: 0, notifications: ["ok"], errors: [], views: [] };
    commands.pluginRun.mockResolvedValue(reply);
    const h = harness();
    await chips(h, "/stats");
    h.branch.pick!(textarea("/stats"), chip("acme", "stats"), "command");
    await settle();
    expect(commands.pluginRun).toHaveBeenCalledWith("acme", "stats", "p1");
    expect(h.deps.pluginReply).toHaveBeenCalledWith(reply);
  });

  it("a double trigger of the same plugin command runs it once", async () => {
    seed();
    let release!: (r: unknown) => void;
    commands.pluginRun.mockReturnValue(new Promise((r) => (release = r)));
    const h = harness();
    await chips(h, "/stats");
    h.branch.pick!(textarea("/stats"), chip("acme", "stats"), "command");
    await settle();
    h.setEditing("b1");
    await chips(h, "/stats");
    h.branch.pick!(textarea("/stats"), chip("acme", "stats"), "command");
    await settle();
    expect(commands.pluginRun).toHaveBeenCalledTimes(1);
    release({ applied: 0, notifications: [], errors: [], views: [] });
    await settle();
    expect(h.deps.pluginReply).toHaveBeenCalledTimes(1);
  });

  it("runs an action row against the block the slash was typed in", async () => {
    seed();
    const h = harness();
    await chips(h, "/indent");
    h.branch.pick!(textarea("/indent"), chip(NATIVE_ACTION_PLUGIN_ID, "indent"), "command");
    await settle();
    expect(h.deps.actions.IndentBlock).toHaveBeenCalledWith("b1");
  });

  it("runs nothing when the commit fails, and gives the field back", async () => {
    seed();
    const h = harness({ commitEdit: vi.fn(async () => false) });
    await chips(h, "/quote");
    const el = textarea("/quote");
    h.branch.pick!(el, chip(NATIVE_BLOCK_PLUGIN_ID, "quote"), "command");
    await settle();
    expect(commands.toggleQuote).not.toHaveBeenCalled();
    expect(el.readOnly).toBe(false);
  });

  it("takes no keystrokes while the commit-first save is in flight", async () => {
    // The commit sends the draft it read before its await and then
    // unmounts the field, so a letter typed meanwhile would be lost.
    seed();
    const el = textarea("/quote");
    let readOnlyDuringCommit: boolean | null = null;
    const h = harness({
      commitEdit: vi.fn(async () => {
        readOnlyDuringCommit = el.readOnly;
        return true;
      }),
    });
    await chips(h, "/quote");
    h.branch.pick!(el, chip(NATIVE_BLOCK_PLUGIN_ID, "quote"), "command");
    await settle();
    expect(readOnlyDuringCommit).toBe(true);
  });
});

describe("createSlashBranch: plugin rows already known", () => {
  it("publishes plugin rows with the first strip once the host has answered", async () => {
    seed();
    const h = harness();
    await chips(h, "/");
    const q = h.branch.detect("/s", 2);
    if (!q) throw new Error("no slash");
    const first = (await q.load()) as SuggesterShowMessage;
    expect(first.items.map((i) => i.title)).toContain("/stats");
    expect(await q.later?.()).toBeNull();
  });
});

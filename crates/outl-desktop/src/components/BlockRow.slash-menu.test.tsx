/**
 * The inline `/command` menu, driven through a real `<BlockRow />` in
 * edit mode: type `/` into the block's textarea and the popup must
 * list something.
 *
 * It is pinned here rather than in `SuggestPopups.test.tsx` because
 * that file pins the *rendering* of a list it is handed, and the defect
 * this covers lived upstream of it — between the keystroke and the
 * list. Each link in that chain fails the same way from a screenshot.
 */
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { BlockNode } from "@outl/shared/api/types";
import { BlockRow, type BlockCallbacks } from "./BlockRow";
import { setAppState } from "../lib/store";
import { installShortcuts } from "../lib/shortcuts";
import type { Binding } from "../lib/api";
import { resolveInsertCommand } from "@outl/shared/api/commands";

// The dispatcher publishes the native half of the slash menu, so the
// catalog it reads is stubbed down to one row we can assert on.
vi.mock("../lib/api", async (importOriginal) => {
  const real = await importOriginal<typeof import("../lib/api")>();
  const bindings: Binding[] = [
    {
      chord: [{ mods: real.MOD_META, key: { kind: "Char", value: "j" } }],
      mode: "global",
      action: { kind: "OpenToday" },
      description: "Open today's journal",
    },
  ] as Binding[];
  // `list_action_support` is where the name the user types comes
  // from (`outl_shortcuts::command_name`). A row without it is
  // dropped, so the stub has to carry it — the real backend always
  // does, for every action in the catalog.
  const support = [
    {
      action: { kind: "OpenToday" },
      command: "today",
      tui: { kind: "full", why: null },
      desktop: { kind: "full", why: null },
      mobile: { kind: "full", why: null },
    },
  ] as Awaited<ReturnType<typeof real.listActionSupport>>;
  return {
    ...real,
    listShortcutBindings: vi.fn(async () => bindings),
    listActionSupport: vi.fn(async () => support),
    pluginKeybindings: vi.fn(async () => []),
  };
});

vi.mock("@outl/shared/api/commands", () => ({
  openRef: vi.fn(),
  pluginList: vi.fn().mockResolvedValue([
    { plugin_id: "demo", command_id: "stats", title: "Workspace stats" },
  ]),
  searchBlocks: vi.fn().mockResolvedValue([]),
  searchEmojis: vi.fn().mockResolvedValue([]),
  searchPages: vi.fn().mockResolvedValue([]),
  searchPersons: vi.fn().mockResolvedValue([]),
  listTemplates: vi.fn().mockResolvedValue([]),
  // The text-inserting half of the menu (`/date-today`), from
  // `outl_actions::insert`. `date` is the one that needs an argument,
  // which the desktop collects with its date picker (`picks_date`).
  listInsertCommands: vi.fn().mockResolvedValue([
    { name: "date-today", description: "Insert today's journal ref", aliases: ["dt"], needs_args: false, picks_date: false },
    { name: "date", description: "Insert a journal ref by offset", aliases: [], needs_args: true, picks_date: true },
  ]),
  // A picked day comes back as its own ref, so a test can tell which
  // day the picker handed over.
  resolveInsertCommand: vi.fn(async (_name: string, args?: string) => `[[${args ?? "2026-11-18"}]]`),
}));
vi.mock("@outl/shared/plugins/transformer-registry", () => ({
  runTransform: vi.fn(),
  transformerFor: vi.fn(() => null),
}));
vi.mock("@tauri-apps/plugin-clipboard-manager", () => ({
  readText: vi.fn(),
}));

let dispose: (() => void) | undefined;

function makeCb(): BlockCallbacks {
  return {
    onStartEdit: vi.fn(),
    onCommit: vi.fn().mockResolvedValue(undefined),
    onEnter: vi.fn().mockResolvedValue(undefined),
    onCreateBefore: vi.fn().mockResolvedValue(undefined),
    resolveCaretExit: vi.fn().mockReturnValue(null),
    openCaretLanding: vi.fn(),
    onIndent: vi.fn().mockResolvedValue(undefined),
    onOutdent: vi.fn().mockResolvedValue(undefined),
    onMoveUp: vi.fn().mockResolvedValue(undefined),
    onMoveDown: vi.fn().mockResolvedValue(undefined),
    onDeleteEmpty: vi.fn().mockResolvedValue(undefined),
    onToggleTodo: vi.fn().mockResolvedValue(undefined),
    onToggleCollapsed: vi.fn().mockResolvedValue(undefined),
    onPasteMarkdown: vi.fn().mockResolvedValue(undefined),
    onPastePlain: vi.fn().mockResolvedValue(undefined),
    onRunCodeBlock: vi.fn().mockResolvedValue(undefined),
    onRunPluginCommand: vi.fn().mockResolvedValue(undefined),
    onRefClick: vi.fn(),
    onTagClick: vi.fn(),
    onOpenPage: vi.fn(),
  };
}

function mountEditing(text: string): {
  host: HTMLElement;
  ta: HTMLTextAreaElement;
  cb: BlockCallbacks;
} {
  const block: BlockNode = {
    id: "blk-1",
    text,
    todo: null,
    tokens: [],
    collapsed: false,
    properties: [],
    children: [],
  };
  const host = document.createElement("div");
  document.body.appendChild(host);
  const cb = makeCb();
  dispose = render(
    () => (
      <BlockRow
        block={block}
        depth={0}
        editingId={block.id}
        visualSet={null}
        cb={cb}
      />
    ),
    host,
  );
  const ta = host.querySelector("textarea");
  if (!ta) throw new Error("textarea did not render in edit mode");
  return { host, ta, cb };
}

/** Type `ch` at the caret the way the webview does: `beforeinput` first
 *  (the auto-pair hook's seam), then the value, then `input`. */
function typeChar(ta: HTMLTextAreaElement, ch: string) {
  const before = new InputEvent("beforeinput", {
    data: ch,
    inputType: "insertText",
    bubbles: true,
    cancelable: true,
  });
  ta.dispatchEvent(before);
  if (before.defaultPrevented) return;
  const at = ta.selectionStart ?? ta.value.length;
  ta.value = ta.value.slice(0, at) + ch + ta.value.slice(at);
  ta.setSelectionRange(at + ch.length, at + ch.length);
  ta.dispatchEvent(
    new InputEvent("input", { data: ch, inputType: "insertText", bubbles: true }),
  );
}

async function settle() {
  for (let i = 0; i < 5; i += 1) await Promise.resolve();
}

let uninstall: (() => void) | undefined;

beforeEach(async () => {
  uninstall = await installShortcuts({ OpenToday: vi.fn() });
});

afterEach(() => {
  uninstall?.();
  uninstall = undefined;
  dispose?.();
  dispose = undefined;
  setAppState("caretIntent", null);
  setAppState("todaySlug", null);
  vi.mocked(resolveInsertCommand).mockClear();
  document.body.innerHTML = "";
});

function rowsOf(host: HTMLElement): string[] {
  return Array.from(host.querySelectorAll('[role="option"]')).map(
    (r) => r.textContent ?? "",
  );
}

describe("the inline /command menu", () => {
  it("lists commands when `/` is typed into an empty block", async () => {
    const { host, ta } = mountEditing("");
    ta.setSelectionRange(0, 0);

    typeChar(ta, "/");
    await settle();

    expect(rowsOf(host)).toContain("/statsWorkspace stats");
  });

  /**
   * The universe was `/upload` + templates + plugins, so on a workspace
   * with neither this popup opened holding one row while the TUI's `/`
   * listed 31 built-ins. The client's own actions are the native half.
   */
  it("lists the client's own actions, not just plugins and templates", async () => {
    const { host, ta } = mountEditing("");
    ta.setSelectionRange(0, 0);

    typeChar(ta, "/");
    await settle();

    expect(rowsOf(host)).toContain("/todayOpen today's journal");
  });

  it("runs a native row through the dispatcher's own handler", async () => {
    const openToday = vi.fn();
    uninstall?.();
    uninstall = await installShortcuts({ OpenToday: openToday });

    const { host, ta } = mountEditing("");
    ta.setSelectionRange(0, 0);
    for (const ch of "/today") typeChar(ta, ch);
    await settle();

    const row = Array.from(host.querySelectorAll('[role="option"] button')).find(
      (b) => b.textContent?.startsWith("/today"),
    );
    row?.dispatchEvent(
      new MouseEvent("mousedown", { bubbles: true, cancelable: true }),
    );
    await settle();

    expect(openToday).toHaveBeenCalled();
  });

  /**
   * `/quote` is this client's only route to `toggle_quote`, and the
   * half that cannot be seen from `blockSlashCommands()`' own test:
   * that the row is actually *merged into the menu's universe*.
   *
   * Pinned both ways on purpose. The row has to be listed, and
   * accepting it has to arrive at `onRunPluginCommand` under the
   * sentinel `plugin_id` — a row that lists and dispatches nothing is
   * the shape `/date-today` shipped in, and a row that dispatches
   * under the wrong id falls through to `pluginRun`, which reports
   * "no such plugin" over whatever really happened.
   */
  it("lists /quote and hands the pick to the block sentinel", async () => {
    const { host, ta, cb } = mountEditing("");
    ta.setSelectionRange(0, 0);

    // Before: nothing has been dispatched. Asserting only the call
    // afterwards would also pass against a row that fired on mount.
    expect(cb.onRunPluginCommand).not.toHaveBeenCalled();

    for (const ch of "/quote") typeChar(ta, ch);
    await settle();

    const rows = rowsOf(host);
    expect(rows.some((r) => r.startsWith("/quote"))).toBe(true);

    const row = Array.from(host.querySelectorAll('[role="option"] button')).find(
      (b) => b.textContent?.startsWith("/quote"),
    );
    row?.dispatchEvent(
      new MouseEvent("mousedown", { bubbles: true, cancelable: true }),
    );
    await settle();

    expect(cb.onRunPluginCommand).toHaveBeenCalledWith("@outl/block", "quote");
  });

  /**
   * The defect this file's `/date-today` half exists for: the menu
   * listed the command and accepting it put nothing in the block,
   * because every row was treated as something to *run*. A
   * text-inserting row splices its answer over the `/token` instead,
   * and never leaves the block.
   */
  it("writes the date into the block instead of running something", async () => {
    const { host, ta } = mountEditing("");
    ta.setSelectionRange(0, 0);
    for (const ch of "/date-today") typeChar(ta, ch);
    await settle();

    const row = Array.from(host.querySelectorAll('[role="option"] button')).find(
      (b) => b.textContent?.startsWith("/date-today"),
    );
    row?.dispatchEvent(
      new MouseEvent("mousedown", { bubbles: true, cancelable: true }),
    );
    await settle();

    expect(ta.value).toBe("[[2026-11-18]]");
    expect(ta.selectionStart).toBe("[[2026-11-18]]".length);
  });

  it("puts `/date` first for the query `date`", async () => {
    const { host, ta } = mountEditing("");
    ta.setSelectionRange(0, 0);
    for (const ch of "/date") typeChar(ta, ch);
    await settle();

    expect(rowsOf(host)[0]).toBe("/dateInsert a journal ref by offset");
  });

  /**
   * The trigger mirrors the TUI's `detect_trigger`, which fires on any
   * word-initial `/`. It used to require the block's FIRST character,
   * so `nota /` opened nothing here while the same keystrokes opened
   * the menu in the terminal.
   */
  it("opens after a space, not only at the start of the block", async () => {
    const { host, ta } = mountEditing("nota");
    ta.setSelectionRange(4, 4);

    typeChar(ta, " ");
    typeChar(ta, "/");
    await settle();

    expect(rowsOf(host)).toContain("/statsWorkspace stats");
  });

  it("stays silent inside a path or a URL", async () => {
    const { host, ta } = mountEditing("http:/");
    ta.setSelectionRange(6, 6);

    typeChar(ta, "/");
    await settle();

    expect(rowsOf(host)).toEqual([]);
  });
});

function press(ta: HTMLTextAreaElement, key: string): KeyboardEvent {
  const e = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true });
  ta.dispatchEvent(e);
  return e;
}

/** `nota  fim` with `/date` typed in the gap and its row accepted. */
async function openPicker() {
  setAppState("todaySlug", "2026-11-18");
  const mounted = mountEditing("nota  fim");
  mounted.ta.setSelectionRange(5, 5);
  for (const ch of "/date") typeChar(mounted.ta, ch);
  await settle();
  press(mounted.ta, "Enter");
  await settle();
  return mounted;
}

describe("the /date picker", () => {
  it("opens on Enter and takes the token out of the block", async () => {
    const { host, ta } = await openPicker();

    expect(host.querySelector('[role="dialog"]')).not.toBeNull();
    expect(host.querySelector('[data-cursor="true"]')?.getAttribute("data-slug")).toBe("2026-11-18");
    expect(ta.value).toBe("nota  fim");
    expect(rowsOf(host)).toEqual([]);
  });

  it("→ then Enter inserts the next day mid-text, caret after the link", async () => {
    const { host, ta, cb } = await openPicker();

    press(ta, "ArrowRight");
    press(ta, "Enter");
    await settle();

    expect(resolveInsertCommand).toHaveBeenCalledWith("date", "2026-11-19");
    expect(ta.value).toBe("nota [[2026-11-19]] fim");
    expect(ta.selectionStart).toBe("nota [[2026-11-19]]".length);
    expect(host.querySelector('[role="dialog"]')).toBeNull();
    expect(cb.onCommit).not.toHaveBeenCalled();
  });

  it("Esc closes the picker and keeps editing, without the token", async () => {
    const { host, ta, cb } = await openPicker();

    const e = press(ta, "Escape");
    await settle();

    expect(e.defaultPrevented).toBe(true);
    expect(host.querySelector('[role="dialog"]')).toBeNull();
    expect(host.querySelector("textarea")).toBe(ta);
    expect(ta.value).toBe("nota  fim");
    expect(cb.onCommit).not.toHaveBeenCalled();
  });

  it("a click on a day inserts it without committing the block", async () => {
    const { host, ta, cb } = await openPicker();
    const day = host.querySelector<HTMLButtonElement>('[data-slug="2026-11-20"]');
    if (!day) throw new Error("the grid has no 2026-11-20");

    const down = new MouseEvent("mousedown", { bubbles: true, cancelable: true });
    day.dispatchEvent(down);
    day.click();
    await settle();

    // A mousedown left to its default would blur the textarea, and the
    // blur is what commits the block.
    expect(down.defaultPrevented).toBe(true);
    expect(ta.value).toBe("nota [[2026-11-20]] fim");
    expect(cb.onCommit).not.toHaveBeenCalled();
  });
});

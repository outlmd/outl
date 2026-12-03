import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { InlineToken } from "../api/types";
import { MarkdownInline } from "../markdown/MarkdownInline";
import {
  CONTEXT_ACTIONS,
  CONTEXT_SECTIONS,
  contextActionLabel,
  inlineTargetAt,
  isDestructiveAction,
  layoutContextMenu,
  type ContextActionId,
} from "./index";

vi.mock("../api/commands", () => ({
  readAssetDataUrl: vi.fn(() => Promise.resolve("data:image/png;base64,QUJD")),
}));

let dispose: (() => void) | undefined;

afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

function mount(tokens: InlineToken[], variant?: "inline"): HTMLElement {
  const host = document.createElement("div");
  document.body.appendChild(host);
  dispose = render(
    () => (
      <MarkdownInline
        tokens={tokens}
        variant={variant}
        onRefClick={() => {}}
        onTagClick={() => {}}
        onLinkClick={() => {}}
      />
    ),
    host,
  );
  return host;
}

describe("labels", () => {
  it("keeps the labels every client already ships", () => {
    // Mobile's sheet shipped these first; the desktop menu adopted them.
    // One action, one label: a second spelling makes one action look
    // like two.
    expect(contextActionLabel("copyBlockRef")).toBe("Copy block ref");
    expect(contextActionLabel("copyBlockEmbed")).toBe("Copy block embed");
    expect(contextActionLabel("indent")).toBe("Indent");
    expect(contextActionLabel("delete")).toBe("Delete");
    expect(contextActionLabel("renamePage")).toBe("Rename page...");
    expect(contextActionLabel("mergePage")).toBe("Merge into...");
    expect(contextActionLabel("deletePage")).toBe("Delete page");
  });

  it("marks the destructive rows, and only those", () => {
    const destructive = (Object.keys(CONTEXT_ACTIONS) as ContextActionId[])
      .filter(isDestructiveAction)
      .sort();
    expect(destructive).toEqual(["delete", "deletePage"]);
  });

  it("never spells two actions the same way", () => {
    const labels = Object.values(CONTEXT_ACTIONS).map((s) => s.label);
    expect(new Set(labels).size).toBe(labels.length);
  });
});

describe("sections", () => {
  const ids = Object.keys(CONTEXT_ACTIONS) as ContextActionId[];

  it("gives every action a section and a glyph", () => {
    for (const id of ids) {
      expect(CONTEXT_SECTIONS, id).toContain(CONTEXT_ACTIONS[id].section);
      expect(CONTEXT_ACTIONS[id].symbol, id).toMatch(/^[a-z0-9.]+$/);
    }
  });

  it("keeps the destructive rows in the last section, and only those", () => {
    const danger = ids.filter((id) => CONTEXT_ACTIONS[id].section === "danger").sort();
    expect(danger).toEqual(ids.filter(isDestructiveAction).sort());
    expect(CONTEXT_SECTIONS.at(-1)).toBe("danger");
  });

  const r = (id: string, extra: object = {}) => ({ id, ...extra });

  it("groups a block's rows by section, in section order, caller order inside", () => {
    // `buildContextActions`' order on mobile, which is not the drawn one.
    const rows = [
      "toggleTodo",
      "selectBlocks",
      "copy",
      "cutBlock",
      "copyBlock",
      "copyBlockRef",
      "copyBlockEmbed",
      "newBlockAbove",
      "remindMe",
      "properties",
      "insertTemplate",
      "attachFile",
      "indent",
      "outdent",
      "moveUp",
      "delete",
    ].map((id) => r(id));
    const drawn = layoutContextMenu(rows).map((s) => ({
      section: s.section,
      items: s.items.map((i) =>
        i.kind === "row" ? i.row.id : { [i.label]: i.rows.map((x) => x.id) },
      ),
    }));
    expect(drawn).toEqual([
      { section: "mark", items: ["toggleTodo", "selectBlocks"] },
      {
        section: "insert",
        items: ["newBlockAbove", "remindMe", "properties", "insertTemplate", "attachFile"],
      },
      {
        section: "clipboard",
        items: [{ Copy: ["copy", "copyBlock", "copyBlockRef", "copyBlockEmbed"] }, "cutBlock"],
      },
      { section: "structure", items: ["indent", "outdent", "moveUp"] },
      { section: "danger", items: ["delete"] },
    ]);
  });

  it("draws a group of one as a plain row", () => {
    const [clip] = layoutContextMenu([r("copyBlockRef"), r("cutBlock")]);
    expect(clip.items.map((i) => i.kind)).toEqual(["row", "row"]);
  });

  it("the submenu carries its own glyph", () => {
    const [clip] = layoutContextMenu([r("copy"), r("copyBlock")]);
    const group = clip.items[0];
    expect(group.kind === "group" && group.symbol).toBe("doc.on.doc");
  });

  it("files a row it has no spec for where the row says, else before the danger", () => {
    const sections = layoutContextMenu([
      r("delete"),
      r("runCode", { section: "mark" }),
      r("plugin"),
      r("wipe", { destructive: true }),
    ]).map((s) => [s.section, s.items.map((i) => (i.kind === "row" ? i.row.id : i.label))]);
    expect(sections).toEqual([
      ["mark", ["runCode"]],
      ["other", ["plugin"]],
      ["danger", ["delete", "wipe"]],
    ]);
  });

  it("draws nothing for no rows", () => {
    expect(layoutContextMenu([])).toEqual([]);
  });
});

describe("inlineTargetAt", () => {
  const tokens: InlineToken[] = [
    { kind: "plain", value: "see " },
    { kind: "link", value: "docs", href: "https://outl.app" },
    { kind: "plain", value: " and " },
    { kind: "ref", value: "Project X" },
    { kind: "plain", value: " " },
    { kind: "tag", value: "#idea" },
  ];

  function spanWithText(host: HTMLElement, text: string): HTMLElement {
    const el = [...host.querySelectorAll<HTMLElement>("span")].find(
      (s) => s.textContent === text && s.children.length === 0,
    );
    if (!el) throw new Error(`no span reads ${text}`);
    return el;
  }

  for (const variant of [undefined, "inline"] as const) {
    describe(`variant ${variant ?? "pill"}`, () => {
      it("names the link under the pointer", () => {
        const host = mount(tokens, variant);
        expect(inlineTargetAt(spanWithText(host, "docs"))).toEqual({
          kind: "link",
          href: "https://outl.app",
        });
      });

      it("names the ref and the tag", () => {
        const host = mount(tokens, variant);
        expect(inlineTargetAt(spanWithText(host, "Project X"))).toEqual({
          kind: "ref",
          target: "Project X",
        });
        expect(inlineTargetAt(spanWithText(host, "#idea"))).toEqual({
          kind: "tag",
          tag: "#idea",
        });
      });

      it("says nothing over plain text", () => {
        const host = mount(tokens, variant);
        expect(inlineTargetAt(spanWithText(host, "see "))).toBeNull();
      });
    });
  }

  it("finds the target from a node nested inside it", () => {
    const host = mount([
      { kind: "link", value: "docs", href: "https://outl.app" },
    ]);
    const text = spanWithText(host, "docs").firstChild;
    expect(inlineTargetAt(text)).toEqual({ kind: "link", href: "https://outl.app" });
  });

  it("answers null for no target at all", () => {
    expect(inlineTargetAt(null)).toBeNull();
    expect(inlineTargetAt(window)).toBeNull();
  });
});

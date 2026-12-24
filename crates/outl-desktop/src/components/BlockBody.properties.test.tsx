import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { BlockNode, TableView } from "@outl/shared/api/types";

vi.mock("@outl/shared/api/commands", () => ({
  listTemplates: vi.fn().mockResolvedValue([]),
  openRef: vi.fn(),
  readAssetDataUrl: vi.fn(),
  knownPropertyKeys: vi.fn().mockResolvedValue([]),
  searchPages: vi.fn().mockResolvedValue([]),
}));

import { BlockBody } from "./BlockBody";
import { setAppState } from "../lib/store";
import { makeCb } from "./test-helpers/block-editor";

const tableText = "| Tool | Role |\n| --- | --- |\n| Pandoc | read |";
const plain = (value: string) => [{ kind: "plain" as const, value }];
const table: TableView = {
  header: [plain("Tool"), plain("Role")],
  aligns: ["none", "none"],
  rows: [[plain("Pandoc"), plain("read")]],
};

/** The three shapes issue #742 reported, as the backend sends them:
 *  `properties` is filled for every one, whatever the text renders as. */
const shapes: Record<string, BlockNode> = {
  prose: {
    id: "prose",
    text: "Some text",
    todo: null,
    tokens: plain("Some text"),
    collapsed: false,
    properties: [["caption", "Two tools"]],
    children: [],
  },
  table: {
    id: "table",
    text: tableText,
    todo: null,
    tokens: plain(tableText),
    table,
    collapsed: false,
    properties: [["caption", "Two tools"]],
    children: [],
  },
  fence: {
    id: "fence",
    text: "```text\necho hello\n```",
    todo: null,
    tokens: plain("```text\necho hello\n```"),
    collapsed: false,
    properties: [["caption", "Two tools"]],
    children: [],
  },
};

let host: HTMLElement | undefined;
afterEach(() => {
  host?.remove();
  setAppState("addPropertyBlockId", null);
});

function mount(block: BlockNode, editable = true) {
  host = document.createElement("div");
  document.body.appendChild(host);
  const onSetProperty = vi.fn().mockResolvedValue(undefined);
  const cb = editable ? makeCb({ onSetProperty }) : makeCb();
  if (!editable) {
    delete (cb as { onSetProperty?: unknown }).onSetProperty;
  }
  render(
    () => <BlockBody block={block} cb={cb} onStartEdit={vi.fn()} />,
    host,
  );
  return { onSetProperty };
}

const byLabel = (label: string) =>
  host!.querySelector<HTMLElement>(`[aria-label="${label}"]`);

describe.each(Object.keys(shapes))("BlockBody properties on a %s block (#742)", (shape) => {
  const block = shapes[shape];

  it("shows the properties the block already carries", () => {
    mount(block);
    expect(host!.textContent).toContain("caption: Two tools");
    expect(byLabel("Delete property caption")).not.toBeNull();
  });

  it("offers Add property", () => {
    mount(block);
    expect(byLabel("Add property")).not.toBeNull();
  });

  it("opens the key / value fields when the chord asks for this block", () => {
    mount(block);
    setAppState("addPropertyBlockId", block.id);
    expect(byLabel("New property key")).not.toBeNull();
  });

  it("a host with no writer still shows them, read-only", () => {
    mount(block, false);
    expect(host!.textContent).toContain("Two tools");
    expect(byLabel("Add property")).toBeNull();
  });
});

describe("BlockBody floats the + off a fence's or a table's chrome (#742)", () => {
  // With no chips yet the `+` floats over the row. A fence's first line
  // is its toolbar (Run sits at its end) and a table's is its header, so
  // those two float it over their last line instead.
  it.each([
    ["prose", "top-[3px]"],
    ["table", "bottom-[3px]"],
    ["fence", "bottom-[3px]"],
  ])("a bare %s block anchors it at %s", (shape, anchor) => {
    mount({ ...shapes[shape], properties: [] });
    const cls = byLabel("Add property")!.parentElement!.className.split(/\s+/);
    expect(cls).toContain("absolute");
    expect(cls).toContain(anchor);
  });
});

describe("BlockBody keeps the special renderers (#742)", () => {
  it("a table with a property still renders as a table", () => {
    mount(shapes.table);
    expect(host!.querySelector("table")).not.toBeNull();
  });

  it("a fence with a property still renders its source", () => {
    mount(shapes.fence);
    expect(host!.textContent).toContain("echo hello");
  });
});

describe.each([
  ["editable", true],
  ["read-only", false],
])("BlockBody property ref on an %s row", (_name, editable) => {
  it("follows the ref without starting an edit", () => {
    const block: BlockNode = {
      ...shapes.prose,
      properties: [["owner", "[[Ana]]"]],
      property_tokens: { "[[Ana]]": [{ kind: "ref", value: "Ana" }] },
    };
    host = document.createElement("div");
    document.body.appendChild(host);
    const onRefClick = vi.fn();
    const onStartEdit = vi.fn();
    const cb = makeCb({ onRefClick, onSetProperty: vi.fn() });
    if (!editable) delete (cb as { onSetProperty?: unknown }).onSetProperty;
    const dispose = render(
      () => <BlockBody block={block} cb={cb} onStartEdit={onStartEdit} />,
      host,
    );
    expect(host.querySelector("button button")).toBeNull();
    host.querySelector<HTMLButtonElement>('button[data-outl-ref="Ana"]')!.click();
    expect(onRefClick).toHaveBeenCalledWith("Ana");
    expect(onStartEdit).not.toHaveBeenCalled();
    expect(host.querySelector("input")).toBeNull();
    dispose();
  });
});

import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { BlockNode, TableView } from "@outl/shared/api/types";
import { BlockReadBody } from "./BlockReadBody";

const tableText = "| Tool | Role |\n| --- | --- |\n| Pandoc | read |";
const plain = (value: string) => [{ kind: "plain" as const, value }];
const table: TableView = {
  header: [plain("Tool"), plain("Role")],
  aligns: ["none", "none"],
  rows: [[plain("Pandoc"), plain("read")]],
};

/** The shapes issue #742 reported, as the backend sends them:
 *  `properties` is filled whatever the text renders as. */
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

function mount(block: BlockNode) {
  const host = document.createElement("div");
  const onOpenProperties = vi.fn();
  document.body.appendChild(host);
  render(
    () => <BlockReadBody block={block} onOpenProperties={onOpenProperties} />,
    host,
  );
  return { host, onOpenProperties };
}

afterEach(() => {
  document.body.innerHTML = "";
});

describe.each(Object.keys(shapes))(
  "BlockReadBody properties on a %s block (#742)",
  (shape) => {
    it("shows the properties the block carries and opens the sheet", () => {
      const m = mount(shapes[shape]);
      expect(m.host.textContent).toContain("Two tools");
      m.host
        .querySelector<HTMLElement>('[aria-label="Block properties"]')!
        .click();
      expect(m.onOpenProperties).toHaveBeenCalledWith(shape);
    });
  },
);

describe("BlockReadBody keeps the special renderers (#742)", () => {
  it("a table with a property still renders as a table", () => {
    expect(mount(shapes.table).host.querySelector("table")).not.toBeNull();
  });

  it("a fence with a property still renders its source", () => {
    expect(mount(shapes.fence).host.textContent).toContain("echo hello");
  });
});

import { describe, expect, it } from "vitest";

import { newColumn, newRow, nextCell } from "./table-edit";

const table = "| a | b |\n| --- | --- |\n| 1 | 2 |";
const at = (needle: string, text = table) => text.indexOf(needle);
/** The result with `^` at the caret. */
const mark = (edit: { text: string; caret: number } | null) =>
  edit && `${edit.text.slice(0, edit.caret)}^${edit.text.slice(edit.caret)}`;

describe("nextCell", () => {
  it("moves along the row, then skips the delimiter", () => {
    expect(mark(nextCell(table, at("a")))).toBe("| a | b^ |\n| --- | --- |\n| 1 | 2 |");
    expect(mark(nextCell(table, at("b")))).toBe("| a | b |\n| --- | --- |\n| 1^ | 2 |");
  });

  it("adds a row after the last cell", () => {
    expect(mark(nextCell(table, at("2")))).toBe(`${table}\n| ^ |  |`);
  });

  it("does not treat an escaped pipe as a separator", () => {
    const t = "a \\| x | b\n--- | ---\n1 | 2";
    expect(mark(nextCell(t, 0))).toBe("a \\| x | b^\n--- | ---\n1 | 2");
  });

  it("keeps the surrounding text and UTF-16 offsets", () => {
    const t = `😀 intro\n${table}\nafter`;
    const edit = nextCell(t, at("2", t))!;
    expect(edit.text).toBe(`😀 intro\n${table}\n|  |  |\nafter`);
    expect(edit.caret).toBe(at("|  |", edit.text) + 2);
  });

  it("does nothing outside a table", () => {
    expect(nextCell("a | b", 0)).toBeNull();
    expect(newRow("plain", 0)).toBeNull();
    expect(newColumn(`x\n\n${table}`, 0)).toBeNull();
  });
});

describe("newRow", () => {
  it("goes below the delimiter from the header or the delimiter", () => {
    const expected = "| a | b |\n| --- | --- |\n| ^ |  |\n| 1 | 2 |";
    expect(mark(newRow(table, at("b")))).toBe(expected);
    expect(mark(newRow(table, at("---")))).toBe(expected);
  });

  it("goes below a body row", () => {
    expect(mark(newRow(table, at("1")))).toBe(`${table}\n| ^ |  |`);
  });
});

describe("newColumn", () => {
  it.each(["status:: x | y", "```a | b", "~~~a | b"])("stops before %s", (line) => {
    const text = `${table}\n${line}`;
    expect(newColumn(text, 0)?.text).toBe(`${newColumn(table, 0)!.text}\n${line}`);
    expect(newColumn(text, text.length)).toBeNull();
  });

  it("uses the widest body row for column and row insertion", () => {
    const wide = `${table} 3 |`;
    expect(mark(newColumn(wide, 0))).toBe(
      "| a | b |  | ^ |\n| --- | --- | --- | --- |\n| 1 | 2 | 3 |  |",
    );
    expect(mark(newRow(wide, wide.length))).toBe(`${wide}\n| ^ |  |  |`);
    expect(mark(nextCell(wide, wide.length))).toBe(`${wide}\n| ^ |  |  |`);
  });

  it("adds a cell to every row and focuses the current one", () => {
    expect(mark(newColumn(table, at("1")))).toBe(
      "| a | b |  |\n| --- | --- | --- |\n| 1 | 2 | ^ |",
    );
  });

  it("works without outer pipes and pads short rows", () => {
    expect(mark(newColumn("a | b\n--- | ---\n1 |", 0))).toBe(
      "a | b | ^ |\n--- | --- | --- |\n1 |  |  |",
    );
  });

  it("focuses the header when the caret is on the delimiter", () => {
    expect(mark(newColumn(table, at("---")))).toBe(
      "| a | b | ^ |\n| --- | --- | --- |\n| 1 | 2 |  |",
    );
  });
});

/**
 * Pipe-table edits behind the keyboard toolbar. Pure: offsets are
 * UTF-16 units, and `null` means the caret is not in a table.
 */
import { tableSpanAt } from "@outl/shared/paste";

import type { TextEdit } from "./fence-edit";

const DELIMITER_ROW = 1;

interface Table {
  text: string;
  lines: string[];
  /** Offset of each line in `text`. */
  starts: number[];
  row: number;
  col: number;
}

/** `[start, end)` of each cell. An escaped `\|` is not a separator, and
 *  the outer pipes are optional. */
function cellsOf(line: string): [number, number][] {
  const pipes: number[] = [];
  for (let i = 0; i < line.length; i += 1) {
    if (line[i] === "\\") i += 1;
    else if (line[i] === "|") pipes.push(i);
  }
  const bounds = [-1, ...pipes, line.length];
  const cells = bounds.slice(1).map((end, i): [number, number] => [bounds[i] + 1, end]);
  if (cells.length > 1 && !line.slice(...cells[0]).trim()) cells.shift();
  if (cells.length > 0 && !line.slice(...cells[cells.length - 1]).trim()) {
    if (pipes[pipes.length - 1] === line.trimEnd().length - 1) cells.pop();
  }
  return cells;
}

function locate(text: string, caret: number): Table | null {
  const span = tableSpanAt(text, caret);
  if (!span) return null;
  const lines = text.slice(span.start, span.end).split("\n");
  const starts: number[] = [];
  let offset = span.start;
  for (const line of lines) {
    starts.push(offset);
    offset += line.length + 1;
  }
  let row = 0;
  while (row + 1 < lines.length && starts[row + 1] <= caret) row += 1;
  const cells = cellsOf(lines[row]);
  const at = cells.findIndex(([, end]) => caret - starts[row] <= end);
  const col = at < 0 ? cells.length - 1 : at;
  return { text, lines, starts, row, col };
}

/** After the cell's content, or one space into an empty cell. */
function cellCaret(table: Table, row: number, col: number): number {
  const line = table.lines[row];
  const [start, end] = cellsOf(line)[col] ?? [0, 0];
  const content = line.slice(start, end).trimEnd();
  const offset = content ? content.length : Math.min(1, end - start);
  return table.starts[row] + start + offset;
}

function tableWidth(rows: ReturnType<typeof cellsOf>[]): number {
  return rows.reduce((width, cells) => Math.max(width, cells.length), 1);
}

/** A new empty row under line `after`, caret in its first cell. */
function insertRow(table: Table, after: number): TextEdit {
  const { text, lines, starts } = table;
  const at = starts[after] + lines[after].length;
  // Outer pipes always: without them an all-empty row has no cells.
  const row = "|" + "  |".repeat(tableWidth(lines.map(cellsOf)));
  return { text: `${text.slice(0, at)}\n${row}${text.slice(at)}`, caret: at + 3 };
}

export function nextCell(text: string, caret: number): TextEdit | null {
  const table = locate(text, caret);
  if (!table) return null;
  const { row, col, lines } = table;
  if (row !== DELIMITER_ROW && col + 1 < cellsOf(lines[row]).length) {
    return { text, caret: cellCaret(table, row, col + 1) };
  }
  const next = row === 0 ? DELIMITER_ROW + 1 : row + 1;
  if (next < lines.length) return { text, caret: cellCaret(table, next, 0) };
  return insertRow(table, lines.length - 1);
}

export function newRow(text: string, caret: number): TextEdit | null {
  const table = locate(text, caret);
  if (!table) return null;
  return insertRow(table, Math.max(table.row, DELIMITER_ROW));
}

export function newColumn(text: string, caret: number): TextEdit | null {
  const table = locate(text, caret);
  if (!table) return null;
  const rows = table.lines.map(cellsOf);
  const width = tableWidth(rows);
  const lines = table.lines.map((line, i) => {
    const cell = i === DELIMITER_ROW ? " --- |" : "  |";
    const cells = rows[i];
    const body = line.trimEnd();
    // A trailing outer pipe sits right after the last cell.
    const closed = cells.length === 0 || cells[cells.length - 1][1] < body.length;
    // Short rows are padded so the new cell lands in the new column.
    return body + (closed ? "" : " |") + cell.repeat(width - cells.length + 1);
  });
  const row = table.row === DELIMITER_ROW ? 0 : table.row;
  const start = table.starts[0];
  const end = table.starts[lines.length - 1] + table.lines[lines.length - 1].length;
  const before = lines.slice(0, row).reduce((n, l) => n + l.length + 1, start);
  return {
    text: text.slice(0, start) + lines.join("\n") + text.slice(end),
    // Between the two spaces of the appended `  |`.
    caret: before + lines[row].length - 2,
  };
}

/**
 * The grouping both task lists render. It was two client-local memos
 * until they were caught with the same bug — folding only adjacent rows,
 * so a page with a `DOING` and a `TODO` got two headings.
 *
 * The backend's order is the input here and is never re-derived: these
 * cases fix what grouping does to an order, not what the order is.
 */

import { describe, expect, it } from "vitest";

import { groupTasksByPage, hasOpenSubtasks, subtaskProgressLabel, subtaskSummary } from "./index";

const row = (source_slug: string, text: string) => ({ source_slug, text });

describe("groupTasksByPage", () => {
  it("gives each page one section, in order of first appearance", () => {
    const groups = groupTasksByPage([
      row("2026-10-23", "review PR"),
      row("2026-10-22", "write RFC"),
      row("2026-10-23", "reply to the thread"),
    ]);
    expect(groups.map((g) => g.slug)).toEqual(["2026-10-23", "2026-10-22"]);
  });

  it("collects a page's non-adjacent rows under its first section", () => {
    // The shape the backend really produces: all started tasks, then all
    // TODOs, so a page holding both arrives as two runs.
    const groups = groupTasksByPage([
      row("2026-10-23", "review PR"),
      row("2026-10-22", "write RFC"),
      row("2026-10-23", "reply to the thread"),
      row("2026-10-23", "book the flight"),
    ]);
    expect(groups).toHaveLength(2);
    expect(groups[0].tasks.map((t) => t.text)).toEqual([
      "review PR",
      "reply to the thread",
      "book the flight",
    ]);
    expect(groups[1].tasks.map((t) => t.text)).toEqual(["write RFC"]);
  });

  it("keeps a page where its first row put it, rather than re-ranking", () => {
    // `zeta` leads because its row came first. Sorting by slug, or by how
    // many rows a page has, would both move it.
    const groups = groupTasksByPage([
      row("zeta", "one"),
      row("alpha", "two"),
      row("alpha", "three"),
    ]);
    expect(groups.map((g) => g.slug)).toEqual(["zeta", "alpha"]);
  });

  it("preserves each page's own row order", () => {
    const groups = groupTasksByPage([
      row("p", "first"),
      row("q", "other page"),
      row("p", "second"),
    ]);
    expect(groups[0].tasks.map((t) => t.text)).toEqual(["first", "second"]);
  });

  it("returns nothing for no tasks", () => {
    expect(groupTasksByPage([])).toEqual([]);
  });

  it("groups one page's rows into a single section", () => {
    const groups = groupTasksByPage([row("p", "a"), row("p", "b")]);
    expect(groups).toHaveLength(1);
    expect(groups[0]).toEqual({
      slug: "p",
      tasks: [row("p", "a"), row("p", "b")],
    });
  });
});

const counts = (children_total: number, subtasks_total: number, subtasks_done: number) => ({
  children_total,
  subtasks_total,
  subtasks_done,
});

describe("subtaskSummary", () => {
  it("is null without children", () => {
    expect(subtaskSummary(counts(0, 0, 0), false)).toBeNull();
    expect(subtaskSummary(counts(0, 0, 0), true)).toBeNull();
  });

  it("counts plain blocks as nested blocks, singular and plural", () => {
    expect(subtaskSummary(counts(1, 0, 0), false)).toBe("1 nested block");
    expect(subtaskSummary(counts(3, 0, 0), true)).toBe("3 nested blocks");
  });

  it("collapsed with nothing done names the subtasks", () => {
    expect(subtaskSummary(counts(1, 1, 0), false)).toBe("1 subtask");
    expect(subtaskSummary(counts(5, 4, 0), false)).toBe("4 subtasks");
  });

  it("collapsed with progress appends the done count", () => {
    expect(subtaskSummary(counts(4, 4, 1), false)).toBe("4 subtasks \u00b7 1 done");
  });

  it("expanded shows done over total", () => {
    expect(subtaskSummary(counts(4, 4, 2), true)).toBe("2/4 done");
    expect(subtaskSummary(counts(5, 4, 0), true)).toBe("0/4 done");
  });
});

describe("subtaskProgressLabel", () => {
  it("is null without marked subtasks", () => {
    expect(subtaskProgressLabel(counts(0, 0, 0))).toBeNull();
    expect(subtaskProgressLabel(counts(2, 0, 0))).toBeNull();
  });

  it("speaks the progress, singular and plural", () => {
    expect(subtaskProgressLabel(counts(1, 1, 1))).toBe("1 of 1 subtask done");
    expect(subtaskProgressLabel(counts(4, 4, 2))).toBe("2 of 4 subtasks done");
  });
});

describe("hasOpenSubtasks", () => {
  it("is true only while a marked child is open", () => {
    expect(hasOpenSubtasks(counts(0, 0, 0))).toBe(false);
    expect(hasOpenSubtasks(counts(2, 0, 0))).toBe(false);
    expect(hasOpenSubtasks(counts(3, 3, 3))).toBe(false);
    expect(hasOpenSubtasks(counts(3, 3, 2))).toBe(true);
  });
});

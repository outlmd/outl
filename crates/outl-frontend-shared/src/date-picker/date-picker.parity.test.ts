/**
 * Runs the cases `outl_actions::date_picker` runs, from the same file.
 * The Rust module owns the rule; `stepSlug` / `monthGrid` are its
 * declared mirror. The month step is where the two languages disagree
 * by default (chrono clamps January 31st + 1 month to February's last
 * day, JavaScript's `Date` rolls into March), so the fixture is what
 * keeps them saying the same day.
 */
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

import type { WeekStart } from "../journal";
import { monthGrid, stepSlug, type PickMove } from "./index";

interface StepCase {
  why: string;
  cursor: string;
  today: string;
  move: "days" | "months" | "today";
  by: number;
  want: string;
}

interface GridCase {
  why: string;
  year: number;
  month: number;
  week_start: WeekStart;
  rows: (string | null)[][];
}

const here = dirname(fileURLToPath(import.meta.url));
const fixture: { steps: StepCase[]; grids: GridCase[] } = JSON.parse(
  readFileSync(
    join(here, "../../../outl-actions/tests/fixtures/date_picker_cases.json"),
    "utf8",
  ),
);

function moveOf(c: StepCase): PickMove {
  return c.move === "today" ? { kind: "today" } : { kind: c.move, by: c.by };
}

describe("stepSlug parity with outl_actions::date_picker::step", () => {
  it("reads a fixture with real cases in it", () => {
    expect(fixture.steps.length).toBeGreaterThanOrEqual(10);
  });

  for (const c of fixture.steps) {
    it(c.why, () => {
      expect(stepSlug(c.cursor, moveOf(c), c.today)).toBe(c.want);
    });
  }
});

describe("monthGrid parity with outl_actions::date_picker::month_grid", () => {
  it("reads a fixture with real grids in it", () => {
    expect(fixture.grids.length).toBeGreaterThanOrEqual(4);
  });

  for (const g of fixture.grids) {
    it(g.why, () => {
      expect(monthGrid(g.year, g.month - 1, g.week_start)).toEqual(g.rows);
    });
  }
});

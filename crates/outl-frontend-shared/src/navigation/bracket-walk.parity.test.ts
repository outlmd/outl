/**
 * Runs the cases `outl_actions::BracketWalk::at` runs, from the same file.
 * The Rust function owns the rule; `bracketWalk` is its declared mirror.
 */
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { bracketWalk } from "./bracket-walk";

interface Case {
  journal: boolean;
  zoomed: boolean;
  walk: "days" | "history";
}

const here = dirname(fileURLToPath(import.meta.url));
const cases: Case[] = JSON.parse(
  readFileSync(join(here, "../../../outl-actions/tests/fixtures/bracket_walk_cases.json"), "utf8"),
);

describe("bracketWalk parity with outl_actions::BracketWalk", () => {
  it("pins every (journal, zoomed) pair", () => {
    expect(cases).toHaveLength(4);
  });

  for (const c of cases) {
    it(`journal=${c.journal} zoomed=${c.zoomed} -> ${c.walk}`, () => {
      expect(bracketWalk(c.journal, c.zoomed)).toBe(c.walk);
    });
  }
});

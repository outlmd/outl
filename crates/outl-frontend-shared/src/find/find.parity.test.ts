/**
 * Runs the cases `outl_md::find` runs, from the same file. The Rust
 * module owns the rule; `@outl/shared/find` is its declared mirror.
 */
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

import type { BlockNode } from "../api/types";
import { findInBlocks, findInText, landingIndex, type FindHit } from "./index";

interface TextCase {
  name: string;
  text: string;
  query: string;
  ranges: Array<[number, number]>;
}
interface FixtureBlock {
  text: string;
  children: FixtureBlock[];
}
interface OutlineCase {
  name: string;
  query: string;
  blocks: FixtureBlock[];
  matches: Array<{ flat_index: number; start: number; end: number }>;
}
interface LandingCase {
  name: string;
  at: Array<[number, number]>;
  hidden: number[];
  /** `null`: no origin on the searched rows. */
  here: [number, number] | null;
  current: number | null;
}

const here = dirname(fileURLToPath(import.meta.url));
const fixture = join(here, "../../../outl-md/tests/fixtures/find_cases.json");
const cases: { text: TextCase[]; outline: OutlineCase[]; landing: LandingCase[] } =
  JSON.parse(readFileSync(fixture, "utf8"));

let ids = 0;
function toBlock(b: FixtureBlock): BlockNode {
  return {
    id: `b${ids++}`,
    text: b.text,
    todo: null,
    tokens: [],
    collapsed: false,
    properties: [],
    children: b.children.map(toBlock),
  };
}

describe("find parity with outl_md::find", () => {
  it("every case list is non-empty", () => {
    expect(cases.text.length).toBeGreaterThan(0);
    expect(cases.outline.length).toBeGreaterThan(0);
    expect(cases.landing.length).toBeGreaterThan(0);
  });

  for (const c of cases.text) {
    it(`text: ${c.name}`, () => {
      expect(findInText(c.text, c.query)).toEqual(c.ranges);
    });
  }

  for (const c of cases.outline) {
    it(`outline: ${c.name}`, () => {
      const got = findInBlocks(c.blocks.map(toBlock), c.query).hits.map((h) => ({
        flat_index: h.flat,
        start: h.start,
        end: h.end,
      }));
      expect(got).toEqual(c.matches);
    });
  }

  // The shipped `landingIndex`, the function `<FindBar />` calls, against
  // `outl_md::find::landing_index`: not a re-composition of its steps.
  for (const c of cases.landing) {
    it(`landing: ${c.name}`, () => {
      const hits: FindHit[] = c.at.map(([flat, start]) => ({
        blockId: `b${flat}`,
        flat,
        start,
        end: start + 1,
        hidden: c.hidden.includes(flat),
      }));
      const got = landingIndex({ hits, originFlat: c.here?.[0] ?? null }, c.here?.[1] ?? 0);
      expect(got).toBe(c.current);
    });
  }
});

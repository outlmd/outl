/**
 * Runs the cases `outl_md::search` runs, from the same file. The Rust
 * module owns the rule and the ranking; `@outl/shared/search` is the
 * declared mirror of its matching half.
 */
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

import { matchesQuery, searchQuery } from "./index";

interface SearchCase {
  name: string;
  query: string;
  haystacks: string[];
  matches: boolean;
}

const here = dirname(fileURLToPath(import.meta.url));
const fixture = join(here, "../../../outl-md/tests/fixtures/search_cases.json");
const { cases }: { cases: SearchCase[] } = JSON.parse(readFileSync(fixture, "utf8"));

describe("outl_md::search parity", () => {
  for (const c of cases) {
    it(c.name, () => {
      const q = searchQuery(c.query);
      if (!q) {
        expect(c.matches).toBe(false);
        return;
      }
      expect(matchesQuery(q, c.haystacks)).toBe(c.matches);
    });
  }

  it("blank queries are null", () => {
    expect(searchQuery("")).toBeNull();
    expect(searchQuery("  \t  ")).toBeNull();
  });

  it("U+FEFF is not a separator", () => {
    expect(searchQuery("a﻿b")?.terms).toEqual(["a﻿b"]);
  });

  it("repeated terms are deduped, and one occurrence satisfies them", () => {
    const q = searchQuery("Foo  foo");
    expect(q?.terms).toEqual(["foo"]);
    expect(q && matchesQuery(q, ["a FOO b"])).toBe(true);
    expect(q && matchesQuery(q, ["bar"])).toBe(false);
  });
});

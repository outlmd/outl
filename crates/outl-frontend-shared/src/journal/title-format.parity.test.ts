/**
 * Runs the cases `outl_actions::journal_title_format` runs, from the same
 * file. The Rust module owns the rule; `formatJournalTitle` is its declared
 * mirror, so a month or weekday name spelled differently, an ordinal that
 * misses the teens, or a quote handled another way fails here.
 */
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

import { formatJournalTitle, JOURNAL_TITLE_PRESETS, journalSlugToDate } from "./index";

interface FormatCase {
  why: string;
  pattern: string;
  date: string;
  want: string;
}

const here = dirname(fileURLToPath(import.meta.url));
const fixture: {
  format: FormatCase[];
  invalid: { why: string; pattern: string }[];
  presets: string[];
} =
  JSON.parse(
    readFileSync(
      join(here, "../../../outl-actions/tests/fixtures/journal_title_cases.json"),
      "utf8",
    ),
  );

describe("formatJournalTitle parity with outl_actions::journal_title_format", () => {
  it("reads a fixture with real cases in it", () => {
    expect(fixture.format.length).toBeGreaterThanOrEqual(20);
  });

  for (const c of fixture.format) {
    it(c.why, () => {
      const date = journalSlugToDate(c.date);
      expect(date).not.toBeNull();
      expect(formatJournalTitle(c.pattern, date as Date)).toBe(c.want);
    });
  }

  it("never throws on a pattern the backend would have refused", () => {
    const date = journalSlugToDate("2026-12-14") as Date;
    for (const c of fixture.invalid) {
      expect(() => formatJournalTitle(c.pattern, date)).not.toThrow();
    }
  });
});

describe("JOURNAL_TITLE_PRESETS mirrors outl_actions::JOURNAL_TITLE_PRESETS", () => {
  it("offers the presets the Rust owner lists, in its order", () => {
    expect([...JOURNAL_TITLE_PRESETS]).toEqual(fixture.presets);
  });
});

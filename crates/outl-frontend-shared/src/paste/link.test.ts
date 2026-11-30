/**
 * Pins the TS mirror of `outl_md::link_paste` against the shared
 * fixture the Rust suite reads too. Add cases there, not here.
 */
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";
import { BLOCKED_LINK_SCHEMES, linkOverSelection, pasteableUrl } from "./link";

interface Case {
  why: string;
  before: string;
  selected: string;
  after: string;
  clipboard: string;
  replacement: string | null;
}

const fixture = JSON.parse(
  readFileSync(
    resolve(__dirname, "../../../outl-md/tests/link-paste-cases.json"),
    "utf8",
  ),
) as { cases: Case[] };

describe("link paste fixture", () => {
  it("has enough cases that a shrunk fixture fails", () => {
    expect(fixture.cases.length).toBeGreaterThanOrEqual(40);
  });

  for (const c of fixture.cases) {
    it(c.why, () => {
      expect(linkOverSelection(c.before, c.selected, c.after, c.clipboard)).toBe(
        c.replacement,
      );
    });
  }
});

describe("pasteableUrl", () => {
  it("encodes parens and trims Unicode whitespace", () => {
    expect(pasteableUrl(" https://x.com/a_(b)\n")).toBe(
      "https://x.com/a%5F%28b%29",
    );
  });

  it("does not trim a BOM", () => {
    expect(pasteableUrl("﻿https://x.com")).toBeNull();
  });

  it("blocks the dangerous schemes", () => {
    for (const s of BLOCKED_LINK_SCHEMES) {
      expect(pasteableUrl(`${s}:x`)).toBeNull();
    }
  });
});

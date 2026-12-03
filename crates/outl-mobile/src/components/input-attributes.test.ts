/**
 * The soft keyboard is configured by attributes on the field, and each
 * one is a decision a later edit can drop without anything failing: the
 * return key says the wrong verb, autocorrect rewrites a page slug, the
 * search field gets a red squiggle under every query.
 *
 * Same trade as `sheets.bounded.test.ts`: this reads the source, because
 * jsdom has no keyboard to ask. What it pins is that the attribute is
 * still declared on the element that owns it.
 */

import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

const DIR = import.meta.dirname;

/** The element whose source contains `marker`, from its tag to `/>`. */
function field(file: string, tag: "input" | "textarea", marker: string): string {
  const src = readFileSync(join(DIR, file), "utf8");
  const at = src.indexOf(marker);
  expect(at, `marker not found in ${file}: ${marker}`).toBeGreaterThan(-1);
  const open = src.lastIndexOf(`<${tag}`, at);
  expect(open, `no <${tag}> before ${marker}`).toBeGreaterThan(-1);
  const close = src.indexOf("/>", at);
  return src.slice(open, close);
}

describe("block editor textarea", () => {
  const el = () => field("BlockTextarea.tsx", "textarea", "<textarea");

  it("labels return as a newline, not a submit", () => {
    expect(el()).toContain('enterkeyhint="enter"');
  });

  it("keeps autocorrect on, because QuickType is the bar the user types with", () => {
    // `OutlSwizzle` kills the smart punctuation natively; turning
    // autocorrect off here would hide the prediction bar as well.
    // Anchored to an attribute line: the comment above it names the
    // attribute in prose.
    expect(el()).not.toMatch(/^\s*autocorrect=/m);
    expect(el()).toContain('autocapitalize="off"');
  });
});

describe("search fields", () => {
  const cases = [
    { file: "PageSwitcher.tsx", marker: "ref={searchInput}" },
    { file: "PluginSheet.tsx", marker: 'placeholder="Search plugins…"' },
  ];

  for (const { file, marker } of cases) {
    it(`${file} is a search field with a search key and no correction`, () => {
      const el = field(file, "input", marker);
      expect(el).toContain('type="search"');
      expect(el).toContain('enterkeyhint="search"');
      expect(el).toContain('autocorrect="off"');
      expect(el).toContain("spellcheck={false}");
    });
  }

  it("the page switcher hides WebKit's clear button, because it draws its own", () => {
    // Two clear buttons side by side otherwise: the native one inside
    // the field and the switcher's `aria-label="Clear"` beside it.
    expect(field("PageSwitcher.tsx", "input", "ref={searchInput}")).toContain(
      "[&::-webkit-search-cancel-button]:appearance-none",
    );
  });
});

describe("name and key fields", () => {
  it("the page name field says done", () => {
    expect(field("PageNameSheet.tsx", "input", "ref={input}")).toContain(
      'enterkeyhint="done"',
    );
  });

  it("the property key field is never corrected, and its return key says next", () => {
    const el = field("PropertiesSheet.tsx", "input", 'aria-label="Property key"');
    expect(el).toContain('autocorrect="off"');
    expect(el).toContain('autocapitalize="none"');
    expect(el).toContain("spellcheck={false}");
    // Return picks the key and moves on to the value, like the Next button.
    expect(el).toContain('enterkeyhint="next"');
  });
});

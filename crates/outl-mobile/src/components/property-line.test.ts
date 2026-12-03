/**
 * The property attribute line owns its own type scale, and neither
 * call site here may take it back.
 *
 * This file was born from a cascade trap: an unlayered
 * `font-size: inherit` on form controls in `src/styles.css` beat every
 * `text-*` utility, so the property pills' `text-[11px]` was dead and
 * they painted at the block body's 17px, centred, wrapping to three
 * lines each. That rule is gone (the system text size could not reach a
 * control past it), but the single-owner rule it produced stays:
 * `<BlockProperties />` puts the scale on its own container, and a
 * client passing a size down puts a second owner on that one fact, or
 * hand-rolls the row out of `<button>`s again, which is what the page
 * strip used to be.
 *
 * Source reads rather than renders: the question is who owns the size,
 * which no computed style answers.
 */
import { readFileSync } from "node:fs";
import { join } from "node:path";

import { describe, expect, it } from "vitest";

// The block's read branch, extracted from `BlockBody.tsx` so the
// backlink rows render it too.
const BODY = readFileSync(join(import.meta.dirname, "BlockReadBody.tsx"), "utf8");
const JOURNAL = readFileSync(join(import.meta.dirname, "Journal.tsx"), "utf8");

/** A size utility: an arbitrary pixel size or one of the type tokens. */
const SIZE =
  /\btext-(\[\d|micro\b|caption[12]\b|footnote\b|code\b|subheadline\b|callout\b|body\b|title[12]\b)/;

/** The `<BlockProperties … />` call in `source`, attributes and all. */
function propertiesCall(source: string, where: string): string {
  const at = source.indexOf("<BlockProperties");
  expect(at, `${where} still renders the attribute line`).toBeGreaterThan(-1);
  return source.slice(at, source.indexOf("/>", at));
}

describe("the block's attribute line", () => {
  it("lets the component own the type scale", () => {
    // `rowClass` is for padding and margins. A size passed here would
    // land on the container and *work*, which is worse than failing:
    // it puts a second owner on the one fact the component exists to
    // hold, and the two drift at the next design pass.
    const call = propertiesCall(BODY, "BlockReadBody");
    expect(call).not.toMatch(SIZE);
  });

  it("opens the sheet instead of editing in place", () => {
    // Editing left the outline: a field is edited in the properties
    // sheet, which is a form. `onCommit` coming back here would mean
    // the pills came back with it.
    const call = propertiesCall(BODY, "BlockReadBody");
    expect(call).toContain("onOpen");
    expect(call).not.toContain("onCommit");
  });
});

describe("the page's attribute line", () => {
  it("uses the shared component, not hand-rolled buttons", () => {
    // It used to be a `<For>` over `<button>`s in a scrolling strip —
    // a second implementation of the same row, which is how the page's
    // metadata and a block's came to look like different kinds of
    // thing, and how the dead `text-[11px]` got written twice.
    const call = propertiesCall(JOURNAL, "Journal");
    expect(call).toContain("page_properties");
    expect(JOURNAL).not.toContain("editableProperties(");
  });

  it("lets the component own the type scale here too", () => {
    expect(propertiesCall(JOURNAL, "Journal")).not.toMatch(SIZE);
  });
});

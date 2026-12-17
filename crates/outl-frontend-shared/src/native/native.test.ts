/**
 * Pins the native baseline (`./styles.css`, DESIGN.md → "Native feel").
 *
 * The rule only holds while every client imports it, while it stays inside
 * `@layer base`, and while no component puts the web page back one class
 * at a time. A stylesheet has no type checker, so these are source reads.
 */
import { readdirSync, readFileSync } from "node:fs";
import { join, relative } from "node:path";
import { describe, expect, it } from "vitest";

const crates = join(__dirname, "..", "..", "..");
const baseline = readFileSync(join(__dirname, "styles.css"), "utf8");

const CLIENTS = ["outl-desktop", "outl-mobile"];

function walk(dir: string): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((e) =>
    e.isDirectory() ? walk(join(dir, e.name)) : [join(dir, e.name)],
  );
}

const stripComments = (css: string) => css.replace(/\/\*[\s\S]*?\*\//g, "");

/** A stylesheet's text without its comments, so prose that names a class
 *  is not read as a use of it. */
const source = (f: string) => {
  const text = readFileSync(f, "utf8");
  return f.endsWith(".css") ? stripComments(text) : text;
};

/** Source files of the surfaces a mouse reaches: the desktop and the
 *  shared library both clients render. Mobile has no pointer. */
const pointerSources = () =>
  [join(crates, "outl-desktop", "src"), join(crates, "outl-frontend-shared", "src")]
    .flatMap(walk)
    .filter((f) => /\.(tsx|css)$/.test(f))
    .filter((f) => !/\.test\.tsx?$/.test(f));

describe("native baseline", () => {
  it.each(CLIENTS)("%s imports it right after tailwindcss", (client) => {
    const css = readFileSync(join(crates, client, "src", "styles.css"), "utf8");
    const imports = css.split("\n").filter((l) => l.startsWith("@import"));
    // Before the other shared sheets, so a later sheet can still override
    // it on purpose (`user-select: all` on the ahead-of-log command).
    expect(imports.slice(0, 2)).toEqual([
      '@import "tailwindcss";',
      '@import "@outl/shared/native/styles";',
    ]);
  });

  it("is entirely inside @layer base", () => {
    // Unlayered, `html { cursor: default }` would outrank every
    // `cursor-pointer` utility in the app.
    const css = stripComments(baseline).trim();
    expect(css.startsWith("@layer base {")).toBe(true);
    expect(css.endsWith("}")).toBe(true);
    const body = css.slice("@layer base {".length, -1);
    let depth = 0;
    for (const ch of body) {
      if (ch === "{") depth += 1;
      if (ch === "}") depth -= 1;
      expect(depth).toBeGreaterThanOrEqual(0);
    }
    expect(depth).toBe(0);
  });

  it("makes chrome unselectable and gives every field its selection back", () => {
    const css = stripComments(baseline);
    expect(css).toMatch(/html \{[^}]*-webkit-user-select: none;[^}]*user-select: none;/);
    // WebKit can refuse typing in a field that inherits `none` (iOS).
    for (const field of ["textarea", "input", '[contenteditable="true"]', ".outl-selectable"]) {
      const rule = new RegExp(`${field.replace(/[.[\]"]/g, "\\$&")},?[^{]*\\{[^}]*-webkit-user-select: text;`);
      expect(css).toMatch(rule);
    }
  });

  it("leaves no select-none utility behind: chrome already is", () => {
    // The one place it still earns its keep: a decoration drawn *inside*
    // `.outl-selectable` text, which the opt-in would otherwise drag into
    // every copy (the embed's `·` bullet, once per embedded line).
    const INSIDE_SELECTABLE_TEXT = ["outl-frontend-shared/src/markdown/EmbeddedSubtree.tsx"];
    const offenders = pointerSources()
      .filter((f) => !INSIDE_SELECTABLE_TEXT.includes(relative(crates, f)))
      .filter((f) => /\bselect-none\b/.test(source(f)))
      .map((f) => relative(crates, f));
    expect(offenders).toEqual([]);
  });

  it("keeps the pointing hand on things that read as links only", () => {
    // A native button is an arrow. The hand is for a link in text: a
    // `[[ref]]`, a `#tag`, a URL, an embed title, a backlink's crumb, a
    // code fence's template name. A new file here needs that argument.
    const LINKS = [
      "outl-frontend-shared/src/markdown/MarkdownInline.tsx",
      "outl-frontend-shared/src/markdown/BlockRefToken.tsx",
      "outl-frontend-shared/src/markdown/PageEmbed.tsx",
      "outl-desktop/src/components/BacklinkRow.tsx",
      "outl-desktop/src/components/CodeFenceView.tsx",
    ];
    const offenders = pointerSources()
      .filter((f) => /cursor-pointer|cursor:\s*pointer/.test(source(f)))
      .map((f) => relative(crates, f))
      .filter((f) => !LINKS.includes(f));
    expect(offenders).toEqual([]);
  });
});

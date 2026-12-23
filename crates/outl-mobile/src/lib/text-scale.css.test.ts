/**
 * Pins the stylesheet half of the system text size (`lib/text-scale.ts`).
 *
 * A pixel size written into a class is a size the user's Settings cannot
 * reach: `text-[13px]` stays 13px at AX3. So every size goes through a
 * token named after the iOS text style it matches, and every token
 * multiplies by `--outl-type-scale`. The chrome caps that through
 * `.outl-chrome-type`.
 *
 * Source reads rather than renders: happy-dom does not run Tailwind, so a
 * computed style would pass either way.
 */
import { readdirSync, readFileSync } from "node:fs";
import { join, relative } from "node:path";
import { describe, expect, it } from "vitest";

const src = join(__dirname, "..");
const css = readFileSync(join(src, "styles.css"), "utf8");
const read = (rel: string) => readFileSync(join(src, rel), "utf8");

function walk(dir: string): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((e) =>
    e.isDirectory() ? walk(join(dir, e.name)) : [join(dir, e.name)],
  );
}

/** iOS text style -> its size at the default (Large) setting. */
const TOKENS: Record<string, number> = {
  micro: 10,
  caption2: 11,
  caption1: 12,
  footnote: 13,
  code: 14,
  subheadline: 15,
  callout: 16,
  body: 17,
  title3: 20,
  title2: 22,
  title1: 28,
  "large-title": 34,
};

describe("type tokens", () => {
  it("declares them inline, so a scale set on an ancestor reaches them", () => {
    // Without `inline` the token is resolved once on :root, and
    // `.outl-chrome-type` overriding the scale further down changes nothing.
    expect(css).toMatch(/@theme inline\s*\{[^}]*--text-body:/);
  });

  it.each(Object.entries(TOKENS))("--text-%s is %ipx times the scale", (name, px) => {
    expect(css).toContain(`--text-${name}: calc(${px}px * var(--outl-type-scale));`);
  });

  it("defaults both scales to 1 for a browser or a silent native side", () => {
    expect(css).toMatch(/:root\s*\{[^}]*--outl-type-scale:\s*1;[^}]*--outl-chrome-scale:\s*1;/);
  });

  it("points the chrome at the capped scale", () => {
    expect(css).toMatch(
      /\.outl-chrome-type\s*\{[^}]*--outl-type-scale:\s*var\(--outl-chrome-scale\);/,
    );
  });

  it("sizes the body through the scale", () => {
    expect(css).toMatch(/\nbody\s*\{[^}]*font-size:\s*calc\(17px \* var\(--outl-type-scale\)\);/);
  });
});

describe("no size escapes the scale", () => {
  it("has no text-[Npx] class anywhere in the mobile sources", () => {
    const offenders = walk(src)
      .filter((f) => /\.(tsx?|css)$/.test(f))
      .filter((f) => !f.endsWith(".test.ts") && !f.endsWith(".test.tsx"))
      .flatMap((f) =>
        readFileSync(f, "utf8")
          .split("\n")
          .map((line, i) => ({ line, i }))
          .filter(({ line }) => /text-\[\d+(\.\d+)?px\]/.test(line))
          .map(({ line, i }) => `${relative(src, f)}:${i + 1}: ${line.trim()}`),
      );
    expect(offenders).toEqual([]);
  });

  // The shared renderer draws inside every block body here (inline code,
  // refs, embeds, tables, the property line), so a pixel there is a size
  // Dynamic Type cannot reach either. It multiplies by the same scale,
  // with a fallback of 1 so the desktop, which never sets it, keeps the
  // exact design size.
  it("has no fixed text size in the shared markdown renderer", () => {
    const markdown = join(src, "..", "..", "outl-frontend-shared", "src", "markdown");
    const offenders = walk(markdown)
      .filter((f) => /\.tsx?$/.test(f) && !/\.test\.tsx?$/.test(f))
      .flatMap((f) =>
        readFileSync(f, "utf8")
          .split("\n")
          .map((line, i) => ({ line, i }))
          .filter(({ line }) => !/^\s*(\*|\/\/)/.test(line))
          .filter(({ line }) => /\btext-\[\d+(\.\d+)?px\]/.test(line))
          .map(({ line, i }) => `${relative(markdown, f)}:${i + 1}: ${line.trim()}`),
      );
    expect(offenders).toEqual([]);
  });

  // Page zoom is locked (index.html), so a fixed size in a shared
  // stylesheet mobile imports (fenced code, the warning banners) has no
  // way to grow at all.
  it.each(["highlight/styles.css", "warnings/styles.css"])(
    "every font-size in @outl/shared/%s follows the scale",
    (rel) => {
      const sheet = readFileSync(
        join(src, "..", "..", "outl-frontend-shared", "src", rel),
        "utf8",
      );
      const sizes = [...sheet.matchAll(/font-size:\s*([^;]+);/g)].map((m) => m[1]);
      expect(sizes.length).toBeGreaterThan(0);
      for (const size of sizes) {
        if (size === "inherit") continue;
        expect(size).toMatch(/^calc\([0-9.]+(px|rem) \* var\(--outl-type-scale, 1\)\)$/);
      }
    },
  );

  it("no longer forces font-size on form controls outside a layer", () => {
    // The unlayered `button, input, textarea { font-size: inherit }` beat
    // every `text-*` utility on a control, so the scale never reached one.
    expect(css).not.toMatch(/button,\s*input,\s*textarea\s*\{[^}]*font-size:\s*inherit/);
  });
});

describe("chrome is capped", () => {
  it.each([
    "components/BottomBar.tsx",
    "components/JournalChrome.tsx",
    "components/WeekStrip.tsx",
    "components/TasksSheet.tsx",
    "components/TrashSheet.tsx",
    "components/HistorySheet.tsx",
    "components/DevicesSheet.tsx",
    "components/Calendar.tsx",
    "components/PageSwitcher.tsx",
  ])("%s opts into .outl-chrome-type", (file) => {
    expect(read(file)).toContain("outl-chrome-type");
  });
});

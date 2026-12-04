import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";

import { describe, expect, it } from "vitest";

/**
 * Invariant 13 for the canvas: every colour in `src/graph/` is a palette
 * token read through `lib/palette-vars.ts`, and every transparency is
 * `globalAlpha`. A colour literal here would be a second definition the
 * theme cannot reach, so this fails on one. Tests are skipped because
 * they hold fake token values and this file's own patterns.
 */

const DIR = join(process.cwd(), "src", "graph");

function sources(dir: string): string[] {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) return sources(path);
    if (!/\.(ts|tsx)$/.test(name) || /\.test\.tsx?$/.test(name)) return [];
    return [path];
  });
}

const HEX = new RegExp("#[0-9a-fA-F]{3,8}\\b");
const FUNC = new RegExp("\\b(rgba?|hsla?|oklch|oklab)\\(");

describe("src/graph has no colour literals", () => {
  it("finds sources to check", () => {
    expect(sources(DIR).length).toBeGreaterThan(3);
  });

  it.each(sources(DIR).map((p) => [p.slice(DIR.length + 1), p]))("%s", (_name, path) => {
    const text = readFileSync(path, "utf8");
    expect(text).not.toMatch(HEX);
    expect(text).not.toMatch(FUNC);
  });
});

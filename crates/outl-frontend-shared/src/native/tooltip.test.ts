/**
 * Tooltip policy (DESIGN.md → "Native feel").
 *
 * `title=` becomes a native AppKit tooltip in the desktop webview, so it
 * stays, but only where a control has no words of its own: an icon-only
 * button, spelled "action + chord". Two shapes keep coming back and both
 * read as a web page:
 *
 * - an instruction (`title="Click to …"`): a native control never
 *   explains how to click it;
 * - a raw URL (`title={tok.href}`): the link text already is the URL, or
 *   its label, and a hover that repeats it is noise.
 *
 * A source read, because a tooltip has no type and no test of its own.
 */
import { readdirSync, readFileSync } from "node:fs";
import { join, relative } from "node:path";
import { describe, expect, it } from "vitest";

const crates = join(__dirname, "..", "..", "..");

function walk(dir: string): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((e) =>
    e.isDirectory() ? walk(join(dir, e.name)) : [join(dir, e.name)],
  );
}

/** The surfaces a pointer reaches: the desktop, and the shared library
 *  it renders. Tests are excluded, since they name the shapes they ban. */
const sources = () =>
  [join(crates, "outl-desktop", "src"), join(crates, "outl-frontend-shared", "src")]
    .flatMap(walk)
    .filter((f) => /\.tsx$/.test(f))
    .filter((f) => !/\.test\.tsx$/.test(f));

/**
 * Files that still carry a banned shape and belong to another change in
 * flight. Each entry is a debt, not an exemption: delete the line when
 * the file is fixed, and never add one.
 */
const PENDING = new Set<string>([]);

/** `title="Click to …"`, or a `{…}` expression with one in any branch
 *  of a ternary (the bullet spelled five of them across seven lines). */
const INSTRUCTION = /title=(?:"|\{[^}]*["`])\s*Click to/i;

function offenders(pattern: RegExp): string[] {
  return sources()
    .filter((f) => pattern.test(readFileSync(f, "utf8")))
    .map((f) => relative(crates, f))
    .filter((f) => !PENDING.has(f));
}

describe("tooltip policy", () => {
  it("has no instruction tooltips", () => {
    expect(offenders(INSTRUCTION)).toEqual([]);
  });

  it("does not repeat a URL as a tooltip", () => {
    // `title={tok.href}`, `title={props.href}`, `title={href}`.
    expect(offenders(/title=\{\s*[\w.]*\bhref\s*\}/)).toEqual([]);
  });

  it("puts no tooltip on an element hidden from assistive tech", () => {
    // `aria-hidden` says "decoration"; a tooltip on it is a label nobody
    // can reach by keyboard and a screen reader never hears.
    const tag = /<\w+\b[^<>]*aria-hidden="true"[^<>]*\btitle=|<\w+\b[^<>]*\btitle=[^<>]*aria-hidden="true"/;
    expect(offenders(tag)).toEqual([]);
  });

  it("keeps the pending list honest", () => {
    // A pending file that no longer offends is a stale entry.
    const banned = [INSTRUCTION, /title=\{\s*[\w.]*\bhref\s*\}/];
    for (const f of PENDING) {
      const text = readFileSync(join(crates, f), "utf8");
      expect(banned.some((p) => p.test(text)), f).toBe(true);
    }
  });
});

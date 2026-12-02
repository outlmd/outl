/**
 * `paintFind`: count on raw text, paint on rendered text, the TUI's
 * split. A fake registry stands in for `CSS.highlights`, which
 * happy-dom does not have.
 */
import { afterEach, describe, expect, it, vi } from "vitest";

import type { FindHit } from "@outl/shared/find";

import {
  clearFindPaint,
  FIND_ALL,
  FIND_CURRENT,
  paintCurrent,
  paintHits,
  type HighlightEnv,
} from "./find-paint";

/** What `<FindBar />` does on a new match: every hit, then the current. */
function paintFind(hits: FindHit[], current: FindHit | null, query: string, env: HighlightEnv | null) {
  const paint = paintHits(hits, query, env);
  return { painted: paint.painted, current: paintCurrent(paint, hits, current, env) };
}

function fakeEnv(): HighlightEnv & { got: Map<string, string[]> } {
  const got = new Map<string, string[]>();
  return {
    got,
    // `offset:text`, so two hits with the same text can be told apart.
    set: (name, ranges) => got.set(name, ranges.map((r) => `${r.startOffset}:${r.toString()}`)),
    clear: (name) => {
      got.delete(name);
    },
  };
}

/** An outline row as `<BlockRow />` / `<BlockBody />` render it. */
function row(id: string, bodyHtml: string): void {
  const el = document.createElement("div");
  el.setAttribute("data-block-id", id);
  el.innerHTML = `<div data-find-body="${id}">${bodyHtml}</div>`;
  document.body.appendChild(el);
}

const hit = (blockId: string, start: number, end: number, hidden = false): FindHit => ({
  blockId,
  flat: 0,
  start,
  end,
  hidden,
});

afterEach(() => {
  document.body.innerHTML = "";
});

describe("paintFind", () => {
  it("paints every rendered hit of a counted row, across inline elements", () => {
    // Raw `**need**le needle`: the markers are hidden, the word is split.
    row("a", "<strong>need</strong>le needle");
    const env = fakeEnv();
    const out = paintFind([hit("a", 2, 10), hit("a", 11, 17)], hit("a", 2, 10), "needle", env);
    expect(out).toEqual({ painted: 2, current: true });
    expect(env.got.get(FIND_ALL)).toEqual(["0:needle", "3:needle"]);
    expect(env.got.get(FIND_CURRENT)).toEqual(["0:needle"]);
  });

  it("paints the k-th rendered hit as current", () => {
    row("a", "one x two x");
    const env = fakeEnv();
    const hits = [hit("a", 4, 5), hit("a", 10, 11)];
    paintFind(hits, hits[1], "x", env);
    expect(env.got.get(FIND_ALL)).toEqual(["4:x", "10:x"]);
    expect(env.got.get(FIND_CURRENT)).toEqual(["10:x"]);
  });

  it("does not paint a row whose raw text does not count", () => {
    // A resolved ((ref)) shows `needle` on a row that holds only a handle.
    row("a", "needle");
    row("b", "needle here");
    const env = fakeEnv();
    const out = paintFind([hit("b", 0, 6)], null, "needle", env);
    expect(out.painted).toBe(1);
    expect(env.got.has(FIND_CURRENT)).toBe(false);
  });

  it("skips a folded hit and a row that is not mounted", () => {
    row("a", "needle");
    const env = fakeEnv();
    const out = paintFind([hit("a", 0, 6, true), hit("gone", 0, 6)], null, "needle", env);
    expect(out.painted).toBe(0);
  });

  it("does not paint a backlink row that renders the same block", () => {
    const el = document.createElement("div");
    el.setAttribute("data-backlink-row", "a");
    el.innerHTML = `<div data-find-body="a">needle</div>`;
    document.body.appendChild(el);
    const env = fakeEnv();
    expect(paintFind([hit("a", 0, 6)], null, "needle", env).painted).toBe(0);
  });

  it("paints nothing and does not throw where the API is missing", () => {
    row("a", "needle");
    expect(paintFind([hit("a", 0, 6)], hit("a", 0, 6), "needle", null)).toEqual({
      painted: 0,
      current: false,
    });
    expect(() => clearFindPaint(null)).not.toThrow();
  });

  it("finds the rows with one document scan, not one per hit row", () => {
    for (const id of ["a", "b", "c"]) row(id, "needle");
    const all = vi.spyOn(document, "querySelectorAll");
    const one = vi.spyOn(document, "querySelector");
    const env = fakeEnv();
    const out = paintFind([hit("a", 0, 6), hit("b", 0, 6), hit("c", 0, 6)], null, "needle", env);
    expect(out.painted).toBe(3);
    expect(all).toHaveBeenCalledTimes(1);
    expect(one).not.toHaveBeenCalled();
    vi.restoreAllMocks();
  });

  it("moving the current hit repaints neither every hit nor the DOM", () => {
    row("a", "x x");
    const hits = [hit("a", 0, 1), hit("a", 2, 3)];
    const env = fakeEnv();
    const paint = paintHits(hits, "x", env);
    const sets: string[] = [];
    const spy: HighlightEnv = { set: (n, r) => (sets.push(n), env.set(n, r)), clear: env.clear };
    const scan = vi.spyOn(document, "querySelectorAll");
    expect(paintCurrent(paint, hits, hits[1], spy)).toBe(true);
    expect(sets).toEqual([FIND_CURRENT]);
    expect(scan).not.toHaveBeenCalled();
    expect(env.got.get(FIND_CURRENT)).toEqual(["2:x"]);
    vi.restoreAllMocks();
  });

  it("clears both names", () => {
    row("a", "needle");
    const env = fakeEnv();
    paintFind([hit("a", 0, 6)], hit("a", 0, 6), "needle", env);
    clearFindPaint(env);
    expect(env.got.size).toBe(0);
  });
});

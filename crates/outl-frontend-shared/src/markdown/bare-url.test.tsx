/**
 * Pins how a URL typed as plain text renders, against the fixture
 * `cargo test -p outl-md` (bare_url_cases) reads too. Rust owns the
 * detection; this side proves the tokens it emits come out as a link
 * that opens like `[text](url)` and leaves the text as typed.
 * Add cases there, not here.
 */
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { render } from "solid-js/web";
import { describe, expect, it, vi } from "vitest";

import type { InlineToken } from "../api/types";
import { MarkdownInline } from "./MarkdownInline";

vi.mock("../api/commands", () => ({
  readAssetDataUrl: () => Promise.resolve(""),
}));

interface Case {
  why: string;
  text: string;
  tokens: InlineToken[];
  shown: string;
  links: string[];
}

const fixture = JSON.parse(
  readFileSync(
    resolve(__dirname, "../../../outl-md/tests/bare-url-cases.json"),
    "utf8",
  ),
) as { cases: Case[] };

/**
 * Mount the tokens inside a row whose own click handler counts, the way
 * a client's block row enters edit mode on click. Solid delegates
 * `onClick` to the document, so the row has to be a Solid handler too
 * for `stopPropagation` to mean what it means in the app.
 */
function mount(tokens: InlineToken[]) {
  const opened: string[] = [];
  let rowClicks = 0;
  const host = document.createElement("div");
  document.body.appendChild(host);
  const dispose = render(
    () => (
      <div onClick={() => rowClicks++}>
        <MarkdownInline
          tokens={tokens}
          variant="inline"
          onLinkClick={(href) => opened.push(href)}
          onRefClick={() => {}}
          onTagClick={() => {}}
        />
      </div>
    ),
    host,
  );
  return {
    host,
    opened,
    rowClicks: () => rowClicks,
    dispose: () => {
      dispose();
      host.remove();
    },
  };
}

describe("bare URL fixture", () => {
  it("has enough cases that a shrunk fixture fails", () => {
    expect(fixture.cases.length).toBeGreaterThanOrEqual(30);
  });

  for (const c of fixture.cases) {
    it(c.why, () => {
      const m = mount(c.tokens);
      expect(m.host.textContent).toBe(c.shown);
      for (const el of m.host.querySelectorAll<HTMLElement>('[role="button"]')) {
        el.click();
      }
      expect(m.opened).toEqual(c.links);
      // A click on a link never reaches the row, so it opens the URL
      // without also entering edit mode.
      expect(m.rowClicks()).toBe(0);
      m.dispose();
    });
  }
});

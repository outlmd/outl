/**
 * Pins the desktop chrome to the macOS type scale, keeps hover paint off
 * native controls, and pins the selected state to the system accent
 * (DESIGN.md → "Native feel").
 *
 * These are source reads: a class string has no type checker, and the
 * drift this guards against arrives one `text-[12.5px]` or one
 * `hover:bg-…` at a time.
 */
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

const componentsDir = __dirname;
const stylesheet = readFileSync(join(componentsDir, "..", "styles.css"), "utf8");

/** Files that paint the outline's block text, or the row it sits in.
 *  Block text is not chrome and keeps its own size, so the chrome
 *  scale does not reach these. */
const BLOCK_SURFACES = new Set([
  "OutlineView.tsx",
  // The outline body moved out of OutlineView and keeps its block-surface sizing.
  "LiveDayBody.tsx",
  // A read-only block row of the journal stream: sized like BlockRow.
  "StreamPreviewRow.tsx",
  "BlockRow.tsx",
  "BlockBody.tsx",
  "BlockEditor.tsx",
  "BacklinkRowEditor.tsx",
  "PropertyEditor.tsx",
  "CodeFenceView.tsx",
  // The fold chevron sits in the outline row's gutter and is sized with it.
  "FoldChevron.tsx",
]);

const chromeFiles = () =>
  readdirSync(componentsDir)
    .filter((f) => f.endsWith(".tsx") && !/\.test\.tsx$/.test(f))
    .filter((f) => !BLOCK_SURFACES.has(f));

/** A line in a chrome file that may keep a raw size, and why. The
 *  snippet is matched as a substring of the line. */
const SIZE_EXCEPTIONS: { file: string; snippet: string; why: string }[] = [
  {
    file: "BacklinkRow.tsx",
    snippet: "text-sm leading-snug",
    why: "a backlink's body is block text, read at block size",
  },
  {
    file: "BacklinkRow.tsx",
    snippet: "text-[13px] leading-none",
    why: "the backlink's bullet, sized with the block text beside it",
  },
  {
    file: "UnlinkedReferenceRow.tsx",
    snippet: "text-sm leading-snug",
    why: "a mention's body is block text, read at block size",
  },
  {
    file: "ChromeToggleBar.tsx",
    snippet: "text-[14px] leading-none",
    why: "an icon glyph, and icons render at 14px (DESIGN.md → Typography)",
  },
  {
    file: "TimelinePanel.tsx",
    snippet: "font-mono text-[13px]",
    why: "a history entry shows the block's text, a literal in mono",
  },
];

/** Rows that are list items hovered to pick one: a native list or menu
 *  tracks the pointer there, a native button does not. */
const HOVER_EXCEPTIONS: { file: string; snippet: string; why: string }[] = [
  {
    file: "BacklinkRow.tsx",
    snippet: "text-sm leading-snug hover:bg-",
    why: "a backlink's body row, clicked to edit that block",
  },
  {
    file: "Picker.tsx",
    snippet: "Create new page",
    why: "the palette's create row, a list item like the results above it",
  },
  {
    file: "SuggestPopups.tsx",
    snippet: '"hover:bg-(--color-outl-fg)/5"',
    why: "a row of the autocomplete popup, a menu item",
  },
];

/** Font sizes below the page-title range: what chrome reaches for. */
const RAW_SIZE = /(?<![\w:-])text-(?:sm|xs|\[(?:\d+(?:\.\d+)?)px\])(?![\w-])/g;

function rawSizeLines(file: string): string[] {
  const text = readFileSync(join(componentsDir, file), "utf8");
  return text.split("\n").filter((line) => {
    const hits = [...line.matchAll(RAW_SIZE)].filter((m) => {
      const px = /\[(\d+(?:\.\d+)?)px\]/.exec(m[0]);
      return px === null || Number(px[1]) < 15;
    });
    return hits.length > 0;
  });
}

function hoverBgLines(file: string): string[] {
  const lines = readFileSync(join(componentsDir, file), "utf8").split("\n");
  return lines.filter((line, i) => {
    if (!/(?<![\w-])hover:bg-/.test(line)) return false;
    // The create row's label sits a few lines below its class string.
    const window = lines.slice(i, i + 4).join("\n");
    return !HOVER_EXCEPTIONS.some(
      (e) => e.file === file && window.includes(e.snippet),
    );
  });
}

describe("chrome type scale", () => {
  it("declares the three macOS sizes as @theme tokens", () => {
    const theme = /@theme\s*{([\s\S]*?)\n}/.exec(stylesheet)?.[1] ?? "";
    expect(theme).toMatch(/--text-chrome:\s*13px;/);
    expect(theme).toMatch(/--text-chrome-secondary:\s*11px;/);
    expect(theme).toMatch(/--text-chrome-tertiary:\s*10px;/);
  });

  it("leaves no raw chrome size outside the named exceptions", () => {
    const offenders = chromeFiles().flatMap((file) =>
      rawSizeLines(file)
        .filter(
          (line) =>
            !SIZE_EXCEPTIONS.some(
              (e) => e.file === file && line.includes(e.snippet),
            ),
        )
        .map((line) => `${file}: ${line.trim()}`),
    );
    expect(offenders).toEqual([]);
  });

  it("every exception still names a line that exists", () => {
    for (const e of [...SIZE_EXCEPTIONS, ...HOVER_EXCEPTIONS]) {
      const text = readFileSync(join(componentsDir, e.file), "utf8");
      expect(text, `${e.file}: ${e.why}`).toContain(e.snippet);
    }
  });
});

describe("hover on chrome controls", () => {
  it("paints no background on a hovered button", () => {
    const offenders = chromeFiles().flatMap((file) =>
      hoverBgLines(file).map((line) => `${file}: ${line.trim()}`),
    );
    expect(offenders).toEqual([]);
  });
});

describe("selected state", () => {
  it("is the theme accent and nothing else", () => {
    // One token, one meaning on every webview (invariant 13): the theme
    // decides what selected looks like, never the OS accent some
    // webviews expose and others do not.
    const theme = /@theme\s*{([\s\S]*?)\n}/.exec(stylesheet)?.[1] ?? "";
    expect(theme).toMatch(/--color-selected:\s*var\(--color-outl-accent\);/);
    expect(theme).toMatch(/--color-selected-fg:\s*var\(--color-outl-accent-fg\);/);
    expect(stylesheet).not.toMatch(/:\s*AccentColor/);
  });

  it("chrome paints selection with the selected token, not a raw accent wash", () => {
    const offenders = chromeFiles().flatMap((file) =>
      readFileSync(join(componentsDir, file), "utf8")
        .split("\n")
        .filter((line) => /bg-\(--color-outl-accent\)\/(?:15|\[0\.15\])/.test(line))
        .map((line) => `${file}: ${line.trim()}`),
    );
    expect(offenders).toEqual([]);
  });
});

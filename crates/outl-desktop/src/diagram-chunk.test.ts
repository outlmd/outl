import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, readdirSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";

import { beforeAll, describe, expect, it } from "vitest";

const PELE_MARKER = "No diagram type detected for the given text.";
/** The `data-graph` value `graph/GraphCanvas.tsx` renders. */
const GRAPH_MARKER = "outl-graph-canvas";

interface Build {
  entryName: string;
  entry: string;
  assets: string[];
  read(name: string): string;
}

/** One `vite build` shared by every check: it is the slow part. */
function build(): Build {
  const out = mkdtempSync(join(tmpdir(), "outl-desktop-chunks-"));
  const require = createRequire(join(process.cwd(), "package.json"));
  const vite = join(dirname(require.resolve("vite/package.json")), "bin/vite.js");
  execFileSync(process.execPath, [vite, "build", "--outDir", out, "--emptyOutDir"], {
    cwd: process.cwd(),
    timeout: 180_000,
    env: process.env,
    stdio: "pipe",
  });
  const html = readFileSync(join(out, "index.html"), "utf8");
  const entryHref = html.match(/<script type="module"[^>]*src="([^"]+)"/)?.[1];
  expect(entryHref, html).toBeTruthy();
  const entryName = entryHref!.replace(/^\//, "").replace(/^assets\//, "");
  const read = (name: string) => readFileSync(join(out, "assets", name), "utf8");
  return { entryName, entry: read(entryName), assets: readdirSync(join(out, "assets")), read };
}

/** The non-entry JS chunk holding `marker`, if any. */
function chunkWith(b: Build, marker: string): string | undefined {
  return b.assets.find((name) => {
    if (name === b.entryName || !name.endsWith(".js")) return false;
    return b.read(name).includes(marker);
  });
}

describe("desktop bundle", () => {
  let b: Build;
  beforeAll(() => {
    b = build();
  }, 180_000);

  it("keeps pele out of the main entry chunk", () => {
    expect(b.entry).not.toContain(PELE_MARKER);
    expect(chunkWith(b, PELE_MARKER), b.assets.join("\n")).toBeTruthy();
  });

  it("keeps the graph canvas out of the main entry chunk", () => {
    expect(b.entry).not.toContain(GRAPH_MARKER);
    expect(chunkWith(b, GRAPH_MARKER), b.assets.join("\n")).toBeTruthy();
  });

  it("emits the layout worker as its own asset, with d3-force in it and not in the entry", () => {
    const worker = b.assets.find((name) => /^layout\.worker-.*\.js$/.test(name));
    expect(worker, b.assets.join("\n")).toBeTruthy();
    // d3-force's own error text, so this survives minification.
    expect(b.read(worker!)).toContain("node not found");
    expect(b.entry).not.toContain("node not found");
  });
});

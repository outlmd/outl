import { describe, expect, it } from "vitest";

import type { GraphNode, PageGraph } from "@outl/shared/api/graph";

import {
  drawScene,
  LABEL_CAP,
  nodeColorKey,
  nodeRadius,
  pickLabels,
  type GraphColors,
  type Scene,
} from "./draw";

const colors: GraphColors = {
  bg_elev: "bg",
  fg: "fg",
  fg_dim: "dim",
  fg_dimmer: "dimmer",
  accent: "accent",
  graph_page_fg: "page",
  graph_journal_fg: "journal",
  graph_tag_fg: "tag",
};

/** A canvas context that records what was asked of it. */
function fakeCtx() {
  const calls: string[] = [];
  const fillTexts: { text: string; style: string }[] = [];
  const ctx = {
    fillStyle: "",
    strokeStyle: "",
    globalAlpha: 1,
    lineWidth: 1,
    font: "",
    textAlign: "start",
    textBaseline: "alphabetic",
    setTransform: () => calls.push("setTransform"),
    fillRect: () => calls.push("fillRect"),
    beginPath: () => calls.push("beginPath"),
    moveTo: () => {},
    lineTo: () => {},
    arc: () => {},
    stroke: () => calls.push("stroke"),
    fill: () => calls.push("fill"),
    setLineDash: () => {},
    measureText: (t: string) => ({ width: t.length * 6 }),
    fillText(text: string) {
      fillTexts.push({ text, style: ctx.fillStyle });
    },
  };
  return {
    ctx: ctx as unknown as CanvasRenderingContext2D,
    count: (name: string) => calls.filter((c) => c === name).length,
    fillTexts,
  };
}

function node(slug: string, over: Partial<GraphNode> = {}): GraphNode {
  return { slug, title: slug.toUpperCase(), kind: "page", tag: false, degree: 1, ...over };
}

/** `n` nodes in a star around node 0, half the spokes tag-only, laid out
 *  inside a 800×600 canvas at zoom 1. */
function star(n: number): { graph: PageGraph; xy: Float32Array } {
  const nodes = [node("hub", { degree: n - 1 })];
  const edges = [];
  const xy = new Float32Array(n * 2);
  xy[0] = 400;
  xy[1] = 300;
  for (let i = 1; i < n; i++) {
    nodes.push(node(`n${i}`));
    edges.push({ source: i, target: 0, weight: 1, tag_only: i % 2 === 0 });
    xy[2 * i] = 20 + ((i * 37) % 760);
    xy[2 * i + 1] = 20 + ((i * 53) % 560);
  }
  return { graph: { nodes, edges }, xy };
}

function scene(graph: PageGraph, xy: Float32Array, over: Partial<Scene> = {}): Scene {
  return {
    graph,
    xy,
    radii: Float32Array.from(graph.nodes, (n) => nodeRadius(n.degree)),
    view: { x: 0, y: 0, k: 1 },
    width: 800,
    height: 600,
    dpr: 2,
    mode: "global",
    focus: null,
    selected: null,
    hovered: null,
    lit: null,
    pinned: new Set(),
    colors,
    font: "sans-serif",
    ...over,
  };
}

describe("drawScene", () => {
  it("strokes edges once per style, whatever the edge count", () => {
    for (const n of [3, 50, 2_000]) {
      const { graph, xy } = star(n);
      const f = fakeCtx();
      const stats = drawScene(f.ctx, scene(graph, xy));
      expect(stats.edgeStrokes).toBeLessThanOrEqual(2);
      expect(f.count("stroke")).toBe(stats.edgeStrokes);
      // Nodes are filled per colour bucket, not per node.
      expect(f.count("fill")).toBeLessThanOrEqual(8);
    }
  });

  it("hover splits edges into lit and dim, still a bounded number of strokes", () => {
    const { graph, xy } = star(500);
    const f = fakeCtx();
    const lit = new Set([0, 1, 2, 3]);
    const stats = drawScene(f.ctx, scene(graph, xy, { hovered: 0, lit, selected: 3, focus: 1 }));
    expect(stats.edgeStrokes).toBeLessThanOrEqual(4);
    // Edge strokes + focus ring + selection ring, nothing per node.
    expect(f.count("stroke")).toBeLessThanOrEqual(4 + 3);
  });

  it("paints the background first", () => {
    const { graph, xy } = star(3);
    const f = fakeCtx();
    drawScene(f.ctx, scene(graph, xy));
    expect(f.count("fillRect")).toBe(1);
  });
});

describe("labels", () => {
  it("global mode caps the labels and prefers high degree", () => {
    const n = 1_000;
    const nodes = Array.from({ length: n }, (_, i) => node(`p${i}`, { degree: 400 }));
    const xy = new Float32Array(n * 2);
    for (let i = 0; i < n; i++) {
      xy[2 * i] = (i % 40) * 20;
      xy[2 * i + 1] = Math.floor(i / 40) * 20;
    }
    const s = scene({ nodes, edges: [] }, xy);
    expect(pickLabels(s).length).toBe(LABEL_CAP);
    const f = fakeCtx();
    expect(drawScene(f.ctx, s).labels).toBe(LABEL_CAP);
  });

  it("global mode hides small nodes when zoomed out but keeps the hovered one", () => {
    const { graph, xy } = star(30);
    const s = scene(graph, xy, { view: { x: 0, y: 0, k: 0.5 }, hovered: 5 });
    const picked = pickLabels(s);
    expect(picked).toContain(5);
    expect(picked).toContain(0);
    expect(picked).not.toContain(7);
  });

  it("global mode skips labels outside the viewport", () => {
    const { graph, xy } = star(3);
    xy[0] = 5_000;
    const picked = pickLabels(scene(graph, xy, { view: { x: 0, y: 0, k: 4 } }));
    expect(picked).not.toContain(0);
  });

  it("local mode labels a small neighbourhood whole, even its small nodes", () => {
    const { graph, xy } = star(30);
    const s = scene(graph, xy, { mode: "local", view: { x: 0, y: 0, k: 0.5 } });
    expect(pickLabels(s).length).toBe(30);
  });

  it("local mode keeps the same budget: depth 3 can be most of the workspace", () => {
    const { graph, xy } = star(3_000);
    const s = scene(graph, xy, { mode: "local", focus: 7, view: { x: 0, y: 0, k: 0.2 } });
    const picked = pickLabels(s);
    expect(picked.length).toBe(LABEL_CAP);
    expect(picked[0]).toBe(7);
    // The hub outranks the spokes.
    expect(picked).toContain(0);
    const f = fakeCtx();
    expect(drawScene(f.ctx, s).labels).toBe(LABEL_CAP);
    expect(f.fillTexts).toHaveLength(LABEL_CAP);
  });

  for (const mode of ["global", "local"] as const) {
    it(`${mode} mode caps a hovered hub's neighbours too, and labels the hub first`, () => {
      // Dragging a hub keeps it hovered, so this is every frame of a drag.
      const { graph, xy } = star(900);
      graph.nodes[42] = { ...graph.nodes[42]!, degree: 50 };
      const lit = new Set(graph.nodes.map((_, i) => i));
      const s = scene(graph, xy, { mode, hovered: 0, selected: 5, lit });
      const picked = pickLabels(s);
      expect(picked.length).toBe(LABEL_CAP);
      expect(picked.slice(0, 2)).toEqual([0, 5]);
      // Lit neighbours are ranked by degree before the cap cuts them.
      expect(picked[2]).toBe(42);
    });
  }

  it("dims labels outside the lit set", () => {
    const { graph, xy } = star(4);
    const f = fakeCtx();
    drawScene(f.ctx, scene(graph, xy, { mode: "local", hovered: 1, lit: new Set([0, 1]) }));
    const hub = f.fillTexts.find((t) => t.text === "HUB");
    const other = f.fillTexts.find((t) => t.text === "N2");
    expect(hub?.style).toBe("fg");
    expect(other?.style).toBe("dim");
  });
});

describe("node colour", () => {
  it("orphans are grey, then journal, tag and page by kind", () => {
    expect(nodeColorKey(node("a", { degree: 0, kind: "journal" }))).toBe("orphan");
    expect(nodeColorKey(node("a", { kind: "journal" }))).toBe("journal");
    expect(nodeColorKey(node("a", { tag: true }))).toBe("tag");
    expect(nodeColorKey(node("a"))).toBe("page");
  });

  it("radius grows with the square root of degree", () => {
    expect(nodeRadius(16) - nodeRadius(0)).toBeCloseTo(4 * (nodeRadius(1) - nodeRadius(0)));
  });
});

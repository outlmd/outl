/**
 * Paint one frame of the graph. Pure: everything it needs is in `Scene`,
 * and it touches nothing but the context it is handed.
 *
 * Cost is bounded by state changes, not by size: edges are one path and
 * one `stroke()` per style, nodes one path and one `fill()` per colour.
 * A 3k-node graph is a handful of draw calls plus the arcs themselves.
 *
 * Every colour is a palette token read through `lib/palette-vars.ts`, and
 * every transparency is `globalAlpha` (invariant 13: no colour literal
 * lives in this directory, and a test greps for one).
 */

import type { GraphNode, PageGraph } from "@outl/shared/api/graph";

import { label } from "./filter";
import { worldToScreen, type View } from "./interaction";

/** The palette fields the canvas paints with. */
export const GRAPH_COLOR_FIELDS = [
  "bg_elev",
  "fg",
  "fg_dim",
  "fg_dimmer",
  "accent",
  "graph_page_fg",
  "graph_journal_fg",
  "graph_tag_fg",
] as const;

export type GraphColors = Record<(typeof GRAPH_COLOR_FIELDS)[number], string>;

export interface Scene {
  graph: PageGraph;
  /** Flat `[x, y]` per node, world coordinates. */
  xy: Float32Array;
  radii: Float32Array;
  view: View;
  /** CSS px. */
  width: number;
  height: number;
  dpr: number;
  mode: "global" | "local";
  /** The page the local graph is about: ringed and always labelled. */
  focus: number | null;
  selected: number | null;
  hovered: number | null;
  /** Nodes kept bright while something is hovered or selected (it and
   *  its neighbours); `null` dims nothing. */
  lit: Set<number> | null;
  pinned: Set<number>;
  colors: GraphColors;
  /** CSS font family for labels. */
  font: string;
}

export interface DrawStats {
  edgeStrokes: number;
  labels: number;
}

/** Most labels one frame draws, in either mode. `fillText` is the one
 *  per-node call in a frame, and a local graph at depth 3 can be most of
 *  the workspace, so the cap is what keeps a drag smooth. */
export const LABEL_CAP = 200;
/** In global mode a node earns a label once it is this big on screen:
 *  radius grows with degree, so zoom and importance trade off. */
const LABEL_MIN_SCREEN_RADIUS = 5;
const LABEL_PX = 12;
const LABEL_MAX_CHARS = 32;
const EDGE_ALPHA = 0.35;
const EDGE_DIM_ALPHA = 0.08;
const EDGE_LIT_ALPHA = 0.8;
const NODE_DIM_ALPHA = 0.18;
const LABEL_DIM_ALPHA = 0.35;

/** Circle radius in world units: area tracks degree. */
export function nodeRadius(degree: number): number {
  return 3 + 1.6 * Math.sqrt(Math.max(0, degree));
}

export type NodeColorKey = "orphan" | "journal" | "tag" | "page";
const COLOR_KEYS: readonly NodeColorKey[] = ["orphan", "journal", "tag", "page"];

/** A page nothing links to and that links nowhere is grey whatever its
 *  kind, the way an unconnected leaf reads in the reference picture. */
export function nodeColorKey(n: GraphNode): NodeColorKey {
  if (n.degree === 0) return "orphan";
  if (n.kind === "journal") return "journal";
  if (n.tag) return "tag";
  return "page";
}

/** The token for a bucket. A theme older than the `graph_*` fields
 *  leaves them unset; fall back to a token that already means "a
 *  secondary thing" rather than paint nothing. */
function nodeColor(key: NodeColorKey, c: GraphColors): string {
  switch (key) {
    case "orphan":
      return c.fg_dimmer;
    case "journal":
      return c.graph_journal_fg || c.fg_dim;
    case "tag":
      return c.graph_tag_fg || c.accent;
    case "page":
      return c.graph_page_fg || c.fg;
  }
}

function onScreen(s: Scene, i: number, margin: number): boolean {
  const [sx, sy] = worldToScreen(s.view, s.xy[2 * i]!, s.xy[2 * i + 1]!);
  return sx >= -margin && sy >= -margin && sx <= s.width + margin && sy <= s.height + margin;
}

/** Which nodes get a label this frame, at most `LABEL_CAP`, in order:
 *  the hovered, selected and focus nodes; then the lit neighbourhood,
 *  most connected first; then the rest of what is on screen, most
 *  connected first. Global mode also skips a node too small on screen to
 *  read; local mode does not, so a small neighbourhood is labelled whole. */
export function pickLabels(s: Scene): number[] {
  const n = s.graph.nodes.length;
  const margin = 80;
  const visible = (i: number) => i < n && onScreen(s, i, margin);
  const byDegree = (a: number, b: number) => s.graph.nodes[b]!.degree - s.graph.nodes[a]!.degree;
  const picked: number[] = [];
  const taken = new Set<number>();
  const take = (list: Iterable<number>) => {
    for (const i of list) {
      if (picked.length >= LABEL_CAP) return;
      if (taken.has(i)) continue;
      taken.add(i);
      picked.push(i);
    }
  };
  const always = [s.hovered, s.selected, s.focus].filter((i): i is number => i !== null && visible(i));
  take(always);
  take([...(s.lit ?? [])].filter((i) => !taken.has(i) && visible(i)).sort(byDegree));
  if (picked.length >= LABEL_CAP) return picked;
  const rest: number[] = [];
  for (let i = 0; i < n; i++) {
    if (taken.has(i)) continue;
    if (s.mode === "global" && s.radii[i]! * s.view.k < LABEL_MIN_SCREEN_RADIUS) continue;
    if (onScreen(s, i, margin)) rest.push(i);
  }
  take(rest.sort(byDegree));
  return picked;
}

function drawEdges(ctx: CanvasRenderingContext2D, s: Scene): number {
  const { edges } = s.graph;
  const c = s.hovered ?? s.selected;
  const k = s.view.k;
  let strokes = 0;
  // Style = tag-only × touches the hovered/selected node.
  for (const tagOnly of [false, true]) {
    for (const active of [false, true]) {
      if (active && c === null) continue;
      let any = false;
      ctx.beginPath();
      for (const e of edges) {
        if (e.tag_only !== tagOnly) continue;
        const touches = e.source === c || e.target === c;
        if (touches !== active) continue;
        ctx.moveTo(s.xy[2 * e.source]!, s.xy[2 * e.source + 1]!);
        ctx.lineTo(s.xy[2 * e.target]!, s.xy[2 * e.target + 1]!);
        any = true;
      }
      if (!any) continue;
      ctx.strokeStyle = active ? s.colors.accent : s.colors.fg_dimmer;
      ctx.globalAlpha = active ? EDGE_LIT_ALPHA : c === null ? EDGE_ALPHA : EDGE_DIM_ALPHA;
      ctx.lineWidth = (active ? 1.5 : 1) / k;
      ctx.setLineDash(tagOnly ? [4 / k, 3 / k] : []);
      ctx.stroke();
      strokes += 1;
    }
  }
  ctx.setLineDash([]);
  return strokes;
}

function drawNodes(ctx: CanvasRenderingContext2D, s: Scene) {
  const buckets = new Map<string, number[]>();
  s.graph.nodes.forEach((n, i) => {
    const dim = s.lit !== null && !s.lit.has(i);
    const key = `${dim ? "d" : "l"}:${nodeColorKey(n)}`;
    const list = buckets.get(key);
    if (list) list.push(i);
    else buckets.set(key, [i]);
  });
  // Dim first so lit nodes paint on top.
  for (const dim of [true, false]) {
    for (const color of COLOR_KEYS) {
      const list = buckets.get(`${dim ? "d" : "l"}:${color}`);
      if (!list) continue;
      ctx.beginPath();
      for (const i of list) {
        const x = s.xy[2 * i]!;
        const y = s.xy[2 * i + 1]!;
        const r = s.radii[i]!;
        ctx.moveTo(x + r, y);
        ctx.arc(x, y, r, 0, Math.PI * 2);
      }
      ctx.fillStyle = nodeColor(color, s.colors);
      ctx.globalAlpha = dim ? NODE_DIM_ALPHA : 1;
      ctx.fill();
    }
  }
}

function ring(
  ctx: CanvasRenderingContext2D,
  s: Scene,
  nodes: Iterable<number>,
  color: string,
  widthPx: number,
) {
  const k = s.view.k;
  let any = false;
  ctx.beginPath();
  for (const i of nodes) {
    if (i >= s.graph.nodes.length) continue;
    const x = s.xy[2 * i]!;
    const y = s.xy[2 * i + 1]!;
    const r = s.radii[i]! + (widthPx + 2) / k;
    ctx.moveTo(x + r, y);
    ctx.arc(x, y, r, 0, Math.PI * 2);
    any = true;
  }
  if (!any) return;
  ctx.strokeStyle = color;
  ctx.globalAlpha = 1;
  ctx.lineWidth = widthPx / k;
  ctx.stroke();
}

function shorten(title: string): string {
  return title.length > LABEL_MAX_CHARS ? `${title.slice(0, LABEL_MAX_CHARS - 1)}…` : title;
}

function drawLabels(ctx: CanvasRenderingContext2D, s: Scene): number {
  const picked = pickLabels(s);
  ctx.setTransform(s.dpr, 0, 0, s.dpr, 0, 0);
  ctx.font = `${LABEL_PX}px ${s.font}`;
  ctx.textAlign = "center";
  ctx.textBaseline = "top";
  const strong = (i: number) =>
    i === s.hovered || i === s.selected || i === s.focus || (s.lit?.has(i) ?? false);
  // Two passes so the fill style changes twice, not once per label.
  for (const bright of [false, true]) {
    ctx.fillStyle = bright ? s.colors.fg : s.colors.fg_dim;
    ctx.globalAlpha = !bright && s.lit !== null ? LABEL_DIM_ALPHA : 1;
    for (const i of picked) {
      if (strong(i) !== bright) continue;
      const [sx, sy] = worldToScreen(s.view, s.xy[2 * i]!, s.xy[2 * i + 1]!);
      ctx.fillText(shorten(label(s.graph.nodes[i]!)), sx, sy + s.radii[i]! * s.view.k + 3);
    }
  }
  return picked.length;
}

export function drawScene(ctx: CanvasRenderingContext2D, s: Scene): DrawStats {
  const { dpr, view } = s;
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.globalAlpha = 1;
  ctx.fillStyle = s.colors.bg_elev;
  ctx.fillRect(0, 0, s.width, s.height);

  ctx.setTransform(dpr * view.k, 0, 0, dpr * view.k, dpr * view.x, dpr * view.y);
  const edgeStrokes = drawEdges(ctx, s);
  drawNodes(ctx, s);
  ring(ctx, s, s.pinned, s.colors.fg_dim, 1);
  if (s.selected !== null) ring(ctx, s, [s.selected], s.colors.accent, 1.5);
  if (s.focus !== null) ring(ctx, s, [s.focus], s.colors.accent, 2.5);

  const labels = drawLabels(ctx, s);
  ctx.globalAlpha = 1;
  return { edgeStrokes, labels };
}

/**
 * The interactive graph: a `<canvas>`, the physics worker behind it, and
 * the glue between pointer events, the layout and the painter.
 *
 * Loaded lazily (`lazy(() => import("../graph/GraphCanvas"))`), so d3 and
 * this file cost nothing until the graph is opened. Visualization only:
 * the only ways out are `onSelect` and `onOpen`, and nothing here writes.
 *
 * The frame loop is demand-driven. A worker batch, a pan or zoom, a hover
 * change, a drag or a theme change asks for one animation frame; when the
 * layout settles and the pointer rests, nothing is scheduled at all.
 */

import { createEffect, createMemo, createSignal, on, onCleanup, onMount, Show } from "solid-js";
import { quadtree, type Quadtree } from "d3-quadtree";

import type { PageGraph } from "@outl/shared/api/graph";

import { onPaletteChange, readPaletteVars } from "../lib/palette-vars";
import { recallPositions, rememberPositions } from "./cache";
import { drawScene, GRAPH_COLOR_FIELDS, nodeRadius, type GraphColors } from "./draw";
import {
  applyDragOverride,
  centerOn,
  createInteraction,
  fitView,
  screenToWorld,
  type PointerInput,
} from "./interaction";
import type { LayoutInit, LayoutOutMessage } from "./layout";

export interface GraphCanvasProps {
  graph: PageGraph;
  mode: "global" | "local";
  focusSlug?: string;
  selected?: number | null;
  onSelect(i: number | null): void;
  onOpen(i: number): void;
  centerOn?: number | null;
}

/** Hit slop around a node, in screen px. */
const HIT_SLOP_PX = 4;

/** Derived once per graph: what the painter and the tooltip read. */
interface Topology {
  radii: Float32Array;
  neighbours: number[][];
  linksTo: Uint32Array;
  linkedFrom: Uint32Array;
  maxRadius: number;
}

function topology(g: PageGraph): Topology {
  const n = g.nodes.length;
  const radii = Float32Array.from(g.nodes, (node) => nodeRadius(node.degree));
  const neighbours: number[][] = Array.from({ length: n }, () => []);
  const linksTo = new Uint32Array(n);
  const linkedFrom = new Uint32Array(n);
  for (const e of g.edges) {
    if (e.source >= n || e.target >= n) continue;
    neighbours[e.source]!.push(e.target);
    neighbours[e.target]!.push(e.source);
    linksTo[e.source]! += 1;
    linkedFrom[e.target]! += 1;
  }
  return { radii, neighbours, linksTo, linkedFrom, maxRadius: Math.max(0, ...radii) };
}

function initMessage(g: PageGraph, radii: Float32Array, seed: Float32Array | null): LayoutInit {
  const links = new Uint32Array(g.edges.length * 3);
  g.edges.forEach((e, k) => {
    links[3 * k] = e.source;
    links[3 * k + 1] = e.target;
    links[3 * k + 2] = e.weight;
  });
  const reducedMotion =
    typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;
  return { type: "init", radii: radii.slice(), links, seed, reducedMotion };
}

function createLayoutWorker(): Worker | null {
  if (typeof Worker === "undefined") return null;
  return new Worker(new URL("./layout.worker.ts", import.meta.url), { type: "module" });
}

export default function GraphCanvas(props: GraphCanvasProps) {
  let canvas!: HTMLCanvasElement;
  let wrap!: HTMLDivElement;
  let worker: Worker | null = null;
  let xy: Float32Array = new Float32Array(0);
  let tree: Quadtree<number> | null = null;
  let colors = readPaletteVars(GRAPH_COLOR_FIELDS) as GraphColors;
  /** Read once at mount: a style query per frame is a forced recalc. */
  let font = "sans-serif";
  let size = { width: 0, height: 0 };
  let dpr = 1;
  let raf = 0;
  /** Keep the whole graph framed until the user takes the view over. */
  let autoFit = true;
  let scope = "";
  let slugs: string[] = [];
  let pointer: PointerInput = { x: 0, y: 0, shift: false };
  const [tip, setTip] = createSignal<{ i: number; x: number; y: number } | null>(null);
  const [cursor, setCursor] = createSignal("default");

  const topo = createMemo(() => topology(props.graph));
  const focusIndex = createMemo(() => {
    const slug = props.focusSlug;
    if (!slug) return null;
    const i = props.graph.nodes.findIndex((n) => n.slug === slug);
    return i < 0 ? null : i;
  });

  function hit(sx: number, sy: number): number | null {
    const n = props.graph.nodes.length;
    if (n === 0 || xy.length < 2 * n) return null;
    if (!tree) {
      const snap = xy;
      tree = quadtree<number>()
        .x((i) => snap[2 * i]!)
        .y((i) => snap[2 * i + 1]!)
        .addAll(Array.from({ length: n }, (_, i) => i));
    }
    const [wx, wy] = screenToWorld(ix.view, sx, sy);
    const slop = HIT_SLOP_PX / ix.view.k;
    const i = tree.find(wx, wy, topo().maxRadius + slop);
    if (i === undefined) return null;
    const d = Math.hypot(xy[2 * i]! - wx, xy[2 * i + 1]! - wy);
    return d <= topo().radii[i]! + slop ? i : null;
  }

  const ix = createInteraction({
    hit,
    send: (msg) => worker?.postMessage(msg),
    select: (i) => props.onSelect(i),
    selected: () => props.selected ?? null,
    open: (i) => props.onOpen(i),
    hover: (i) => {
      setTip(i === null ? null : { i, ...pointer });
      setCursor(i === null ? "default" : "pointer");
    },
    redraw: schedule,
    size: () => size,
    fit: () => fitView(xy, size.width, size.height),
    now: () => performance.now(),
  });

  function schedule() {
    if (raf !== 0 || typeof requestAnimationFrame !== "function") return;
    raf = requestAnimationFrame(paint);
  }

  function paint() {
    raf = 0;
    const ctx = canvas.getContext("2d");
    if (!ctx || size.width === 0 || xy.length < 2 * props.graph.nodes.length) return;
    if (ix.drag) {
      applyDragOverride(xy, ix.drag);
      tree = null;
    }
    const centre = ix.hovered ?? props.selected ?? null;
    const lit = centre === null ? null : new Set([centre, ...(topo().neighbours[centre] ?? [])]);
    drawScene(ctx, {
      graph: props.graph,
      xy,
      radii: topo().radii,
      view: ix.view,
      width: size.width,
      height: size.height,
      dpr,
      mode: props.mode,
      focus: focusIndex(),
      selected: props.selected ?? null,
      hovered: ix.hovered,
      lit,
      pinned: ix.pinned,
      colors,
      font,
    });
  }

  function remember() {
    if (scope && slugs.length > 0 && xy.length === 2 * slugs.length) {
      rememberPositions(scope, slugs, xy);
    }
  }

  function onBatch(msg: LayoutOutMessage) {
    if (msg.xy.length !== 2 * props.graph.nodes.length) return;
    xy = msg.xy;
    applyDragOverride(xy, ix.drag);
    tree = null;
    if (autoFit) ix.view = fitView(xy, size.width, size.height);
    if (msg.settled) {
      autoFit = false;
      remember();
    }
    schedule();
  }

  function start(g: PageGraph) {
    remember();
    scope = props.mode === "local" ? `local:${props.focusSlug ?? ""}` : "global";
    slugs = g.nodes.map((n) => n.slug);
    const seed = recallPositions(scope, slugs);
    xy = seed ? Float32Array.from(seed, (v) => (Number.isFinite(v) ? v : 0)) : new Float32Array(0);
    tree = null;
    ix.pinned.clear();
    ix.drag = null;
    autoFit = true;
    if (seed) ix.view = fitView(seed, size.width, size.height);
    if (!worker) {
      worker = createLayoutWorker();
      worker?.addEventListener("message", (e: MessageEvent<LayoutOutMessage>) => onBatch(e.data));
    }
    const init = initMessage(g, topo().radii, seed);
    const transfer: Transferable[] = [init.links.buffer, init.radii.buffer];
    if (init.seed) transfer.push(init.seed.buffer);
    worker?.postMessage(init, transfer);
    schedule();
  }

  function resize() {
    const width = wrap.clientWidth;
    const height = wrap.clientHeight;
    dpr = typeof devicePixelRatio === "number" && devicePixelRatio > 0 ? devicePixelRatio : 1;
    size = { width, height };
    canvas.width = Math.max(1, Math.round(width * dpr));
    canvas.height = Math.max(1, Math.round(height * dpr));
    if (autoFit && xy.length > 0) ix.view = fitView(xy, width, height);
    schedule();
  }

  function local(e: PointerEvent | WheelEvent): PointerInput {
    const r = canvas.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top, shift: e.shiftKey };
  }

  function onWheel(e: WheelEvent) {
    e.preventDefault();
    autoFit = false;
    ix.wheel(local(e), e);
  }

  onMount(() => {
    font = getComputedStyle(canvas).fontFamily || font;
    resize();
    const ro = typeof ResizeObserver === "function" ? new ResizeObserver(resize) : null;
    ro?.observe(wrap);
    canvas.addEventListener("wheel", onWheel, { passive: false });
    const stopTheme = onPaletteChange(() => {
      colors = readPaletteVars(GRAPH_COLOR_FIELDS) as GraphColors;
      schedule();
    });
    onCleanup(() => {
      ro?.disconnect();
      canvas.removeEventListener("wheel", onWheel);
      stopTheme();
    });
  });

  createEffect(on(() => props.graph, start));

  createEffect(
    on(
      () => props.centerOn,
      (i) => {
        if (i === null || i === undefined || 2 * i + 1 >= xy.length) return;
        autoFit = false;
        ix.view = centerOn(ix.view, xy[2 * i]!, xy[2 * i + 1]!, size.width, size.height);
        schedule();
      },
      { defer: true },
    ),
  );

  createEffect(on(() => props.selected, schedule, { defer: true }));

  onCleanup(() => {
    if (raf !== 0 && typeof cancelAnimationFrame === "function") cancelAnimationFrame(raf);
    remember();
    worker?.postMessage({ type: "stop" });
    worker?.terminate();
    worker = null;
  });

  const tipNode = () => {
    const t = tip();
    return t ? { ...t, node: props.graph.nodes[t.i] } : null;
  };

  return (
    <div ref={wrap} class="relative h-full w-full overflow-hidden">
      <canvas
        ref={canvas}
        data-graph="outl-graph-canvas"
        tabIndex={0}
        aria-label="Page graph"
        class="block h-full w-full touch-none outline-none"
        style={{ cursor: cursor() }}
        onPointerDown={(e) => {
          if (e.button !== 0) return;
          canvas.setPointerCapture?.(e.pointerId);
          canvas.focus();
          autoFit = false;
          setTip(null);
          setCursor("grabbing");
          ix.down(local(e));
        }}
        onPointerMove={(e) => {
          pointer = local(e);
          ix.move(pointer);
          const t = tip();
          if (t) setTip({ ...t, ...pointer });
        }}
        onPointerUp={(e) => {
          canvas.releasePointerCapture?.(e.pointerId);
          ix.up(local(e));
          setCursor(ix.hovered === null ? "default" : "pointer");
        }}
        onPointerCancel={() => {
          ix.cancel();
          setCursor("default");
        }}
        onPointerLeave={() => ix.leave()}
        onKeyDown={(e) => {
          if (e.metaKey || e.ctrlKey || e.altKey) return;
          if (!ix.key(e.key)) return;
          autoFit = false;
          e.preventDefault();
          e.stopPropagation();
        }}
      />
      <Show when={tipNode()}>
        {(t) => (
          <div
            class="pointer-events-none absolute z-10 max-w-64 rounded-pop border border-(--color-outl-border) bg-(--color-outl-bg) px-2 py-1 text-chrome-secondary text-(--color-outl-fg) shadow-pop"
            style={{ left: `${t().x + 12}px`, top: `${t().y + 12}px` }}
          >
            <div class="truncate font-medium">{t().node?.title || t().node?.slug}</div>
            <div class="text-(--color-outl-fg-dim)">
              Links to {topo().linksTo[t().i] ?? 0} · Linked from {topo().linkedFrom[t().i] ?? 0}
            </div>
          </div>
        )}
      </Show>
    </div>
  );
}

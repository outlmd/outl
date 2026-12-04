/**
 * The graph's physics, as a message-driven host with no DOM and no timer
 * of its own.
 *
 * `layout.worker.ts` wires it to `self.onmessage` and `setTimeout`; the
 * tests wire it to an array and a hand-cranked scheduler. Same code, so
 * what the tests pin is what runs off the main thread.
 *
 * d3's simulation owns an internal timer that starts the moment it is
 * built. It is stopped on construction and `restart()` is never called:
 * every tick happens here, one per scheduled frame, and when the
 * simulation cools below `alphaMin` with nothing held, nothing is
 * scheduled at all. An idle graph costs zero.
 */

import {
  forceCollide,
  forceLink,
  forceManyBody,
  forceSimulation,
  forceX,
  forceY,
  type Simulation,
  type SimulationLinkDatum,
  type SimulationNodeDatum,
} from "d3-force";

/** Start the layout. `links` is flat `[source, target, weight]` triples
 *  over node indices; `seed` is flat `[x, y]` pairs with `NaN` where a
 *  node has no remembered position. */
export interface LayoutInit {
  type: "init";
  radii: Float32Array;
  links: Uint32Array;
  seed: Float32Array | null;
  reducedMotion: boolean;
}

/** Everything the main thread can tell the layout. */
export type LayoutInMessage =
  | LayoutInit
  | { type: "drag-start"; i: number; x: number; y: number }
  | { type: "drag"; i: number; x: number; y: number }
  | { type: "drag-end"; i: number; pin: boolean }
  | { type: "unpin"; i: number }
  | { type: "stop" };

/** A position batch: flat `[x, y]` per node, in node order. `settled`
 *  is the last batch until something moves again. */
export interface LayoutOutMessage {
  type: "positions";
  xy: Float32Array;
  settled: boolean;
}

export interface LayoutHostDeps {
  post(msg: LayoutOutMessage, transfer: Transferable[]): void;
  /** Run `cb` on the next frame; returns a cancel. */
  schedule(cb: () => void): () => void;
}

interface Node extends SimulationNodeDatum {
  r: number;
}

interface Link extends SimulationLinkDatum<Node> {
  weight: number;
}

/** How hot a drag keeps the simulation: neighbours follow like springs. */
const DRAG_ALPHA_TARGET = 0.3;
/** Starting heat when every node had a remembered position. */
const SEEDED_ALPHA = 0.1;
/** Starting heat when only some did: enough to place the newcomers. */
const PARTLY_SEEDED_ALPHA = 0.3;
/** Room past the circle kept clear for the label drawn under it. */
const LABEL_SLACK = 8;
/** Rest length of a link, before the endpoints' radii. Generous on
 *  purpose: the graph reads as clusters with air between them. */
const LINK_DISTANCE = 60;
/** Hard stop for "run to convergence", whatever the decay says. */
const MAX_CONVERGE_TICKS = 1_000;

/** Link strength: d3's default (weaker into hubs, so a hub does not
 *  collapse its leaves onto itself), scaled up for links written in
 *  more than one block. */
function linkStrength(count: Uint32Array) {
  return (l: Link): number => {
    const s = (l.source as Node).index ?? 0;
    const t = (l.target as Node).index ?? 0;
    const base = 1 / Math.max(1, Math.min(count[s]!, count[t]!));
    const boost = 0.8 + 0.2 * Math.log2(1 + l.weight);
    return Math.min(1, base * boost);
  };
}

function buildSimulation(init: LayoutInit): {
  sim: Simulation<Node, Link>;
  nodes: Node[];
} {
  const n = init.radii.length;
  let seeded = 0;
  const nodes: Node[] = new Array(n);
  for (let i = 0; i < n; i++) {
    const node: Node = { index: i, r: init.radii[i]! };
    const x = init.seed?.[2 * i];
    const y = init.seed?.[2 * i + 1];
    if (x !== undefined && y !== undefined && Number.isFinite(x) && Number.isFinite(y)) {
      node.x = x;
      node.y = y;
      seeded += 1;
    }
    nodes[i] = node;
  }
  const links: Link[] = [];
  const count = new Uint32Array(n);
  for (let k = 0; k + 2 < init.links.length; k += 3) {
    const s = init.links[k]!;
    const t = init.links[k + 1]!;
    if (s >= n || t >= n || s === t) continue;
    links.push({ source: s, target: t, weight: init.links[k + 2]! });
    count[s]! += 1;
    count[t]! += 1;
  }
  const sim = forceSimulation<Node, Link>(nodes).stop();
  sim
    .force("charge", forceManyBody<Node>().strength(-140).theta(0.9).distanceMax(900))
    .force(
      "link",
      forceLink<Node, Link>(links)
        .distance((l) => LINK_DISTANCE + (l.source as Node).r + (l.target as Node).r)
        .strength(linkStrength(count)),
    )
    .force("collide", forceCollide<Node>((d) => d.r + LABEL_SLACK).strength(0.7))
    .force("x", forceX<Node>(0).strength(0.04))
    .force("y", forceY<Node>(0).strength(0.04));
  const alpha = n > 0 && seeded === n ? SEEDED_ALPHA : seeded > 0 ? PARTLY_SEEDED_ALPHA : 1;
  sim.alpha(alpha);
  return { sim, nodes };
}

/**
 * The layout loop behind the worker. `handle` takes one message; the
 * host posts position batches through `deps.post` and asks for frames
 * through `deps.schedule` only while there is motion to show.
 */
export function createLayoutHost(deps: LayoutHostDeps) {
  let sim: Simulation<Node, Link> | null = null;
  let nodes: Node[] = [];
  let reducedMotion = false;
  let cancel: (() => void) | null = null;
  let stopped = false;
  const held = new Set<number>();

  function snapshot(settled: boolean) {
    const xy = new Float32Array(nodes.length * 2);
    for (let i = 0; i < nodes.length; i++) {
      xy[2 * i] = nodes[i]!.x ?? 0;
      xy[2 * i + 1] = nodes[i]!.y ?? 0;
    }
    deps.post({ type: "positions", xy, settled }, [xy.buffer]);
  }

  function frame() {
    cancel = null;
    if (!sim || stopped) return;
    sim.tick();
    const settled = held.size === 0 && sim.alpha() < sim.alphaMin();
    snapshot(settled);
    if (!settled) cancel = deps.schedule(frame);
  }

  function run() {
    if (!sim || stopped || reducedMotion || cancel) return;
    cancel = deps.schedule(frame);
  }

  function converge() {
    if (!sim) return;
    const decay = 1 - sim.alphaDecay();
    const target = Math.max(sim.alphaTarget(), sim.alphaMin());
    const ticks = Math.ceil(Math.log(target / Math.max(sim.alpha(), target)) / Math.log(decay));
    sim.tick(Math.min(MAX_CONVERGE_TICKS, Math.max(0, ticks)));
    snapshot(true);
  }

  function node(i: number): Node | null {
    return nodes[i] ?? null;
  }

  function init(msg: LayoutInit) {
    cancel?.();
    cancel = null;
    held.clear();
    reducedMotion = msg.reducedMotion;
    ({ sim, nodes } = buildSimulation(msg));
    if (nodes.length === 0) {
      snapshot(true);
      return;
    }
    if (reducedMotion) converge();
    else run();
  }

  function dragStart(i: number, x: number, y: number) {
    const n = node(i);
    if (!n || !sim) return;
    n.fx = x;
    n.fy = y;
    held.add(i);
    if (reducedMotion) return;
    sim.alphaTarget(DRAG_ALPHA_TARGET);
    if (sim.alpha() < DRAG_ALPHA_TARGET) sim.alpha(DRAG_ALPHA_TARGET);
    run();
  }

  function dragEnd(i: number, pin: boolean) {
    const n = node(i);
    if (!n || !sim) return;
    held.delete(i);
    if (!pin) {
      n.fx = null;
      n.fy = null;
    }
    if (held.size === 0) sim.alphaTarget(0);
    if (reducedMotion) {
      // Nothing ticked during the drag, so the graph is still cold: warm
      // it enough for the neighbours to settle around the new spot.
      if (sim.alpha() < SEEDED_ALPHA) sim.alpha(SEEDED_ALPHA);
      converge();
    } else run();
  }

  function unpin(i: number) {
    const n = node(i);
    if (!n || !sim) return;
    n.fx = null;
    n.fy = null;
    if (sim.alpha() < SEEDED_ALPHA) sim.alpha(SEEDED_ALPHA);
    if (reducedMotion) converge();
    else run();
  }

  function handle(msg: LayoutInMessage) {
    if (stopped) return;
    switch (msg.type) {
      case "init":
        return init(msg);
      case "drag-start":
        return dragStart(msg.i, msg.x, msg.y);
      case "drag": {
        const n = node(msg.i);
        if (n) {
          n.fx = msg.x;
          n.fy = msg.y;
        }
        return;
      }
      case "drag-end":
        return dragEnd(msg.i, msg.pin);
      case "unpin":
        return unpin(msg.i);
      case "stop":
        stopped = true;
        cancel?.();
        cancel = null;
        sim?.stop();
        return;
    }
  }

  return {
    handle,
    /** Current heat, for tests. */
    alpha: (): number => sim?.alpha() ?? 0,
  };
}

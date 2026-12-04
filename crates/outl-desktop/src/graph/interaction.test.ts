import { describe, expect, it } from "vitest";

import {
  applyDragOverride,
  createInteraction,
  fitView,
  screenToWorld,
  wheelFactor,
  zoomAt,
  type InteractionSink,
  type View,
} from "./interaction";
import type { LayoutInMessage } from "./layout";

/** Node 0 sits under screen (100, 100), node 1 under (300, 100). */
function setup(opts: { pinned?: number[] } = {}) {
  let clock = 1_000;
  const sent: LayoutInMessage[] = [];
  const selects: (number | null)[] = [];
  const opens: number[] = [];
  const hovers: (number | null)[] = [];
  let selected: number | null = null;
  let redraws = 0;
  const sink: InteractionSink = {
    hit: (sx, sy) => {
      if (Math.hypot(sx - 100, sy - 100) <= 8) return 0;
      if (Math.hypot(sx - 300, sy - 100) <= 8) return 1;
      return null;
    },
    send: (m) => sent.push(m),
    select: (i) => {
      selected = i;
      selects.push(i);
    },
    selected: () => selected,
    open: (i) => opens.push(i),
    hover: (i) => hovers.push(i),
    redraw: () => {
      redraws += 1;
    },
    size: () => ({ width: 800, height: 600 }),
    fit: () => ({ x: 7, y: 7, k: 0.5 }),
    now: () => clock,
  };
  const ix = createInteraction(sink);
  for (const i of opts.pinned ?? []) ix.pinned.add(i);
  return {
    ix,
    sent,
    selects,
    opens,
    hovers,
    tick: (ms: number) => {
      clock += ms;
    },
    redraws: () => redraws,
  };
}

const at = (x: number, y: number, shift = false) => ({ x, y, shift });

describe("graph interaction: click vs drag", () => {
  it("a press that moves under 4px is a click: it selects and never drags", () => {
    const t = setup();
    t.ix.down(at(100, 100));
    t.ix.move(at(102, 101));
    t.ix.up(at(102, 101));
    expect(t.selects).toEqual([0]);
    expect(t.sent).toEqual([]);
    expect(t.opens).toEqual([]);
  });

  it("a press that moves past 4px is a drag: worker gets start/drag/end, nothing opens", () => {
    const t = setup();
    t.ix.down(at(100, 100));
    t.ix.move(at(110, 100));
    t.ix.move(at(130, 120));
    t.ix.up(at(130, 120));
    expect(t.sent.map((m) => m.type)).toEqual(["drag-start", "drag", "drag-end"]);
    expect(t.sent[0]).toMatchObject({ type: "drag-start", i: 0, x: 110, y: 100 });
    expect(t.sent[1]).toMatchObject({ type: "drag", i: 0, x: 130, y: 120 });
    expect(t.sent[2]).toEqual({ type: "drag-end", i: 0, pin: false });
    expect(t.opens).toEqual([]);
    expect(t.selects).toEqual([]);
  });

  it("a drag that comes back to its start is still a drag", () => {
    const t = setup();
    t.ix.down(at(100, 100));
    t.ix.move(at(120, 100));
    t.ix.move(at(100, 100));
    t.ix.up(at(100, 100));
    expect(t.selects).toEqual([]);
    expect(t.sent.at(-1)?.type).toBe("drag-end");
  });

  it("the dragged node follows the pointer on the main thread, in world space", () => {
    const t = setup();
    t.ix.view = { x: 50, y: 0, k: 2 };
    t.ix.down(at(100, 100));
    t.ix.move(at(140, 160));
    expect(t.ix.drag).toEqual({ i: 0, x: 45, y: 80 });
    const xy = new Float32Array([1, 1, 2, 2]);
    applyDragOverride(xy, t.ix.drag);
    expect(Array.from(xy)).toEqual([45, 80, 2, 2]);
    t.ix.up(at(140, 160));
    expect(t.ix.drag).toBeNull();
  });

  it("shift+drag pins on release, and a pinned node stays pinned when dragged again", () => {
    const t = setup();
    t.ix.down(at(100, 100, true));
    t.ix.move(at(120, 100, true));
    t.ix.up(at(120, 100, true));
    expect(t.sent.at(-1)).toEqual({ type: "drag-end", i: 0, pin: true });
    expect(t.ix.pinned.has(0)).toBe(true);

    t.ix.down(at(120, 100));
    t.ix.move(at(150, 100));
    t.ix.up(at(150, 100));
    expect(t.sent.at(-1)).toEqual({ type: "drag-end", i: 0, pin: true });
  });

  it("pointer cancel ends a drag without a click", () => {
    const t = setup();
    t.ix.down(at(100, 100));
    t.ix.move(at(120, 100));
    t.ix.cancel();
    expect(t.sent.at(-1)).toEqual({ type: "drag-end", i: 0, pin: false });
    expect(t.selects).toEqual([]);
  });
});

describe("graph interaction: double click and keys", () => {
  it("double click opens the node", () => {
    const t = setup();
    t.ix.down(at(100, 100));
    t.ix.up(at(100, 100));
    t.tick(200);
    t.ix.down(at(101, 100));
    t.ix.up(at(101, 100));
    expect(t.opens).toEqual([0]);
  });

  it("two clicks far apart in time do not open", () => {
    const t = setup();
    t.ix.down(at(100, 100));
    t.ix.up(at(100, 100));
    t.tick(900);
    t.ix.down(at(100, 100));
    t.ix.up(at(100, 100));
    expect(t.opens).toEqual([]);
  });

  it("double click on a pinned node only unpins", () => {
    const t = setup({ pinned: [0] });
    t.ix.down(at(100, 100));
    t.ix.up(at(100, 100));
    t.ix.down(at(100, 100));
    t.ix.up(at(100, 100));
    expect(t.opens).toEqual([]);
    expect(t.sent).toEqual([{ type: "unpin", i: 0 }]);
    expect(t.ix.pinned.has(0)).toBe(false);
  });

  it("a click on the background clears the selection; dragging it pans", () => {
    const t = setup();
    t.ix.down(at(500, 500));
    t.ix.up(at(500, 500));
    expect(t.selects).toEqual([null]);

    t.ix.down(at(500, 500));
    t.ix.move(at(520, 490));
    t.ix.up(at(520, 490));
    expect(t.ix.view).toEqual({ x: 20, y: -10, k: 1 });
    expect(t.selects).toEqual([null]);
    expect(t.sent).toEqual([]);
  });

  it("Enter opens the selection; + - 0 zoom and fit", () => {
    const t = setup();
    expect(t.ix.key("Enter")).toBe(false);
    t.ix.down(at(300, 100));
    t.ix.up(at(300, 100));
    expect(t.ix.key("Enter")).toBe(true);
    expect(t.opens).toEqual([1]);

    expect(t.ix.key("+")).toBe(true);
    expect(t.ix.view.k).toBeGreaterThan(1);
    // Zooming from the keyboard anchors at the canvas centre.
    const [wx, wy] = screenToWorld(t.ix.view, 400, 300);
    expect(wx).toBeCloseTo(400);
    expect(wy).toBeCloseTo(300);
    t.ix.key("-");
    t.ix.key("-");
    expect(t.ix.view.k).toBeLessThan(1);
    t.ix.key("0");
    expect(t.ix.view).toEqual({ x: 7, y: 7, k: 0.5 });
    expect(t.ix.key("a")).toBe(false);
  });

  it("hover reports the node under the pointer only when it changes", () => {
    const t = setup();
    t.ix.move(at(100, 100));
    t.ix.move(at(101, 100));
    t.ix.move(at(500, 500));
    t.ix.leave();
    expect(t.hovers).toEqual([0, null]);
    expect(t.ix.hovered).toBeNull();
  });
});

describe("graph view math", () => {
  it("zoom keeps the world point under the cursor fixed", () => {
    const v: View = { x: 30, y: -20, k: 1.3 };
    const before = screenToWorld(v, 250, 180);
    const z = zoomAt(v, 250, 180, 1.7);
    const after = screenToWorld(z, 250, 180);
    expect(after[0]).toBeCloseTo(before[0]);
    expect(after[1]).toBeCloseTo(before[1]);
    expect(z.k).toBeCloseTo(1.3 * 1.7);
  });

  it("wheel zooms anchored at the cursor and clamps", () => {
    const t = setup();
    t.ix.wheel(at(250, 180), { deltaY: -100, deltaMode: 0, ctrlKey: false });
    expect(t.ix.view.k).toBeGreaterThan(1);
    const [wx] = screenToWorld(t.ix.view, 250, 180);
    expect(wx).toBeCloseTo(250);
    for (let i = 0; i < 200; i++) {
      t.ix.wheel(at(250, 180), { deltaY: 500, deltaMode: 0, ctrlKey: false });
    }
    expect(t.ix.view.k).toBeGreaterThan(0);
    expect(wheelFactor(-100, 0, false)).toBeGreaterThan(1);
    expect(wheelFactor(100, 0, false)).toBeLessThan(1);
    // A pinch (ctrlKey) is a small delta and must still move.
    expect(wheelFactor(-5, 0, true)).toBeGreaterThan(wheelFactor(-5, 0, false));
  });

  it("fit frames every finite point", () => {
    const xy = new Float32Array([-100, -50, 100, 50, Number.NaN, Number.NaN]);
    const v = fitView(xy, 800, 600);
    const [x0, y0] = [-100 * v.k + v.x, -50 * v.k + v.y];
    const [x1, y1] = [100 * v.k + v.x, 50 * v.k + v.y];
    expect(x0).toBeGreaterThanOrEqual(0);
    expect(y0).toBeGreaterThanOrEqual(0);
    expect(x1).toBeLessThanOrEqual(800);
    expect(y1).toBeLessThanOrEqual(600);
    expect((x0 + x1) / 2).toBeCloseTo(400);
    expect(fitView(new Float32Array(0), 800, 600)).toEqual({ x: 400, y: 300, k: 1 });
  });
});

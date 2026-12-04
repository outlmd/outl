import { describe, expect, it } from "vitest";

import { createLayoutHost, type LayoutInit, type LayoutOutMessage } from "./layout";

/** A scheduler the test drives by hand: nothing runs until `flush`. */
function manualScheduler() {
  let pending: (() => void) | null = null;
  return {
    schedule(cb: () => void) {
      pending = cb;
      return () => {
        if (pending === cb) pending = null;
      };
    },
    get pending() {
      return pending !== null;
    },
    /** Run scheduled frames until the host stops asking, or `cap`. */
    drain(cap = 5_000): number {
      let frames = 0;
      while (pending && frames < cap) {
        const cb = pending;
        pending = null;
        cb();
        frames += 1;
      }
      return frames;
    },
    runOne() {
      const cb = pending;
      pending = null;
      cb?.();
    },
  };
}

function ring(n: number): LayoutInit {
  const links: number[] = [];
  for (let i = 0; i < n; i++) links.push(i, (i + 1) % n, 1);
  return {
    type: "init",
    radii: new Float32Array(n).fill(4),
    links: new Uint32Array(links),
    seed: null,
    reducedMotion: false,
  };
}

function setup() {
  const posts: LayoutOutMessage[] = [];
  const sched = manualScheduler();
  const host = createLayoutHost({
    post: (msg) => posts.push(msg),
    schedule: (cb) => sched.schedule(cb),
  });
  return { host, posts, sched };
}

describe("layout host", () => {
  it("animates, then stops scheduling once alpha falls below alphaMin", () => {
    const { host, posts, sched } = setup();
    host.handle(ring(12));
    expect(sched.pending).toBe(true);
    const frames = sched.drain();
    expect(frames).toBeGreaterThan(10);
    expect(frames).toBeLessThan(5_000);
    expect(sched.pending).toBe(false);
    expect(host.alpha()).toBeLessThan(0.001);
    const last = posts.at(-1)!;
    expect(last.type).toBe("positions");
    expect(last.settled).toBe(true);
    expect(last.xy.length).toBe(24);
    expect(Array.from(last.xy).every(Number.isFinite)).toBe(true);
  });

  it("posts exactly once under reduced motion and schedules nothing", () => {
    const { host, posts, sched } = setup();
    host.handle({ ...ring(12), reducedMotion: true });
    expect(posts).toHaveLength(1);
    expect(posts[0]!.settled).toBe(true);
    expect(sched.pending).toBe(false);
  });

  it("keeps seeded positions and starts cool", () => {
    const { host, posts, sched } = setup();
    const seed = new Float32Array(24);
    for (let i = 0; i < 12; i++) {
      const a = (i / 12) * Math.PI * 2;
      seed[2 * i] = 200 * Math.cos(a);
      seed[2 * i + 1] = 200 * Math.sin(a);
    }
    host.handle({ ...ring(12), seed });
    expect(host.alpha()).toBeLessThanOrEqual(0.1);
    sched.runOne();
    const xy = posts.at(-1)!.xy;
    for (let i = 0; i < 24; i++) {
      expect(Math.abs(xy[i]! - seed[i]!)).toBeLessThan(10);
    }
  });

  it("a drag pins the node to the pointer and reheats; release lets it go", () => {
    const { host, posts, sched } = setup();
    host.handle(ring(6));
    sched.drain();
    expect(sched.pending).toBe(false);

    host.handle({ type: "drag-start", i: 0, x: 500, y: -300 });
    expect(sched.pending).toBe(true);
    host.handle({ type: "drag", i: 0, x: 520, y: -310 });
    sched.runOne();
    let xy = posts.at(-1)!.xy;
    expect(xy[0]).toBeCloseTo(520);
    expect(xy[1]).toBeCloseTo(-310);
    // Neighbours are pulled toward the dragged node.
    expect(posts.at(-1)!.settled).toBe(false);

    host.handle({ type: "drag-end", i: 0, pin: false });
    sched.drain();
    xy = posts.at(-1)!.xy;
    expect(xy[0]).not.toBeCloseTo(520, 0);
    expect(sched.pending).toBe(false);
  });

  it("a pinned release stays put until unpinned", () => {
    const { host, posts, sched } = setup();
    host.handle(ring(6));
    sched.drain();
    host.handle({ type: "drag-start", i: 2, x: 400, y: 400 });
    host.handle({ type: "drag-end", i: 2, pin: true });
    sched.drain();
    let xy = posts.at(-1)!.xy;
    expect(xy[4]).toBeCloseTo(400);
    expect(xy[5]).toBeCloseTo(400);

    host.handle({ type: "unpin", i: 2 });
    expect(sched.pending).toBe(true);
    sched.drain();
    xy = posts.at(-1)!.xy;
    expect(xy[4]).not.toBeCloseTo(400, 0);
  });

  it("reduced motion: a drag does not animate, release converges and posts once", () => {
    const { host, posts, sched } = setup();
    host.handle({ ...ring(6), reducedMotion: true });
    const before = posts.length;
    host.handle({ type: "drag-start", i: 0, x: 300, y: 0 });
    host.handle({ type: "drag", i: 0, x: 310, y: 0 });
    expect(sched.pending).toBe(false);
    expect(posts.length).toBe(before);
    host.handle({ type: "drag-end", i: 0, pin: true });
    expect(posts.length).toBe(before + 1);
    expect(posts.at(-1)!.xy[0]).toBeCloseTo(310);
  });

  it("stop cancels the loop and ignores later messages", () => {
    const { host, posts, sched } = setup();
    host.handle(ring(6));
    host.handle({ type: "stop" });
    expect(sched.pending).toBe(false);
    const n = posts.length;
    host.handle({ type: "unpin", i: 0 });
    expect(sched.pending).toBe(false);
    expect(posts.length).toBe(n);
  });

  it("an empty graph posts an empty settled batch", () => {
    const { host, posts, sched } = setup();
    host.handle({
      type: "init",
      radii: new Float32Array(0),
      links: new Uint32Array(0),
      seed: null,
      reducedMotion: false,
    });
    sched.drain();
    expect(posts.at(-1)!.xy.length).toBe(0);
    expect(posts.at(-1)!.settled).toBe(true);
  });
});

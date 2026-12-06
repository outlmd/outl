import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { observeDayHeadings, observeSentinel } from "./sentinel";

type IOCallback = (entries: Array<Partial<IntersectionObserverEntry>>) => void;
const observers: FakeIO[] = [];

class FakeIO {
  observed = new Set<Element>();
  disconnected = false;
  constructor(
    public cb: IOCallback,
    public opts: IntersectionObserverInit,
  ) {
    observers.push(this);
  }
  observe(el: Element) {
    this.observed.add(el);
  }
  unobserve(el: Element) {
    this.observed.delete(el);
  }
  disconnect() {
    this.disconnected = true;
    this.observed.clear();
  }
}

function rect(top: number, height = 20): DOMRect {
  return { top, bottom: top + height, height, left: 0, right: 0, width: 0, x: 0, y: top, toJSON() {} } as DOMRect;
}

let rafQueue: Array<() => void> = [];
function flushRaf() {
  const q = rafQueue;
  rafQueue = [];
  q.forEach((f) => f());
}

beforeEach(() => {
  observers.length = 0;
  rafQueue = [];
  vi.stubGlobal("IntersectionObserver", FakeIO);
  vi.stubGlobal("requestAnimationFrame", (f: () => void) => {
    rafQueue.push(f);
    return rafQueue.length;
  });
  vi.stubGlobal("cancelAnimationFrame", () => {});
});
afterEach(() => vi.unstubAllGlobals());

describe("observeSentinel", () => {
  function setup(sentinelTop: number) {
    const root = document.createElement("div");
    root.getBoundingClientRect = () => rect(0, 600);
    const el = document.createElement("div");
    el.getBoundingClientRect = () => rect(sentinelTop);
    const onEnter = vi.fn();
    const handle = observeSentinel(el, root, onEnter);
    return { root, el, onEnter, handle, io: observers[0]! };
  }

  it("watches with a generous bottom margin so the batch lands before the edge", () => {
    const { io, el, root } = setup(5000);
    expect(io.opts.rootMargin).toBe("0px 0px 150% 0px");
    expect(io.opts.root).toBe(root);
    expect(io.observed.has(el)).toBe(true);
  });

  it("fires once, then waits for rearm", () => {
    const { io, onEnter } = setup(5000);
    io.cb([{ isIntersecting: true }]);
    io.cb([{ isIntersecting: true }]);
    expect(onEnter).toHaveBeenCalledTimes(1);
  });

  it("ignores entries that are not intersecting", () => {
    const { io, onEnter } = setup(5000);
    io.cb([{ isIntersecting: false }]);
    expect(onEnter).not.toHaveBeenCalled();
  });

  it("sentinel_rechecks_after_a_short_batch", () => {
    // A short day leaves the sentinel inside the margin; the IO will not
    // fire again on its own, so rearm() must look.
    const { io, onEnter, handle } = setup(700);
    io.cb([{ isIntersecting: true }]);
    expect(onEnter).toHaveBeenCalledTimes(1);
    handle.rearm();
    expect(onEnter).toHaveBeenCalledTimes(1); // not before the frame
    flushRaf();
    expect(onEnter).toHaveBeenCalledTimes(2);
  });

  it("rearm does not refire when the sentinel was pushed far away", () => {
    let top = 700;
    const root = document.createElement("div");
    root.getBoundingClientRect = () => rect(0, 600);
    const el = document.createElement("div");
    el.getBoundingClientRect = () => rect(top);
    const onEnter = vi.fn();
    const handle = observeSentinel(el, root, onEnter);
    observers[0]!.cb([{ isIntersecting: true }]);
    top = 5000;
    handle.rearm();
    flushRaf();
    expect(onEnter).toHaveBeenCalledTimes(1);
    // ...and the IO still drives the next one once it is armed.
    observers[0]!.cb([{ isIntersecting: true }]);
    expect(onEnter).toHaveBeenCalledTimes(2);
  });

  it("does nothing after disconnect", () => {
    const { io, onEnter, handle } = setup(700);
    handle.disconnect();
    expect(io.disconnected).toBe(true);
    handle.rearm();
    flushRaf();
    io.cb([{ isIntersecting: true }]);
    expect(onEnter).not.toHaveBeenCalled();
  });
});

describe("observeDayHeadings", () => {
  function heading(slug: string, top: number) {
    const el = document.createElement("div");
    el.dataset.streamDay = slug;
    el.getBoundingClientRect = () => rect(top);
    return el;
  }

  it("reports the topmost visible day", () => {
    const root = document.createElement("div");
    const onTop = vi.fn();
    const handle = observeDayHeadings(root, onTop);
    const a = heading("2026-12-05", 10);
    const b = heading("2026-12-04", 300);
    handle.observe(a);
    handle.observe(b);
    observers[0]!.cb([
      { target: b, isIntersecting: true },
      { target: a, isIntersecting: true },
    ]);
    expect(onTop).toHaveBeenLastCalledWith("2026-12-05");
    observers[0]!.cb([{ target: a, isIntersecting: false }]);
    expect(onTop).toHaveBeenLastCalledWith("2026-12-04");
  });

  it("does not repeat the same day", () => {
    const root = document.createElement("div");
    const onTop = vi.fn();
    const handle = observeDayHeadings(root, onTop);
    const a = heading("d1", 0);
    handle.observe(a);
    observers[0]!.cb([{ target: a, isIntersecting: true }]);
    observers[0]!.cb([{ target: a, isIntersecting: true }]);
    expect(onTop).toHaveBeenCalledTimes(1);
  });
});

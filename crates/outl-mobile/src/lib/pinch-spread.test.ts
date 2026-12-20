/**
 * The recogniser is tested through synthetic touch events with an
 * injected hit test: happy-dom computes no layout, so
 * `elementFromPoint` has nothing to answer with.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import {
  PINCH_EVENT,
  PINCH_TARGET_ATTR,
  SPREAD_MIN_PX,
  classifySpread,
  installPinchSpread,
  type PinchDetail,
} from "./pinch-spread";

describe("classifySpread", () => {
  it("is null inside the dead zone", () => {
    expect(classifySpread(100, 100)).toBeNull();
    expect(classifySpread(100, 100 + SPREAD_MIN_PX - 1)).toBeNull();
    expect(classifySpread(100, 100 - SPREAD_MIN_PX + 1)).toBeNull();
  });
  it("crosses exactly at the threshold", () => {
    expect(classifySpread(100, 100 + SPREAD_MIN_PX)).toBe("spread");
    expect(classifySpread(100, 100 - SPREAD_MIN_PX)).toBe("pinch");
  });
});

type Pt = [number, number];

function fire(type: string, points: Pt[]): Event {
  const e = new Event(type, { bubbles: true, cancelable: true });
  Object.defineProperty(e, "touches", {
    value: points.map(([clientX, clientY]) => ({ clientX, clientY })),
  });
  document.dispatchEvent(e);
  return e;
}

let uninstall: () => void;
let target: HTMLElement;
let seen: PinchDetail[];
let hit: Element | null;

beforeEach(() => {
  document.body.innerHTML = "";
  target = document.createElement("li");
  target.setAttribute(PINCH_TARGET_ATTR, "");
  const child = document.createElement("span");
  target.appendChild(child);
  document.body.appendChild(target);
  hit = child;
  seen = [];
  target.addEventListener(PINCH_EVENT, (e) => seen.push((e as CustomEvent<PinchDetail>).detail));
  uninstall = installPinchSpread(document, { hitTest: () => hit });
});
afterEach(() => uninstall());

const start = (gap = 100): Event => fire("touchstart", [[50, 100], [50, 100 + gap]]);
const move = (gap: number): Event => fire("touchmove", [[50, 100], [50, 100 + gap]]);

describe("installPinchSpread", () => {
  it("fires spread once, as soon as the threshold is crossed", () => {
    start();
    move(120);
    expect(seen).toEqual([]);
    move(100 + SPREAD_MIN_PX);
    move(220);
    expect(seen).toEqual([{ direction: "spread" }]);
  });

  it("fires pinch", () => {
    start();
    move(100 - SPREAD_MIN_PX);
    expect(seen).toEqual([{ direction: "pinch" }]);
  });

  it("ignores a gesture with no target", () => {
    hit = document.body;
    start();
    move(200);
    expect(seen).toEqual([]);
  });

  // A blocking document `touchmove` would make every scroll in the app
  // wait on this script (root invariant 15), so nothing here may block.
  it("never blocks a scroll, even over a target", () => {
    start();
    expect(move(150).defaultPrevented).toBe(false);
    expect(seen).toEqual([{ direction: "spread" }]);
  });

  it("registers every listener as passive", () => {
    uninstall();
    const add = vi.spyOn(document, "addEventListener");
    uninstall = installPinchSpread(document, { hitTest: () => hit });
    const calls = add.mock.calls.filter(([type]) => String(type).startsWith("touch"));
    expect(calls.map(([type]) => type).sort()).toEqual([
      "touchcancel",
      "touchend",
      "touchmove",
      "touchstart",
    ]);
    for (const [, , opts] of calls) expect(opts).toEqual({ passive: true });
    add.mockRestore();
  });

  it("does not use a one-finger drag", () => {
    fire("touchstart", [[50, 100]]);
    const e = fire("touchmove", [[50, 400]]);
    expect(seen).toEqual([]);
    expect(e.defaultPrevented).toBe(false);
  });

  it("is dead after a third finger until every finger lifts", () => {
    start();
    fire("touchstart", [[50, 100], [50, 200], [90, 150]]);
    move(200);
    expect(seen).toEqual([]);
    fire("touchend", [[50, 100], [50, 200]]);
    move(200);
    expect(seen).toEqual([]);
    fire("touchend", []);
    start();
    move(200);
    expect(seen).toEqual([{ direction: "spread" }]);
  });

  it("resets after the fingers lift, so the next gesture fires again", () => {
    start();
    move(200);
    fire("touchend", []);
    start();
    move(50);
    expect(seen.map((d) => d.direction)).toEqual(["spread", "pinch"]);
  });

  it("does not fire more than once per gesture", () => {
    start();
    move(200);
    move(300);
    move(20);
    expect(seen).toHaveLength(1);
  });

  it("stops listening once uninstalled", () => {
    uninstall();
    const spy = vi.fn();
    target.addEventListener(PINCH_EVENT, spy);
    start();
    move(200);
    expect(spy).not.toHaveBeenCalled();
    uninstall = installPinchSpread(document, { hitTest: () => hit });
  });
});

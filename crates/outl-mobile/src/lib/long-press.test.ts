/**
 * The press-and-hold recogniser, shared by the block row and the page
 * title. It exists so those two cannot drift on how long a hold is or
 * how much a finger may wander.
 */

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const haptic = vi.fn();
vi.mock("./haptics", () => ({ haptic: (...a: unknown[]) => haptic(...a) }));

const native = {
  interaction: false,
  dispose: vi.fn(),
  register: vi.fn(),
};
vi.mock("./native-menu", () => ({
  nativeMenuInteraction: () => native.interaction,
  registerNativeMenuTarget: (...a: unknown[]) => {
    native.register(...a);
    return native.dispose;
  },
}));

import { createRoot } from "solid-js";

import { createLongPress, lastLongPressAnchor, resetLongPressAnchor } from "./long-press";
import { installPinchSpread } from "./pinch-spread";

function press(x = 0, y = 0): PointerEvent {
  return { clientX: x, clientY: y } as PointerEvent;
}

beforeEach(() => {
  vi.useFakeTimers();
  haptic.mockClear();
  native.interaction = false;
  native.register.mockClear();
  native.dispose.mockClear();
});
afterEach(() => vi.useRealTimers());

describe("createLongPress", () => {
  it("fires once the hold completes", () => {
    const onLongPress = vi.fn();
    const lp = createLongPress({ onLongPress });
    lp.onPointerDown(press());
    expect(onLongPress).not.toHaveBeenCalled();
    vi.advanceTimersByTime(500);
    expect(onLongPress).toHaveBeenCalledTimes(1);
  });

  it("does not fire when the finger lifts early", () => {
    const onLongPress = vi.fn();
    const lp = createLongPress({ onLongPress });
    lp.onPointerDown(press());
    vi.advanceTimersByTime(200);
    lp.onPointerUp();
    vi.advanceTimersByTime(500);
    expect(onLongPress).not.toHaveBeenCalled();
  });

  it("does not fire when the finger drifts — that is a scroll", () => {
    const onLongPress = vi.fn();
    const lp = createLongPress({ onLongPress });
    lp.onPointerDown(press(0, 0));
    lp.onPointerMove(press(0, 40));
    vi.advanceTimersByTime(500);
    expect(onLongPress).not.toHaveBeenCalled();
  });

  it("tolerates a small wobble — fingers are not styluses", () => {
    const onLongPress = vi.fn();
    const lp = createLongPress({ onLongPress });
    lp.onPointerDown(press(0, 0));
    lp.onPointerMove(press(3, 3));
    vi.advanceTimersByTime(500);
    expect(onLongPress).toHaveBeenCalledTimes(1);
  });

  it("swallows exactly one click after a completed hold", () => {
    // Without this the title's hold would also step the journal a day,
    // and a block's hold would open its editor under the menu.
    const lp = createLongPress({ onLongPress: () => {} });
    lp.onPointerDown(press());
    vi.advanceTimersByTime(500);
    expect(lp.consumedClick()).toBe(true);
    expect(lp.consumedClick()).toBe(false);
  });

  it("reports no click to swallow when nothing fired", () => {
    const lp = createLongPress({ onLongPress: () => {} });
    lp.onPointerDown(press());
    lp.onPointerUp();
    expect(lp.consumedClick()).toBe(false);
  });

  it("honours `disabled` — an editing row must not arm the gesture", () => {
    const onLongPress = vi.fn();
    const lp = createLongPress({ onLongPress, disabled: () => true });
    lp.onPointerDown(press());
    vi.advanceTimersByTime(500);
    expect(onLongPress).not.toHaveBeenCalled();
  });

  it("cancel drops a hold in flight (the row unmounted)", () => {
    const onLongPress = vi.fn();
    const lp = createLongPress({ onLongPress });
    lp.onPointerDown(press());
    lp.cancel();
    vi.advanceTimersByTime(500);
    expect(onLongPress).not.toHaveBeenCalled();
  });
});

describe("a second finger", () => {
  // A pinch or spread starts as two pointers on one row. The hold must
  // not fire for it, and must not re-arm when one finger lifts.
  const finger = (pointerId: number, isPrimary = pointerId === 1) =>
    ({ clientX: 0, clientY: 0, pointerId, isPrimary }) as PointerEvent;

  it("cancels the hold and does not re-arm until every pointer is up", () => {
    const onLongPress = vi.fn();
    const h = createLongPress({ onLongPress }).bind();
    h.onPointerDown(finger(1));
    h.onPointerDown(finger(2));
    vi.advanceTimersByTime(500);
    expect(onLongPress).not.toHaveBeenCalled();
    h.onPointerUp(finger(1));
    h.onPointerDown(finger(3, false));
    vi.advanceTimersByTime(500);
    expect(onLongPress).not.toHaveBeenCalled();
    h.onPointerUp(finger(2));
    h.onPointerUp(finger(3, false));
    h.onPointerDown(finger(1));
    vi.advanceTimersByTime(500);
    expect(onLongPress).toHaveBeenCalledTimes(1);
  });

  // A touch pointer fires `pointerleave` right after `pointerup`. With a
  // count, lifting one finger of two decremented twice and the next
  // finger re-armed the hold while the other was still down.
  it("does not count a finger twice when leave follows up", () => {
    const onLongPress = vi.fn();
    const h = createLongPress({ onLongPress }).bind();
    h.onPointerDown(finger(1));
    h.onPointerDown(finger(2));
    h.onPointerUp(finger(1));
    h.onPointerLeave(finger(1));
    h.onPointerDown(finger(3, false));
    vi.advanceTimersByTime(500);
    expect(onLongPress).not.toHaveBeenCalled();
  });

  // A spread puts its fingers on two rows; the second pointerdown goes to
  // the neighbour, so only the document-wide count can tell this row.
  it("refuses the hold while a second finger is down on another element", () => {
    const uninstall = installPinchSpread(document, { hitTest: () => null });
    const touches = (n: number) => {
      const e = new Event(n > 1 ? "touchstart" : "touchend");
      Object.defineProperty(e, "touches", {
        value: Array.from({ length: n }, (_, i) => ({ clientX: 0, clientY: i * 50 })),
      });
      document.dispatchEvent(e);
    };
    try {
      const onLongPress = vi.fn();
      const h = createLongPress({ onLongPress }).bind();
      h.onPointerDown(finger(1));
      touches(2);
      vi.advanceTimersByTime(500);
      expect(onLongPress).not.toHaveBeenCalled();
      touches(0);
      h.onPointerUp(finger(1));
      h.onPointerDown(finger(1));
      vi.advanceTimersByTime(500);
      expect(onLongPress).toHaveBeenCalledTimes(1);
    } finally {
      uninstall();
    }
  });

  it("a new primary press is never blocked by a pointer whose up was lost", () => {
    const onLongPress = vi.fn();
    const h = createLongPress({ onLongPress }).bind();
    h.onPointerDown(finger(7, false));
    h.onPointerDown(finger(1));
    vi.advanceTimersByTime(500);
    expect(onLongPress).toHaveBeenCalledTimes(1);
  });
});

describe("the haptic belongs to the recogniser", () => {
  // One buzz per completed hold, from one place. When every caller
  // buzzed for itself, one forgot and one buzzed twice.
  it("buzzes once when the hold completes", () => {
    const lp = createLongPress({ onLongPress: () => {} });
    lp.onPointerDown(press());
    expect(haptic).not.toHaveBeenCalled();
    vi.advanceTimersByTime(500);
    expect(haptic).toHaveBeenCalledTimes(1);
    expect(haptic).toHaveBeenCalledWith("medium");
  });

  it("stays silent when the finger lifts early", () => {
    const lp = createLongPress({ onLongPress: () => {} });
    lp.onPointerDown(press());
    lp.onPointerUp();
    vi.advanceTimersByTime(500);
    expect(haptic).not.toHaveBeenCalled();
  });

  it("stays silent when the caller refuses the hold", () => {
    // A buzz says "something opened". A refused hold opened nothing.
    const lp = createLongPress({ onLongPress: () => false });
    lp.onPointerDown(press());
    vi.advanceTimersByTime(500);
    expect(haptic).not.toHaveBeenCalled();
  });
});

describe("ignore", () => {
  it("does not arm a press the caller says belongs to someone else", () => {
    const onLongPress = vi.fn();
    const lp = createLongPress({ onLongPress, ignore: () => true });
    lp.onPointerDown(press());
    vi.advanceTimersByTime(500);
    expect(onLongPress).not.toHaveBeenCalled();
  });
});

describe("bind", () => {
  function el(tag = "div"): HTMLElement {
    const node = document.createElement(tag);
    document.body.appendChild(node);
    return node;
  }

  function clickOn(target: HTMLElement) {
    const e = new MouseEvent("click", { bubbles: true, cancelable: true });
    Object.defineProperty(e, "target", { value: target });
    const stop = vi.spyOn(e, "stopPropagation");
    return { e, stop };
  }

  it("hands back every handler a pressable element needs", () => {
    const h = createLongPress({ onLongPress: () => {} }).bind();
    expect(typeof h.onPointerDown).toBe("function");
    expect(typeof h.onPointerMove).toBe("function");
    expect(typeof h.onPointerUp).toBe("function");
    expect(typeof h.onPointerCancel).toBe("function");
    expect(typeof h.onPointerLeave).toBe("function");
    expect(typeof h.onContextMenu).toBe("function");
    expect(h["on:click"].capture).toBe(true);
  });

  it("swallows the click a completed hold produces, before anyone sees it", () => {
    const h = createLongPress({ onLongPress: () => {} }).bind();
    h.onPointerDown(press());
    vi.advanceTimersByTime(500);
    h.onPointerUp();
    const { e, stop } = clickOn(el());
    h["on:click"].handleEvent(e);
    expect(e.defaultPrevented).toBe(true);
    expect(stop).toHaveBeenCalled();
  });

  it("lets a plain tap through", () => {
    const h = createLongPress({ onLongPress: () => {} }).bind();
    h.onPointerDown(press());
    h.onPointerUp();
    const { e, stop } = clickOn(el());
    h["on:click"].handleEvent(e);
    expect(e.defaultPrevented).toBe(false);
    expect(stop).not.toHaveBeenCalled();
  });

  it("swallows exactly one click", () => {
    const h = createLongPress({ onLongPress: () => {} }).bind();
    h.onPointerDown(press());
    vi.advanceTimersByTime(500);
    h["on:click"].handleEvent(clickOn(el()).e);
    const second = clickOn(el());
    h["on:click"].handleEvent(second.e);
    expect(second.stop).not.toHaveBeenCalled();
  });

  it("pointercancel and pointerleave drop a hold in flight", () => {
    const onLongPress = vi.fn();
    const h = createLongPress({ onLongPress }).bind();
    h.onPointerDown(press());
    h.onPointerCancel();
    h.onPointerDown(press());
    h.onPointerLeave();
    vi.advanceTimersByTime(500);
    expect(onLongPress).not.toHaveBeenCalled();
  });

  it("refuses the system menu over the element", () => {
    // The hold is ours: the OS callout must not open on top of it.
    const h = createLongPress({ onLongPress: () => {} }).bind();
    const e = new MouseEvent("contextmenu", { cancelable: true });
    Object.defineProperty(e, "target", { value: el() });
    h.onContextMenu(e);
    expect(e.defaultPrevented).toBe(true);
  });

  it("leaves the system menu to a field inside the element", () => {
    // A row in edit holds a textarea: its long-press is select / Paste.
    const h = createLongPress({ onLongPress: () => {} }).bind();
    const e = new MouseEvent("contextmenu", { cancelable: true });
    Object.defineProperty(e, "target", { value: el("textarea") });
    h.onContextMenu(e);
    expect(e.defaultPrevented).toBe(false);
  });
});

/**
 * Where the hold landed, for a menu the OS draws.
 *
 * On an iPad the native menu is a popover with an arrow, and the arrow
 * has to point at something. The recogniser is the only code that saw
 * the finger, so it keeps that answer for the menu the hold opens.
 */
describe("lastLongPressAnchor", () => {
  function pressOn(target: Element, host: Element, x = 0, y = 0): PointerEvent {
    return { clientX: x, clientY: y, target, currentTarget: host } as unknown as PointerEvent;
  }
  function rect(x: number, y: number, w: number, h: number) {
    return () => ({ left: x, top: y, width: w, height: h }) as DOMRect;
  }

  beforeEach(() => resetLongPressAnchor());

  it("is the bullet's rect when the hold started on the bullet", () => {
    const row = document.createElement("div");
    const bullet = document.createElement("button");
    bullet.setAttribute("data-block-bullet", "");
    bullet.getBoundingClientRect = rect(10, 200, 20, 22);
    row.appendChild(bullet);
    document.body.appendChild(row);
    const lp = createLongPress({ onLongPress: () => {} });
    lp.onPointerDown(pressOn(bullet, row, 15, 210));
    vi.advanceTimersByTime(500);
    expect(lastLongPressAnchor()).toEqual({ x: 10, y: 200, width: 20, height: 22 });
    row.remove();
  });

  it("is the row's bullet when the hold started on the text", () => {
    const row = document.createElement("div");
    const bullet = document.createElement("button");
    bullet.setAttribute("data-block-bullet", "");
    bullet.getBoundingClientRect = rect(10, 300, 20, 22);
    const text = document.createElement("span");
    row.append(bullet, text);
    document.body.appendChild(row);
    const lp = createLongPress({ onLongPress: () => {} });
    lp.onPointerDown(pressOn(text, row, 200, 310));
    vi.advanceTimersByTime(500);
    expect(lastLongPressAnchor()).toEqual({ x: 10, y: 300, width: 20, height: 22 });
    row.remove();
  });

  it("is the finger's point where there is no bullet (a page row)", () => {
    const row = document.createElement("div");
    document.body.appendChild(row);
    const lp = createLongPress({ onLongPress: () => {} });
    lp.onPointerDown(pressOn(row, row, 120, 80));
    vi.advanceTimersByTime(500);
    expect(lastLongPressAnchor()).toEqual({ x: 120, y: 80, width: 1, height: 1 });
    row.remove();
  });

  it("is not written by a hold the caller refused", () => {
    const lp = createLongPress({ onLongPress: () => false });
    lp.onPointerDown(press(50, 50));
    vi.advanceTimersByTime(500);
    expect(lastLongPressAnchor()).toBeNull();
  });

  it("survives a press event with no target (a synthetic one)", () => {
    const lp = createLongPress({ onLongPress: () => {} });
    lp.onPointerDown(press(7, 9));
    vi.advanceTimersByTime(500);
    expect(lastLongPressAnchor()).toEqual({ x: 7, y: 9, width: 1, height: 1 });
  });
});

describe("a menu hold where the OS recognises it", () => {
  const host = document.createElement("div");
  const pressOn = () => ({ clientX: 0, clientY: 0, currentTarget: host }) as unknown as PointerEvent;
  const hooks = () =>
    native.register.mock.calls.at(-1)![2] as { open: () => unknown; opened: () => void };

  it("registers its element as a menu target through the binding's ref", () => {
    const onLongPress = vi.fn();
    const disabled = () => false;
    const binding = createLongPress({ onLongPress, menu: "block", disabled }).bind();
    binding.ref!(host);
    expect(native.register).toHaveBeenCalledWith("block", host, {
      open: onLongPress,
      disabled,
      opened: expect.any(Function),
    });
    // The same element again is the same target.
    binding.ref!(host);
    expect(native.register).toHaveBeenCalledOnce();
  });

  it("has no ref for a hold that opens no menu", () => {
    expect(createLongPress({ onLongPress: vi.fn() }).bind().ref).toBeUndefined();
  });

  it("stops being a target when its owner is disposed mid-hold", () => {
    createRoot((dispose) => {
      createLongPress({ onLongPress: vi.fn(), menu: "backlink" }).bind().ref!(host);
      expect(native.dispose).not.toHaveBeenCalled();
      dispose();
    });
    expect(native.dispose).toHaveBeenCalledOnce();
  });

  it("neither times nor buzzes, and registers a binding that had no ref", () => {
    native.interaction = true;
    const onLongPress = vi.fn();
    const lp = createLongPress({ onLongPress, menu: "block" });
    lp.onPointerDown(pressOn());
    vi.advanceTimersByTime(1000);
    expect(native.register).toHaveBeenCalledWith("block", host, expect.anything());
    expect(onLongPress).not.toHaveBeenCalled();
    expect(haptic).not.toHaveBeenCalled();
  });

  it("eats the click after the native menu opened, and only that one", () => {
    native.interaction = true;
    const lp = createLongPress({ onLongPress: vi.fn(), menu: "page" });
    lp.bind().ref!(host);
    lp.onPointerDown(pressOn());
    // A plain tap: native never opened a menu.
    expect(lp.consumedClick()).toBe(false);
    lp.onPointerDown(pressOn());
    hooks().opened();
    expect(lp.consumedClick()).toBe(true);
    expect(lp.consumedClick()).toBe(false);
  });

  it("keeps its own hold without the interaction (a browser, Android, an old shell)", () => {
    const onLongPress = vi.fn();
    const lp = createLongPress({ onLongPress, menu: "block" });
    lp.onPointerDown(pressOn());
    vi.advanceTimersByTime(500);
    expect(native.register).not.toHaveBeenCalled();
    expect(onLongPress).toHaveBeenCalledOnce();
    expect(haptic).toHaveBeenCalledOnce();
  });

  it("keeps its own hold for one that opens no menu", () => {
    native.interaction = true;
    const onLongPress = vi.fn();
    const lp = createLongPress({ onLongPress });
    lp.onPointerDown(pressOn());
    vi.advanceTimersByTime(500);
    expect(native.register).not.toHaveBeenCalled();
    expect(onLongPress).toHaveBeenCalledOnce();
  });
});

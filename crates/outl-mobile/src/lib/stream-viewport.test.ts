import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { createViewportSettle } from "./stream-viewport";

class FakeViewport extends EventTarget {}

let vv: FakeViewport;

beforeEach(() => {
  vi.useFakeTimers();
  vv = new FakeViewport();
  Object.defineProperty(window, "visualViewport", { value: vv, configurable: true });
});

afterEach(() => {
  vi.useRealTimers();
  Object.defineProperty(window, "visualViewport", { value: undefined, configurable: true });
});

describe("createViewportSettle", () => {
  it("resolves_at_once_when_the_viewport_is_quiet", async () => {
    const settle = createViewportSettle(200);
    let done = false;
    void settle.whenSettled().then(() => (done = true));
    await vi.advanceTimersByTimeAsync(0);
    expect(done).toBe(true);
    settle.dispose();
  });

  it("waits_for_the_keyboard_animation_to_stop", async () => {
    const settle = createViewportSettle(200);
    vv.dispatchEvent(new Event("resize"));
    let done = false;
    void settle.whenSettled().then(() => (done = true));
    await vi.advanceTimersByTimeAsync(150);
    expect(done).toBe(false);
    // The animation is still going: another frame resets the clock.
    vv.dispatchEvent(new Event("resize"));
    await vi.advanceTimersByTimeAsync(150);
    expect(done).toBe(false);
    await vi.advanceTimersByTimeAsync(100);
    expect(done).toBe(true);
    settle.dispose();
  });

  it("works_without_a_visual_viewport", async () => {
    Object.defineProperty(window, "visualViewport", { value: undefined, configurable: true });
    const settle = createViewportSettle(200);
    await expect(settle.whenSettled()).resolves.toBeUndefined();
    settle.dispose();
  });

  it("stops_listening_on_dispose", async () => {
    const settle = createViewportSettle(200);
    settle.dispose();
    vv.dispatchEvent(new Event("resize"));
    let done = false;
    void settle.whenSettled().then(() => (done = true));
    await vi.advanceTimersByTimeAsync(0);
    expect(done).toBe(true);
  });
});

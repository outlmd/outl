import { describe, expect, it } from "vitest";
import { findBlockAnchor, preserveScrollAnchor } from "./scroll-anchor";

// happy-dom has no layout, so each element reports a scripted `top` that
// the test moves to simulate content changing above the anchor.
function box(top: () => number): HTMLElement {
  const el = document.createElement("div");
  el.getBoundingClientRect = () => ({ top: top(), bottom: top() + 20, left: 0, right: 0, width: 0, height: 20, x: 0, y: top(), toJSON() {} }) as DOMRect;
  return el;
}

function scrollerAt(top: number, scrollTop: number): HTMLElement {
  const s = box(() => top);
  // happy-dom clamps scrollTop to a zero-height layout; a plain field does not.
  Object.defineProperty(s, "scrollTop", { value: scrollTop, writable: true });
  return s;
}

describe("preserveScrollAnchor", () => {
  it("refresh_keeps_the_top_heading_in_place", async () => {
    const scroller = scrollerAt(0, 500);
    let headingTop = 40;
    const heading = box(() => headingTop);
    scroller.appendChild(heading);
    await preserveScrollAnchor(scroller, () => heading, () => {
      headingTop += 120; // a refreshed day above grew by 120px
    });
    expect(scroller.scrollTop).toBe(620);
  });

  it("leaves scrollTop alone for sub-pixel rounding drift", async () => {
    const scroller = scrollerAt(0, 300);
    let top = 10;
    const heading = box(() => top);
    scroller.appendChild(heading);
    await preserveScrollAnchor(scroller, () => heading, () => {
      top -= 0.4; // a spacer stored rounded, a section that is fractional
    });
    expect(scroller.scrollTop).toBe(300);
  });

  it("does nothing when the anchor did not move", async () => {
    const scroller = scrollerAt(0, 300);
    const heading = box(() => 10);
    scroller.appendChild(heading);
    await preserveScrollAnchor(scroller, () => heading, () => {});
    expect(scroller.scrollTop).toBe(300);
  });

  it("focus_swap_keeps_the_clicked_block_in_place", async () => {
    const scroller = scrollerAt(0, 900);
    let blockTop = 200;
    const before = box(() => blockTop);
    before.dataset.streamBlockId = "b1";
    scroller.appendChild(before);
    // The day above lost its backlinks, so everything below moves up 300px,
    // and the preview row is replaced by a live row with the same id.
    await preserveScrollAnchor(
      scroller,
      () => before,
      () => {
        before.remove();
        blockTop -= 300;
        const live = box(() => blockTop);
        live.dataset.blockId = "b1";
        scroller.appendChild(live);
      },
      () => findBlockAnchor(scroller, "b1"),
    );
    expect(scroller.scrollTop).toBe(600);
  });

  it("skips the correction when the anchor is gone", async () => {
    const scroller = scrollerAt(0, 100);
    const el = box(() => 5);
    scroller.appendChild(el);
    await preserveScrollAnchor(scroller, () => el, () => {}, () => null);
    expect(scroller.scrollTop).toBe(100);
  });
});

describe("findBlockAnchor", () => {
  it("prefers the live row over the preview row", () => {
    const root = document.createElement("div");
    const preview = document.createElement("div");
    preview.dataset.streamBlockId = "x";
    const live = document.createElement("div");
    live.dataset.blockId = "x";
    root.append(preview, live);
    expect(findBlockAnchor(root, "x")).toBe(live);
    live.remove();
    expect(findBlockAnchor(root, "x")).toBe(preview);
    expect(findBlockAnchor(root, "nope")).toBeNull();
  });
});

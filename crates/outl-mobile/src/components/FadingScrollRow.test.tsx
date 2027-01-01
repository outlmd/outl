import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

import { fadeEdges, FadingScrollRow } from "./FadingScrollRow";

afterEach(() => {
  document.body.innerHTML = "";
  vi.unstubAllGlobals();
});

describe("fadeEdges", () => {
  it("fades only the sides that hide content", () => {
    expect(fadeEdges(0, 200, 200)).toBe("none");
    expect(fadeEdges(0, 300, 200)).toBe("end");
    expect(fadeEdges(50, 300, 200)).toBe("both");
    expect(fadeEdges(100, 300, 200)).toBe("start");
  });

  it("ignores sub-pixel leftovers", () => {
    expect(fadeEdges(0.5, 200.5, 200)).toBe("none");
    expect(fadeEdges(99.4, 300, 200)).toBe("start");
  });
});

describe("<FadingScrollRow />", () => {
  it("follows scroll and resize, and stops on unmount", () => {
    let resized = () => {};
    const observed: Element[] = [];
    const disconnect = vi.fn();
    vi.stubGlobal(
      "ResizeObserver",
      class {
        constructor(callback: () => void) {
          resized = callback;
        }
        observe(target: Element) {
          observed.push(target);
        }
        disconnect = disconnect;
      },
    );
    const host = document.body.appendChild(document.createElement("div"));
    const dispose = render(() => <FadingScrollRow>x</FadingScrollRow>, host);
    const scroller = host.querySelector<HTMLElement>("[data-fade]")!;
    const size = { scrollWidth: 300, clientWidth: 200 };
    for (const key of ["scrollWidth", "clientWidth"] as const) {
      Object.defineProperty(scroller, key, { get: () => size[key] });
    }
    expect(observed).toEqual([scroller, scroller.firstElementChild]);

    resized();
    expect(scroller.dataset.fade).toBe("end");
    scroller.scrollLeft = 100;
    scroller.dispatchEvent(new Event("scroll"));
    expect(scroller.dataset.fade).toBe("start");
    size.scrollWidth = 200;
    scroller.scrollLeft = 0;
    resized();
    expect(scroller.dataset.fade).toBe("none");

    dispose();
    expect(disconnect).toHaveBeenCalled();
    size.scrollWidth = 300;
    scroller.dispatchEvent(new Event("scroll"));
    expect(scroller.dataset.fade).toBe("none");
  });
});

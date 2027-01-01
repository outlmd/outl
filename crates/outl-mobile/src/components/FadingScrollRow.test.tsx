import { createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

import { FadingScrollRow } from "./FadingScrollRow";

afterEach(() => {
  document.body.innerHTML = "";
  vi.unstubAllGlobals();
});

describe("<FadingScrollRow />", () => {
  it("follows scroll and resize, and stops on unmount", () => {
    let resized = () => {};
    const observed: Element[] = [];
    const disconnect = vi.fn();
    vi.stubGlobal("requestAnimationFrame", (callback: () => void) => (callback(), 1));
    vi.stubGlobal("cancelAnimationFrame", () => {});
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

  it("spreads the buttons to leave a peek, and shows a chevron per hidden side", () => {
    const rect = vi
      .spyOn(HTMLElement.prototype, "getBoundingClientRect")
      .mockImplementation(function (this: HTMLElement) {
        return { width: this.tagName === "BUTTON" ? 40 : 262 } as DOMRect;
      });
    const size = vi.spyOn(HTMLElement.prototype, "scrollWidth", "get").mockReturnValue(440);
    const client = vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(262);
    const [key, setKey] = createSignal("text");
    const host = document.body.appendChild(document.createElement("div"));
    const dispose = render(
      () => (
        <FadingScrollRow resetKey={key()}>
          {Array.from({ length: 10 }, () => (
            <button />
          ))}
        </FadingScrollRow>
      ),
      host,
    );
    const scroller = host.querySelector<HTMLElement>("[data-fade]")!;
    const content = scroller.firstElementChild as HTMLElement;
    const chevrons = () =>
      Array.from(host.querySelectorAll<HTMLElement>("[data-chevron]"), (c) => c.dataset.chevron);

    expect(content.style.columnGap).toBe("4.4px");
    expect(scroller.parentElement!.style.getPropertyValue("--strip-cut")).toBe("20px");
    expect(scroller.style.scrollSnapType).toBe("x mandatory");
    expect(chevrons()).toEqual(["end"]);

    scroller.scrollLeft = 50;
    scroller.dispatchEvent(new Event("scroll"));
    expect(chevrons()).toEqual(["start", "end"]);
    expect(host.querySelector("[data-chevron]")!.getAttribute("aria-hidden")).toBe("true");

    setKey("table");
    expect(scroller.scrollLeft).toBe(0);
    expect(chevrons()).toEqual(["end"]);

    dispose();
    rect.mockRestore();
    size.mockRestore();
    client.mockRestore();
  });
});

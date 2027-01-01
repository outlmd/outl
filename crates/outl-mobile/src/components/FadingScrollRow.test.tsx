import { createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

import { fadeMask } from "../lib/toolbar-strip";
import { FadingScrollRow } from "./FadingScrollRow";

afterEach(() => {
  document.body.innerHTML = "";
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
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

  /** Ten 40px buttons in a 262px strip, laid out from the inline gap. */
  function mountOverflowing() {
    vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (
      this: HTMLElement,
    ) {
      if (this.tagName !== "BUTTON") return { left: 0, width: 262 } as DOMRect;
      const content = this.parentElement!;
      const pitch = 40 + parseFloat(content.style.columnGap || "4");
      const index = Array.from(content.children).indexOf(this);
      return { left: index * pitch - content.parentElement!.scrollLeft, width: 40 } as DOMRect;
    });
    vi.spyOn(HTMLElement.prototype, "scrollWidth", "get").mockReturnValue(458);
    vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(262);
    const fired = vi.fn();
    const [key, setKey] = createSignal("text");
    const host = document.body.appendChild(document.createElement("div"));
    const dispose = render(
      () => (
        <FadingScrollRow resetKey={key()}>
          {Array.from({ length: 10 }, (_, i) => (
            <button onClick={() => fired(i)}>
              <span />
            </button>
          ))}
        </FadingScrollRow>
      ),
      host,
    );
    const scroller = host.querySelector<HTMLElement>("[data-fade]")!;
    const scrollTo = vi.fn();
    scroller.scrollTo = scrollTo;
    const tap = (index: number, detail = 1) =>
      scroller
        .querySelectorAll("button span")
        [index]!.dispatchEvent(new MouseEvent("click", { bubbles: true, detail }));
    return { scroller, setKey, fired, scrollTo, tap, dispose };
  }

  it("spreads the buttons to leave a peek, and masks only the hidden sides", () => {
    const { scroller, setKey, dispose } = mountOverflowing();
    const content = scroller.firstElementChild as HTMLElement;
    const mask = () => scroller.style.getPropertyValue("mask-image");

    expect(content.style.columnGap).toBe("6.4px");
    expect(scroller.dataset.fade).toBe("end");
    expect(mask()).toBe(fadeMask("end"));

    scroller.scrollLeft = 50;
    scroller.dispatchEvent(new Event("scroll"));
    expect(mask()).toBe(fadeMask("both"));

    setKey("table");
    expect(scroller.scrollLeft).toBe(0);
    expect(scroller.dataset.fade).toBe("end");
    dispose();
  });

  it("reveals a cut button on tap instead of firing it", () => {
    const { fired, scrollTo, tap, dispose } = mountOverflowing();

    tap(5);
    expect(fired).not.toHaveBeenCalled();
    // Its end lands just inside the fade: 232 + 40 + 32 - 262.
    expect(scrollTo).toHaveBeenCalledWith({ left: 42, behavior: "smooth" });

    tap(4);
    expect(fired).toHaveBeenCalledExactlyOnceWith(4);
    // Keyboard and screen reader activation always fires.
    tap(5, 0);
    expect(fired).toHaveBeenLastCalledWith(5);
    expect(scrollTo).toHaveBeenCalledOnce();
    dispose();
  });
});

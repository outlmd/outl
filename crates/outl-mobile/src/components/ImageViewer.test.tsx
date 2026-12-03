import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

import { ImageViewer } from "./ImageViewer";

function mount(onClose = vi.fn()) {
  const host = document.createElement("div");
  const rowClicks: string[] = [];
  document.body.appendChild(host);
  // The viewer is opened from inside a block row whose tap starts an
  // edit; Solid's delegated events climb out of a `<Portal>` back to
  // its host, so the row would see the viewer's taps unless it stops them.
  const dispose = render(
    () => (
      <div onClick={() => rowClicks.push("row")}>
        <ImageViewer src="https://example.com/a.png" alt="chart" onClose={onClose} />
      </div>
    ),
    host,
  );
  const stage = () =>
    document.querySelector('[data-testid="image-viewer-stage"]') as HTMLElement;
  const img = () =>
    document.querySelector('[data-testid="image-viewer"] img') as HTMLImageElement;
  return {
    onClose,
    rowClicks,
    stage,
    img,
    dispose: () => {
      dispose();
      host.remove();
    },
  };
}

function pointer(
  el: HTMLElement,
  type: string,
  pointerId: number,
  clientX: number,
  clientY: number,
) {
  el.dispatchEvent(
    new PointerEvent(type, { bubbles: true, pointerId, clientX, clientY }),
  );
}

afterEach(() => {
  document.body.innerHTML = "";
});

describe("ImageViewer", () => {
  it("shows the image full screen, as a modal dialog labelled by its alt", () => {
    const m = mount();
    const dialog = document.querySelector('[data-testid="image-viewer"]')!;
    expect(dialog.getAttribute("role")).toBe("dialog");
    expect(dialog.getAttribute("aria-modal")).toBe("true");
    expect(dialog.getAttribute("aria-label")).toBe("chart");
    expect(m.img().getAttribute("src")).toBe("https://example.com/a.png");
    m.dispose();
  });

  it("closes from the Close button without the tap reaching the row", () => {
    const m = mount();
    const close = document.querySelector(
      'button[aria-label="Close image"]',
    ) as HTMLButtonElement;
    close.click();
    expect(m.onClose).toHaveBeenCalledTimes(1);
    expect(m.rowClicks).toEqual([]);
    m.dispose();
  });

  it("closes on Escape", () => {
    const m = mount();
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    expect(m.onClose).toHaveBeenCalledTimes(1);
    m.dispose();
  });

  it("zooms the image when two fingers spread on it", () => {
    const m = mount();
    const s = m.stage();
    pointer(s, "pointerdown", 1, 90, 100);
    pointer(s, "pointerdown", 2, 110, 100);
    pointer(s, "pointermove", 1, 80, 100);
    pointer(s, "pointermove", 2, 120, 100);
    expect(m.img().style.transform).toContain("scale(2)");
    pointer(s, "pointerup", 1, 80, 100);
    pointer(s, "pointerup", 2, 120, 100);
    // Lifting the fingers keeps the zoom: the user is reading.
    expect(m.img().style.transform).toContain("scale(2)");
    expect(m.onClose).not.toHaveBeenCalled();
    m.dispose();
  });

  it("double tap zooms in, and a second double tap fits it again", () => {
    const m = mount();
    const s = m.stage();
    const tap = () => {
      pointer(s, "pointerdown", 1, 100, 100);
      pointer(s, "pointerup", 1, 100, 100);
    };
    tap();
    tap();
    expect(m.img().style.transform).not.toContain("scale(1)");
    tap();
    tap();
    expect(m.img().style.transform).toContain("scale(1)");
    expect(m.onClose).not.toHaveBeenCalled();
    m.dispose();
  });
});

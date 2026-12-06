import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { afterEach, describe, expect, it } from "vitest";

import { installStreamPin, needsReveal, pinOffset, readStreamPin, STREAM_PIN_VAR, STREAM_SCROLLER_CLASS, syncStreamPin } from "./pin";

function scroller(unitHeight: number | null): HTMLElement {
  const root = document.createElement("div");
  if (unitHeight !== null) {
    const unit = document.createElement("div");
    unit.setAttribute("data-stream-pin", "");
    unit.getBoundingClientRect = () => ({ height: unitHeight }) as DOMRect;
    root.append(unit);
  }
  return root;
}

afterEach(() => (document.body.innerHTML = ""));

describe("pinOffset", () => {
  it("rounds a fractional height up so no sliver of row shows", () => {
    expect(pinOffset(112.2)).toBe(113);
    expect(pinOffset(64)).toBe(64);
  });
  it("is zero for nothing measurable", () => {
    expect(pinOffset(0)).toBe(0);
    expect(pinOffset(-4)).toBe(0);
    expect(pinOffset(Number.NaN)).toBe(0);
  });
});

describe("installStreamPin", () => {
  it("marks the scroller and publishes the measured heading height", () => {
    const root = scroller(112.5);
    const off = installStreamPin(root);
    expect(root.classList.contains(STREAM_SCROLLER_CLASS)).toBe(true);
    expect(root.style.getPropertyValue(STREAM_PIN_VAR)).toBe("113px");
    off();
    expect(root.classList.contains(STREAM_SCROLLER_CLASS)).toBe(false);
    expect(root.style.getPropertyValue(STREAM_PIN_VAR)).toBe("");
  });

  it("follows the heading when it changes height", () => {
    const root = scroller(60);
    installStreamPin(root);
    root.querySelector<HTMLElement>("[data-stream-pin]")!.getBoundingClientRect = () => ({ height: 80 }) as DOMRect;
    syncStreamPin(root);
    expect(root.style.getPropertyValue(STREAM_PIN_VAR)).toBe("80px");
  });

  it("publishes 0px while no day is mounted", () => {
    const root = scroller(null);
    installStreamPin(root);
    expect(root.style.getPropertyValue(STREAM_PIN_VAR)).toBe("0px");
  });
});

describe("needsReveal", () => {
  const box = { top: 100, bottom: 700 };
  it("hides a row fully under the pin", () => {
    expect(needsReveal({ top: 110, bottom: 140 }, box, 110)).toBe(true);
  });
  it("hides a row half under the pin", () => {
    expect(needsReveal({ top: 190, bottom: 230 }, box, 110)).toBe(true);
  });
  it("shows a row that clears the pin", () => {
    expect(needsReveal({ top: 220, bottom: 250 }, box, 110)).toBe(false);
  });
  it("hides a row below the box", () => {
    expect(needsReveal({ top: 710, bottom: 740 }, box, 110)).toBe(true);
  });
  it("without a pin only a row wholly above the box is hidden", () => {
    expect(needsReveal({ top: 90, bottom: 130 }, box, 0)).toBe(false);
    expect(needsReveal({ top: 40, bottom: 90 }, box, 0)).toBe(true);
  });
});

describe("readStreamPin", () => {
  it("reads the published height and is 0 when absent", () => {
    const root = scroller(80);
    expect(readStreamPin(root)).toBe(0);
    installStreamPin(root);
    expect(readStreamPin(root)).toBe(80);
    expect(readStreamPin(null)).toBe(0);
  });
});

describe("polish/styles.css", () => {
  const css = readFileSync(resolve(__dirname, "../polish/styles.css"), "utf8");
  const rule = (selector: string) => {
    const at = css.indexOf(`${selector} {`);
    expect(at, `${selector} rule exists`).toBeGreaterThanOrEqual(0);
    return css.slice(at, css.indexOf("}", at));
  };

  it("pins the heading: sticky at the top, opaque on the page token, between rows and popovers", () => {
    const body = rule(".outl-stream-pin");
    expect(body).toMatch(/position:\s*sticky/);
    expect(body).toMatch(/top:\s*0/);
    expect(body).toContain("background: var(--color-outl-bg)");
    expect(body).not.toMatch(/#[0-9a-fA-F]{3,8}\b/);
    const z = Number(/z-index:\s*(\d+)/.exec(body)?.[1]);
    expect(z).toBeGreaterThan(10);
    expect(z).toBeLessThan(30);
  });

  it("keeps revealed rows below the heading through the measured variable", () => {
    const at = css.indexOf(".outl-stream-scroller [data-block-id]");
    expect(at).toBeGreaterThanOrEqual(0);
    const body = css.slice(at, css.indexOf("}", at));
    expect(body).toContain("scroll-margin-top: calc(var(--outl-stream-pin, 0px)");
  });
});

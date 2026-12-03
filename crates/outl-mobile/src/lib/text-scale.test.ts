import { beforeEach, describe, expect, it, vi } from "vitest";

import {
  applyTextScale,
  CHROME_MAX,
  CONTENT_MAX,
  CONTENT_MIN,
  installTextScale,
  onTextScaleChange,
  parseTextScale,
  type TextScaleGlobals,
} from "./text-scale";

const css = (name: string) => document.documentElement.style.getPropertyValue(name);
const type = () => css("--outl-type-scale");
const chrome = () => css("--outl-chrome-scale");

beforeEach(() => {
  document.documentElement.removeAttribute("style");
});

describe("parseTextScale", () => {
  it("accepts the object iOS pushes and the JSON string Android returns", () => {
    expect(parseTextScale({ scale: 1.235 })).toBe(1.235);
    expect(parseTextScale('{"scale":1.3}')).toBe(1.3);
  });

  it("accepts a bare number", () => {
    expect(parseTextScale(0.9)).toBe(0.9);
  });

  it("rounds to three places", () => {
    expect(parseTextScale({ scale: 14 / 17 })).toBe(0.824);
  });

  it("refuses anything that is not a positive finite ratio", () => {
    for (const raw of [
      null,
      undefined,
      "not json",
      "{}",
      { scale: 0 },
      { scale: -1 },
      { scale: Number.NaN },
      { scale: Number.POSITIVE_INFINITY },
      { scale: "1.2" },
      [],
    ]) {
      expect(parseTextScale(raw), JSON.stringify(raw)).toBeUndefined();
    }
  });
});

describe("applyTextScale", () => {
  it("tells subscribers only when the effective size changes", () => {
    const seen = vi.fn();
    const off = onTextScaleChange(seen);
    applyTextScale(1.2);
    applyTextScale(1.2);
    applyTextScale(5);
    applyTextScale(6); // still clamped to the same content size
    applyTextScale(undefined);
    off();
    applyTextScale(1.4);
    expect(seen).toHaveBeenCalledTimes(3);
  });

  it("writes the default size as 1 on both properties", () => {
    applyTextScale(1);
    expect(type()).toBe("1");
    expect(chrome()).toBe("1");
  });

  it("follows a larger size, and caps the chrome at 1.3", () => {
    applyTextScale(1.6);
    expect(type()).toBe("1.6");
    expect(chrome()).toBe(String(CHROME_MAX));
  });

  it("clamps the content to the range the layout holds", () => {
    // AX5 is roughly 53pt body over 17: past what a row can wrap into.
    applyTextScale(3.1);
    expect(type()).toBe(String(CONTENT_MAX));
    expect(chrome()).toBe(String(CHROME_MAX));

    applyTextScale(0.5);
    expect(type()).toBe(String(CONTENT_MIN));
    expect(chrome()).toBe(String(CONTENT_MIN));
  });

  it("keeps xSmall (14pt body) above the floor", () => {
    applyTextScale(parseTextScale({ scale: 14 / 17 }));
    expect(type()).toBe("0.824");
    expect(chrome()).toBe("0.824");
  });

  it("clears both properties when there is no usable value", () => {
    applyTextScale(1.4);
    applyTextScale(undefined);
    expect(type()).toBe("");
    expect(chrome()).toBe("");
  });
});

describe("installTextScale", () => {
  const win = () => window as Window & TextScaleGlobals;

  beforeEach(() => {
    delete win().__outlTextScale;
    delete win().__outlApplyTextScale;
    delete win().OutlTextScale;
    delete win().webkit;
  });

  it("applies a value native pushed before the app booted", () => {
    win().__outlTextScale = { scale: 1.2 };
    installTextScale();
    expect(type()).toBe("1.2");
  });

  it("reads the Android interface when nothing was pushed", () => {
    win().OutlTextScale = { get: () => '{"scale":2.4}' };
    installTextScale();
    expect(type()).toBe("2");
    expect(chrome()).toBe("1.3");
  });

  it("asks iOS through its own handler and applies the reply", () => {
    const postMessage = vi.fn(() => win().__outlApplyTextScale?.({ scale: 1.1 }));
    win().webkit = { messageHandlers: { outlTextScale: { postMessage } } };
    installTextScale();
    expect(postMessage).toHaveBeenCalledOnce();
    expect(type()).toBe("1.1");
  });

  it("follows the user changing the size while the app runs", () => {
    installTextScale();
    win().__outlApplyTextScale?.({ scale: 1.5 });
    expect(type()).toBe("1.5");
  });

  it("leaves :root alone in a browser", () => {
    installTextScale();
    expect(document.documentElement.getAttribute("style") ?? "").toBe("");
  });
});

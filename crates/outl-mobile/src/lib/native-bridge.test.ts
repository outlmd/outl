import { beforeEach, describe, expect, it, vi } from "vitest";

import { installNativeBridge, postToNative, type NativeBridgeGlobals } from "./native-bridge";

type Win = Window & NativeBridgeGlobals<"Probe">;
const win = () => window as unknown as Win;

beforeEach(() => {
  delete win().__outlProbe;
  delete win().__outlApplyProbe;
  delete win().OutlProbe;
  delete win().webkit;
});

describe("installNativeBridge", () => {
  it("applies a value native pushed before the app booted", () => {
    const apply = vi.fn();
    win().__outlProbe = { a: 1 };
    installNativeBridge("Probe", apply);
    expect(apply).toHaveBeenCalledExactlyOnceWith({ a: 1 });
  });

  it("reads the Android interface when nothing was pushed", () => {
    const apply = vi.fn();
    win().OutlProbe = { get: () => '{"a":2}' };
    installNativeBridge("Probe", apply);
    expect(apply).toHaveBeenCalledExactlyOnceWith('{"a":2}');
  });

  it("survives an Android interface that throws", () => {
    const apply = vi.fn();
    win().OutlProbe = {
      get: () => {
        throw new Error("gone");
      },
    };
    expect(() => installNativeBridge("Probe", apply)).not.toThrow();
    expect(apply).not.toHaveBeenCalled();
  });

  it("asks iOS to push through the handler named after the bridge", () => {
    const apply = vi.fn();
    const postMessage = vi.fn(() => win().__outlApplyProbe?.({ a: 3 }));
    win().webkit = { messageHandlers: { outlProbe: { postMessage } } };
    installNativeBridge("Probe", apply);
    expect(postMessage).toHaveBeenCalledOnce();
    expect(apply).toHaveBeenCalledExactlyOnceWith({ a: 3 });
  });

  it("does not ask another bridge's iOS handler", () => {
    const other = vi.fn();
    win().webkit = { messageHandlers: { outlSomethingElse: { postMessage: other } } };
    installNativeBridge("Probe", vi.fn());
    expect(other).not.toHaveBeenCalled();
  });

  it("follows later pushes and remembers the last one", () => {
    const apply = vi.fn();
    installNativeBridge("Probe", apply);
    win().__outlApplyProbe?.({ a: 4 });
    expect(apply).toHaveBeenLastCalledWith({ a: 4 });
    expect(win().__outlProbe).toEqual({ a: 4 });
  });

  it("does nothing when there is no native side", () => {
    const apply = vi.fn();
    installNativeBridge("Probe", apply);
    expect(apply).not.toHaveBeenCalled();
  });
});

/**
 * The other direction: the page asking native to do something (present
 * a menu), as opposed to native publishing a value. Same names, so the
 * Swift and Kotlin sides find both halves of one bridge in one place.
 */
describe("postToNative", () => {
  type PostWin = Window & {
    webkit?: { messageHandlers?: Record<string, { postMessage?: (m: unknown) => void }> };
    OutlProbe?: { post?: (json: string) => void };
  };
  const pwin = () => window as unknown as PostWin;

  it("posts the payload to iOS's handler named after the bridge", () => {
    const postMessage = vi.fn();
    pwin().webkit = { messageHandlers: { outlProbe: { postMessage } } };
    expect(postToNative("Probe", { a: 1 })).toBe(true);
    expect(postMessage).toHaveBeenCalledExactlyOnceWith({ a: 1 });
  });

  it("hands Android's interface the payload as JSON", () => {
    const post = vi.fn();
    pwin().OutlProbe = { post };
    expect(postToNative("Probe", { a: 2 })).toBe(true);
    expect(post).toHaveBeenCalledExactlyOnceWith('{"a":2}');
  });

  it("is false when there is no native side, so the caller can fall back", () => {
    expect(postToNative("Probe", { a: 3 })).toBe(false);
  });

  it("is false when native throws, rather than throwing", () => {
    pwin().webkit = {
      messageHandlers: {
        outlProbe: {
          postMessage: () => {
            throw new Error("gone");
          },
        },
      },
    };
    expect(postToNative("Probe", { a: 4 })).toBe(false);
  });
});

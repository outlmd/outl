import { describe, expect, it, vi } from "vitest";

import { PAGE_VIEW_CSP_META } from "./page-view-csp";
import { guardPageViewFrame, PAGE_VIEW_BLOCKED_DOC } from "./page-view-frame";

const load = (f: HTMLIFrameElement) => f.dispatchEvent(new Event("load"));

function setup() {
  const frame = document.createElement("iframe");
  frame.setAttribute("srcdoc", "<p>a</p>");
  const onEscape = vi.fn();
  const dispose = guardPageViewFrame(frame, { onEscape });
  return { frame, onEscape, dispose };
}

describe("guardPageViewFrame", () => {
  it("accepts the first load", () => {
    const { frame, onEscape } = setup();
    load(frame);
    expect(frame.getAttribute("srcdoc")).toBe("<p>a</p>");
    expect(onEscape).not.toHaveBeenCalled();
  });

  it("restores the srcdoc on a second load, and accepts the restore's own load", () => {
    const { frame, onEscape } = setup();
    load(frame);
    const set = vi.spyOn(frame, "setAttribute");
    load(frame);
    expect(set).toHaveBeenCalledWith("srcdoc", "<p>a</p>");
    expect(onEscape).toHaveBeenCalledWith("restored");
    load(frame); // the restore itself
    expect(onEscape).toHaveBeenCalledTimes(1);
  });

  it("swaps in a script-free notice on a repeated escape", () => {
    const { frame, onEscape } = setup();
    load(frame);
    load(frame);
    load(frame);
    load(frame);
    expect(onEscape).toHaveBeenLastCalledWith("blocked");
    expect(frame.getAttribute("srcdoc")).toBe(PAGE_VIEW_BLOCKED_DOC);
    expect(PAGE_VIEW_BLOCKED_DOC.startsWith(PAGE_VIEW_CSP_META)).toBe(true);
    expect(PAGE_VIEW_BLOCKED_DOC).not.toContain("<script");
  });

  it("accepts a new srcdoc from the host and resets the restore budget", () => {
    const { frame, onEscape } = setup();
    load(frame);
    load(frame);
    load(frame);
    frame.setAttribute("srcdoc", "<p>b</p>");
    load(frame);
    expect(onEscape).toHaveBeenCalledTimes(1);
    load(frame);
    expect(onEscape).toHaveBeenCalledTimes(2);
    expect(onEscape).toHaveBeenLastCalledWith("restored");
    expect(frame.getAttribute("srcdoc")).toBe("<p>b</p>");
  });

  it("does nothing after the disposer runs", () => {
    const { frame, onEscape, dispose } = setup();
    load(frame);
    dispose();
    load(frame);
    expect(onEscape).not.toHaveBeenCalled();
  });
});

/**
 * `g b` (`Action::OpenBlockRefs`) opens the popover for the selected
 * block, and says why when there is nothing to open.
 */
import { afterEach, describe, expect, it, vi } from "vitest";

import { buildHandlers } from "./action-handlers";
import { closeBlockRefs, openBlockId } from "./block-refs";
import { setAppState } from "./store";

afterEach(() => {
  if (openBlockId()) closeBlockRefs(openBlockId()!);
  setAppState({ selectedBlockId: null, blockRefCounts: {} } as never);
});

describe("OpenBlockRefs", () => {
  it("opens the popover on the selected block when it is cited", () => {
    setAppState({ selectedBlockId: "a", blockRefCounts: { a: 3 } } as never);
    const setError = vi.fn();
    buildHandlers({ applyView: () => {}, setError }).OpenBlockRefs?.();
    expect(openBlockId()).toBe("a");
    expect(setError).not.toHaveBeenCalled();
  });

  it("nudges instead of opening when nothing cites the block", () => {
    setAppState({ selectedBlockId: "a", blockRefCounts: {} } as never);
    const setError = vi.fn();
    buildHandlers({ applyView: () => {}, setError }).OpenBlockRefs?.();
    expect(openBlockId()).toBeNull();
    expect(setError).toHaveBeenCalledWith("No block cites this one");
  });

  it("asks for a selection when there is none", () => {
    setAppState({ selectedBlockId: null } as never);
    const setError = vi.fn();
    buildHandlers({ applyView: () => {}, setError }).OpenBlockRefs?.();
    expect(openBlockId()).toBeNull();
    expect(setError).toHaveBeenCalledTimes(1);
  });
});

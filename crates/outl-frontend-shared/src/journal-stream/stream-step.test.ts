import { describe, expect, it, vi } from "vitest";
import { streamStep } from "./stream-step";

describe("streamStep", () => {
  // Newest first, the order Rust hands back. Slugs are deliberately not
  // dates: the lookup must never parse them.
  const slugs = ["anchor", "gap-2", "gap-5", "oldest"];

  it("older moves down the list, newer moves up", () => {
    expect(streamStep(slugs, "anchor", "older")).toBe("gap-2");
    expect(streamStep(slugs, "gap-5", "newer")).toBe("gap-2");
  });

  it("stops at both ends", () => {
    expect(streamStep(slugs, "oldest", "older")).toBeNull();
    expect(streamStep(slugs, "anchor", "newer")).toBeNull();
  });

  it("returns null when the focused day is not in the list", () => {
    expect(streamStep(slugs, "missing", "older")).toBeNull();
    expect(streamStep([], "anchor", "older")).toBeNull();
  });

  it("stream_step_never_computes_dates", () => {
    const date = vi.spyOn(globalThis, "Date").mockImplementation(() => {
      throw new Error("streamStep must not touch Date");
    });
    try {
      expect(streamStep(["2026-12-05", "2026-12-01"], "2026-12-05", "older")).toBe("2026-12-01");
    } finally {
      date.mockRestore();
    }
  });
});

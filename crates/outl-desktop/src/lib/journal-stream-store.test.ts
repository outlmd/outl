import { describe, expect, it } from "vitest";

import { readStreamPreference, STREAM_PREF_KEY } from "./journal-stream-store";

function fake(value: string | null) {
  return { getItem: (k: string) => (k === STREAM_PREF_KEY ? value : null), setItem: () => {} };
}

describe("stream preference", () => {
  it("is on by default", () => {
    expect(readStreamPreference(fake(null))).toBe(true);
    expect(readStreamPreference(null)).toBe(true);
  });
  it("only an explicit false turns it off", () => {
    expect(readStreamPreference(fake("false"))).toBe(false);
    expect(readStreamPreference(fake("true"))).toBe(true);
    expect(readStreamPreference(fake("garbage"))).toBe(true);
  });
});

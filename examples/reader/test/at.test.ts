import { describe, expect, test } from "bun:test";
import { formatAt, parseAt } from "../src/at";

describe("at::", () => {
  test("a paragraph and a range round-trip", () => {
    for (const raw of ["0", "12", "12:40-118", "0:0-1", "1000000"]) {
      const at = parseAt(raw);
      expect(at).not.toBeNull();
      expect(formatAt(at!)).toBe(raw);
    }
  });

  test("parses the fields", () => {
    expect(parseAt("12")).toEqual({ para: 12 });
    expect(parseAt("12:40-118")).toEqual({ para: 12, start: 40, end: 118 });
    expect(parseAt("  7  ")).toEqual({ para: 7 });
  });

  test("rejects anything that is not a position", () => {
    for (const raw of [
      "",
      " ",
      "abc",
      "-1",
      "1.5",
      "1:2",
      "1:2-",
      "1:-3",
      "1:2-3-4",
      "12:40:118",
      "0x10",
      "1 2",
      "٣",
    ]) {
      expect(parseAt(raw)).toBeNull();
    }
    expect(parseAt(undefined)).toBeNull();
    expect(parseAt(null)).toBeNull();
    expect(parseAt(12 as unknown as string)).toBeNull();
  });

  test("rejects huge numbers", () => {
    expect(parseAt("1000001")).toBeNull();
    expect(parseAt("99999999")).toBeNull();
    expect(parseAt("1:0-1000001")).toBeNull();
    expect(parseAt("9".repeat(400))).toBeNull();
  });

  test("a range needs start before end", () => {
    expect(parseAt("3:10-10")).toBeNull();
    expect(parseAt("3:11-10")).toBeNull();
    expect(parseAt("3:9-10")).toEqual({ para: 3, start: 9, end: 10 });
  });
});

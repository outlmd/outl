import { describe, expect, it } from "vitest";

import type { InlineToken } from "../api/types";
import { splitHeading, stripHeadingFromTokens } from "./heading";

const plain = (value: string): InlineToken => ({ kind: "plain", value });

describe("splitHeading", () => {
  it.each([1, 2, 3, 4, 5, 6])("reads level %i", (level) => {
    expect(splitHeading(`${"#".repeat(level)} Title`)).toEqual({
      level,
      body: "Title",
    });
  });

  it("takes exactly one space, and accepts an empty body", () => {
    expect(splitHeading("#  two")).toEqual({ level: 1, body: " two" });
    expect(splitHeading("# ")).toEqual({ level: 1, body: "" });
  });

  it.each(["#", "#tag", "####### x", " # x", "see # x", "#\tx", ""])(
    "leaves %j alone",
    (text) => {
      expect(splitHeading(text)).toEqual({ level: null, body: text });
    },
  );
});

describe("stripHeadingFromTokens", () => {
  it("strips the first plain token only", () => {
    const tokens = [plain("## see "), plain("# not this")];
    expect(stripHeadingFromTokens(tokens)).toEqual([
      plain("see "),
      plain("# not this"),
    ]);
    expect(tokens[0]).toEqual(plain("## see "));
  });

  it("drops a token the strip leaves empty", () => {
    const ref: InlineToken = { kind: "ref", value: "page" };
    expect(stripHeadingFromTokens([plain("# "), ref])).toEqual([ref]);
    expect(stripHeadingFromTokens([plain("# ")])).toEqual([]);
  });

  it.each<[string, InlineToken[]]>([
    ["an empty list", []],
    ["plain text", [plain("Title")]],
    ["a leading tag", [{ kind: "tag", value: "tag" }, plain("# x")]],
  ])("returns the same array for %s", (_, tokens) => {
    expect(stripHeadingFromTokens(tokens)).toBe(tokens);
  });
});

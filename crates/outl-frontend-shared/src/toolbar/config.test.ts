import { beforeEach, describe, expect, it } from "vitest";
import { CONFIG_STORAGE_KEY, parseConfig, readConfigFromStore } from "./config";

const empty = { version: 1, contexts: {} };

describe("parseConfig", () => {
  it.each([null, "", "{", "[]", "null", '{"version":2,"contexts":{}}', '{"version":1}'])(
    "yields the empty config for %j",
    (raw) => {
      expect(parseConfig(raw)).toEqual(empty);
    },
  );

  it("drops a malformed context and non-string or repeated ids", () => {
    const raw = JSON.stringify({
      version: 1,
      contexts: {
        text: { order: "bold", hidden: [] },
        code: { order: ["undo", 3, "undo", "later:thing"], hidden: [null, "redo"] },
        other: { order: [], hidden: [] },
      },
    });
    expect(parseConfig(raw).contexts).toEqual({
      code: { order: ["undo", "later:thing"], hidden: ["redo"] },
    });
  });
});

describe("readConfigFromStore", () => {
  beforeEach(() => localStorage.clear());

  it("reads the stored blob", () => {
    const config = { version: 1, contexts: { table: { order: ["bold"], hidden: [] } } };
    localStorage.setItem(CONFIG_STORAGE_KEY, JSON.stringify(config));
    expect(readConfigFromStore()).toEqual(config);
  });
});

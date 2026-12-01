/**
 * The page property band's pure half: what the summary line says, what
 * a hint means, and the device preference. Visibility of internal keys
 * is `propertyChips`'s call and these tests only confirm it still holds
 * through the summary.
 */

import { describe, expect, it } from "vitest";

import {
  BAND_KEY,
  createBandPreference,
  isTruthyValue,
  pagePropertySummary,
  propertyHint,
  splitTags,
} from "./page-property-band";

const TITLE = "Shipping outl 0.9";

/** A realistic blog page: dialect keys, alpha-sorted like the backend. */
const BLOG: Array<readonly [string, string]> = [
  ["author", "Avelino"],
  ["date", "2026-11-28"],
  [
    "description",
    "What changed in 0.9: the page header, the sync census, and a quieter property band that no longer pushes the outline down.",
  ],
  ["draft", "false"],
  ["series", "Release notes"],
  ["tags", "rust, crdt, local-first, outliner, sync, iroh, tauri, solid"],
  ["title", TITLE],
  ["url", "https://outl.app/blog/shipping-outl-0-9"],
];

describe("pagePropertySummary", () => {
  it("leads with date, url and a tag count, and counts the rest as overflow", () => {
    const s = pagePropertySummary(BLOG, TITLE);
    expect(s.items.map((i) => i.label)).toEqual([
      "2026-11-28",
      "https://outl.app/blog/shipping-outl-0-9",
      "8 tags",
    ]);
    // author, description, series — draft:: false and the copied title are omitted.
    expect(s.overflow).toBe(3);
  });

  it("keeps the key so the line can say it on hover", () => {
    const s = pagePropertySummary(BLOG, TITLE);
    expect(s.items.map((i) => i.key)).toEqual(["date", "url", "tags"]);
  });

  it("says `1 tag` for a single tag", () => {
    const s = pagePropertySummary([["tags", "rust"]], TITLE);
    expect(s.items[0].label).toBe("1 tag");
  });

  it("shows a truthy draft and a title that differs from the heading", () => {
    const s = pagePropertySummary(
      [
        ["draft", "yes"],
        ["title", "A different title"],
      ],
      TITLE,
    );
    expect(s.items.map((i) => i.key).sort()).toEqual(["draft", "title"]);
  });

  it("omits a title that copies the heading, ignoring case and padding", () => {
    const s = pagePropertySummary([["title", `  ${TITLE.toUpperCase()} `]], TITLE);
    expect(s.items).toEqual([]);
    expect(s.overflow).toBe(0);
  });

  it("never lists internal keys or import stamps", () => {
    const s = pagePropertySummary(
      [
        ["collapsed", "true"],
        ["created", "2024-01-02T10:00:00Z"],
        ["from-template", "weekly"],
        ["id", "01HZ"],
        ["roam-uid", "abc"],
      ],
      TITLE,
    );
    expect(s.items).toEqual([]);
    expect(s.overflow).toBe(0);
  });

  it("keeps a `created::` that is prose, not a stamp", () => {
    const s = pagePropertySummary([["created", "by Roberta"]], TITLE);
    expect(s.items.map((i) => i.label)).toEqual(["by Roberta"]);
  });

  it("respects the limit", () => {
    const s = pagePropertySummary(BLOG, TITLE, 2);
    expect(s.items).toHaveLength(2);
    expect(s.overflow).toBe(4);
  });
});

describe("splitTags", () => {
  it("splits on commas, trims and drops empties", () => {
    expect(splitTags(" a, b ,,c ")).toEqual(["a", "b", "c"]);
  });

  it("does not split inside a [[ref]]", () => {
    expect(splitTags("[[a, b]], c")).toEqual(["[[a, b]]", "c"]);
  });

  it("is empty for an empty value", () => {
    expect(splitTags("  ")).toEqual([]);
  });

  it("splits on whitespace, the shape outl's importers write", () => {
    expect(splitTags("#book #fiction  #2024\t#todo")).toEqual(["#book", "#fiction", "#2024", "#todo"]);
    expect(splitTags("a, b c")).toEqual(["a", "b", "c"]);
  });

  it("keeps a multi-word [[ref]] whole, with or without #", () => {
    expect(splitTags("#rust [[local first]] #[[two words]]")).toEqual([
      "#rust",
      "[[local first]]",
      "#[[two words]]",
    ]);
  });
});

describe("pagePropertySummary, empty and space-separated values", () => {
  it("counts space-separated tags", () => {
    const s = pagePropertySummary([["tags", "#book #fiction #2024 #todo"]], "X");
    expect(s.items).toEqual([{ key: "tags", label: "4 tags" }]);
  });

  it("leaves a bare key:: out of the summary instead of a blank slot", () => {
    const s = pagePropertySummary(
      [
        ["owner", "bob"],
        ["status", ""],
        ["tags", " "],
        ["zeta", "z"],
      ],
      "X",
    );
    expect(s.items.map((i) => i.key)).toEqual(["owner", "zeta"]);
    expect(s.overflow).toBe(0);
  });
});

describe("isTruthyValue", () => {
  it.each([
    ["true", true],
    ["TRUE", true],
    [" yes ", true],
    ["1", true],
    ["On", true],
    ["false", false],
    ["no", false],
    ["0", false],
    ["off", false],
    ["", false],
    ["truthy", false],
  ])("%j -> %s", (value, expected) => {
    expect(isTruthyValue(value)).toBe(expected);
  });
});

describe("propertyHint", () => {
  it("is decided by key and, for draft, by value", () => {
    expect(propertyHint("tags", "a, b")).toBe("tags");
    expect(propertyHint("Tags", "a")).toBe("tags");
    expect(propertyHint("url", "https://x.y")).toBe("url");
    expect(propertyHint("draft", "true")).toBe("draft");
    expect(propertyHint("draft", "false")).toBe("plain");
    expect(propertyHint("author", "A")).toBe("plain");
  });
});

describe("createBandPreference", () => {
  function memory(initial?: string) {
    const data = new Map<string, string>();
    if (initial !== undefined) data.set(BAND_KEY, initial);
    return {
      data,
      getItem: (k: string) => data.get(k) ?? null,
      setItem: (k: string, v: string) => void data.set(k, v),
    };
  }

  it("defaults to collapsed", () => {
    expect(createBandPreference(memory()).expanded()).toBe(false);
  });

  it("reads a saved `on`", () => {
    expect(createBandPreference(memory("on")).expanded()).toBe(true);
  });

  it("writes on change", () => {
    const store = memory();
    const pref = createBandPreference(store);
    pref.set(true);
    expect(store.data.get(BAND_KEY)).toBe("on");
    pref.toggle();
    expect(pref.expanded()).toBe(false);
    expect(store.data.get(BAND_KEY)).toBe("off");
  });

  it("survives a storage that throws", () => {
    const pref = createBandPreference({
      getItem: () => {
        throw new Error("locked");
      },
      setItem: () => {
        throw new Error("full");
      },
    });
    expect(pref.expanded()).toBe(false);
    pref.set(true);
    expect(pref.expanded()).toBe(true);
  });

  it("works with no storage at all", () => {
    const pref = createBandPreference(null);
    pref.toggle();
    expect(pref.expanded()).toBe(true);
  });
});

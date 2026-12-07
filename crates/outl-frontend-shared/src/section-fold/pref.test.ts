import { afterEach, describe, expect, it } from "vitest";

import {
  SECTION_FOLD_DEFAULTS,
  SECTION_FOLD_KEYS,
  readSectionFolds,
  sectionFolded,
  setSectionFolded,
  toggleSectionFolded,
  type FoldableSection,
} from "./pref";

const memory = (initial: Partial<Record<FoldableSection, string>> = {}) => {
  const map = new Map<string, string>();
  for (const [section, value] of Object.entries(initial)) {
    map.set(SECTION_FOLD_KEYS[section as FoldableSection], value as string);
  }
  return {
    getItem: (k: string) => map.get(k) ?? null,
    setItem: (k: string, v: string) => void map.set(k, v),
    map,
  };
};

afterEach(() => {
  for (const section of Object.keys(SECTION_FOLD_DEFAULTS) as FoldableSection[]) {
    setSectionFolded(section, SECTION_FOLD_DEFAULTS[section], null);
  }
});

describe("section fold preference", () => {
  it("defaults_open_backlinks_and_nested_and_fold_mentions", () => {
    expect(readSectionFolds(memory())).toEqual({
      backlinks: false,
      "nested-pages": false,
      "namespace-mentions": true,
    });
    expect(sectionFolded("backlinks")).toBe(false);
    expect(sectionFolded("namespace-mentions")).toBe(true);
  });

  it("a_stored_value_overrides_the_default_and_garbage_reads_as_default", () => {
    const folds = readSectionFolds(
      memory({ backlinks: "true", "namespace-mentions": "false", "nested-pages": "garbage" }),
    );
    expect(folds.backlinks).toBe(true);
    expect(folds["namespace-mentions"]).toBe(false);
    expect(folds["nested-pages"]).toBe(false);
  });

  it("the_setter_persists_and_flips_the_signal", () => {
    const store = memory();
    setSectionFolded("backlinks", true, store);
    expect(sectionFolded("backlinks")).toBe(true);
    expect(store.map.get(SECTION_FOLD_KEYS.backlinks)).toBe("true");
    expect(readSectionFolds(store).backlinks).toBe(true);
  });

  it("a_throwing_store_costs_persistence_never_the_fold", () => {
    const boom = {
      getItem: () => {
        throw new Error("locked");
      },
      setItem: () => {
        throw new Error("full");
      },
    };
    expect(readSectionFolds(boom)).toEqual(SECTION_FOLD_DEFAULTS);
    expect(() => setSectionFolded("backlinks", true, boom)).not.toThrow();
    expect(sectionFolded("backlinks")).toBe(true);
  });

  it("sections_fold_independently", () => {
    setSectionFolded("backlinks", true, null);
    expect(sectionFolded("backlinks")).toBe(true);
    expect(sectionFolded("nested-pages")).toBe(false);
    expect(sectionFolded("namespace-mentions")).toBe(true);
  });

  it("toggle_returns_the_new_state", () => {
    const store = memory();
    expect(toggleSectionFolded("nested-pages", store)).toBe(true);
    expect(sectionFolded("nested-pages")).toBe(true);
    expect(toggleSectionFolded("nested-pages", store)).toBe(false);
    expect(store.map.get(SECTION_FOLD_KEYS["nested-pages"])).toBe("false");
  });
});

import { describe, expect, it } from "vitest";

import { filterRegistryItems, registryInstallBlocked } from "./commands-plugins";
import type { RegistryItem } from "./plugins";

const item = (over: Partial<RegistryItem>): RegistryItem => ({
  id: "x",
  name: "X",
  description: "",
  author: null,
  category: null,
  capabilities: [],
  permissions: [],
  latest: null,
  installed: false,
  enabled: false,
  compatible: true,
  incompatible_reason: null,
  paused: null,
  ...over,
});

const ITEMS = [
  item({ id: "calendar-sync", name: "Calendar Sync", description: "Mirror events", category: "Integrations", capabilities: ["network"] }),
  item({ id: "word-count", name: "Word Count", description: "Counts words" }),
];

describe("filterRegistryItems", () => {
  it("matches words across fields in any order", () => {
    expect(filterRegistryItems(ITEMS, "network calendar").map((i) => i.id)).toEqual(["calendar-sync"]);
    expect(filterRegistryItems(ITEMS, "integrations events").map((i) => i.id)).toEqual(["calendar-sync"]);
  });
  it("ignores case", () => {
    expect(filterRegistryItems(ITEMS, "WORD COUNT").map((i) => i.id)).toEqual(["word-count"]);
  });
  it("empty query returns every item", () => {
    expect(filterRegistryItems(ITEMS, "  ")).toHaveLength(2);
  });
  it("requires every word", () => {
    expect(filterRegistryItems(ITEMS, "calendar words")).toEqual([]);
  });
});

describe("registryInstallBlocked", () => {
  const blocked = { compatible: false, incompatible_reason: "unknown capability page-view" };

  it("gives the reason for an incompatible row that is not installed", () => {
    expect(registryInstallBlocked(item(blocked))).toBe("unknown capability page-view");
  });

  it("lets a compatible row through", () => {
    expect(registryInstallBlocked(item({}))).toBeNull();
  });

  it("never blocks a row that is already installed, so manage controls keep working", () => {
    expect(registryInstallBlocked(item({ ...blocked, installed: true }))).toBeNull();
  });

  it("still blocks when the backend gave no reason", () => {
    expect(registryInstallBlocked(item({ compatible: false }))).toBe("unknown requirement");
  });
});

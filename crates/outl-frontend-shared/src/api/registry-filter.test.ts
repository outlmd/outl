import { describe, expect, it } from "vitest";

import { browseRegistryItems, filterRegistryItems, registryInstallBlocked, registryUpdate } from "./commands-plugins";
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
  installed_version: null,
  update: null,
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

describe("registryUpdate", () => {
  const upd = { installed: true, installed_version: "0.1.0", update: "0.2.0" };

  it("offers the update of an installed row", () => {
    expect(registryUpdate(item(upd))).toEqual({ version: "0.2.0", blocked: null });
  });

  it("is null when not installed or nothing newer", () => {
    expect(registryUpdate(item({ update: "0.2.0" }))).toBeNull();
    expect(registryUpdate(item({ installed: true }))).toBeNull();
  });

  it("carries the reason when this outl cannot run it", () => {
    const blocked = { compatible: false, incompatible_reason: "needs plugin API 1.3" };
    expect(registryUpdate(item({ ...upd, ...blocked }))).toEqual({ version: "0.2.0", blocked: "needs plugin API 1.3" });
    expect(registryUpdate(item({ ...upd, compatible: false }))?.blocked).toBe("unknown requirement");
  });
});

describe("browseRegistryItems", () => {
  const rows = [
    item({ id: "a", name: "A" }),
    item({ id: "b", name: "B", installed: true, update: "2.0.0" }),
    item({ id: "c", name: "C", installed: true, update: "2.0.0", compatible: false }),
    item({ id: "d", name: "D", installed: true, update: "3.0.0" }),
  ];

  it("puts updatable rows first and keeps the rest in order", () => {
    expect(browseRegistryItems(rows, "").map((i) => i.id)).toEqual(["b", "d", "a", "c"]);
  });

  it("keeps the match order while searching", () => {
    const tagged = rows.map((r) => ({ ...r, description: "plug" }));
    expect(browseRegistryItems(tagged, "plug").map((i) => i.id)).toEqual(["a", "b", "c", "d"]);
  });
});

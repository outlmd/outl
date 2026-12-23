import { createRoot, createSignal } from "solid-js";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { PageView } from "../api/types";
import type { PageUnlinkedReferences, UnlinkedRef } from "../api/unlinked-references";

const api = vi.hoisted(() => ({
  pageUnlinkedReferences: vi.fn(),
  linkUnlinkedReference: vi.fn(),
}));
vi.mock("../api/unlinked-references", () => api);

import { createUnlinkedReferences } from "./controller";

const view = {} as PageView;
const row = (id: string) =>
  ({ block_id: id, matched: "Rust", source_page: { slug: "src" } }) as UnlinkedRef;
const reply = (...ids: string[]): PageUnlinkedReferences => ({
  references: ids.map(row),
  total: ids.length,
});
const flush = () => new Promise((r) => setTimeout(r));
function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((r) => (resolve = r));
  return { promise, resolve };
}

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  vi.resetAllMocks();
});

function setup() {
  const onLinked = vi.fn();
  return createRoot((d) => {
    dispose = d;
    const [page, setPage] = createSignal({ slug: "rust", title: "Rust" });
    return { c: createUnlinkedReferences({ page, onLinked }), setPage, onLinked };
  });
}

describe("createUnlinkedReferences", () => {
  it("fetches only on expand", async () => {
    api.pageUnlinkedReferences.mockResolvedValue(reply("a"));
    const { c } = setup();
    expect(c.open()).toBe(false);
    expect(c.total()).toBeNull();
    expect(api.pageUnlinkedReferences).not.toHaveBeenCalled();
    c.toggle();
    expect(c.loading()).toBe(true);
    await flush();
    expect(api.pageUnlinkedReferences).toHaveBeenCalledWith("rust");
    expect(c.rows().map((r) => r.block_id)).toEqual(["a"]);
    expect(c.total()).toBe(1);
    expect(c.loading()).toBe(false);
  });

  it.each(["collapse", "page change"])("drops a reply that lands after a %s", async (how) => {
    const late = deferred<PageUnlinkedReferences>();
    api.pageUnlinkedReferences.mockReturnValue(late.promise);
    const { c, setPage } = setup();
    c.toggle();
    if (how === "collapse") c.toggle();
    else setPage({ slug: "go", title: "Go" });
    late.resolve(reply("a"));
    await flush();
    expect(c.rows()).toEqual([]);
    expect(c.open()).toBe(false);
    expect(c.loading()).toBe(false);
  });

  it("clears and collapses on a page change", async () => {
    api.pageUnlinkedReferences.mockResolvedValue(reply("a"));
    const { c, setPage } = setup();
    c.toggle();
    await flush();
    setPage({ slug: "go", title: "Go" });
    expect([c.open(), c.rows(), c.total()]).toEqual([false, [], null]);
  });

  it("links once per row, then tells the client and refetches", async () => {
    api.pageUnlinkedReferences.mockResolvedValueOnce(reply("a")).mockResolvedValue(reply());
    const write = deferred<PageView>();
    api.linkUnlinkedReference.mockReturnValue(write.promise);
    const { c, onLinked } = setup();
    c.toggle();
    await flush();
    const first = c.link(c.rows()[0]!);
    void c.link(c.rows()[0]!);
    expect(c.linking().has("a")).toBe(true);
    write.resolve(view);
    await first;
    expect(api.linkUnlinkedReference).toHaveBeenCalledTimes(1);
    expect(api.linkUnlinkedReference).toHaveBeenCalledWith("rust", "src", "a");
    expect(onLinked).toHaveBeenCalledWith(view, row("a"));
    expect(c.rows()).toEqual([]);
    expect(c.linking().size).toBe(0);
  });

  it("keeps the rows and reports the backend's sentence on failure", async () => {
    api.pageUnlinkedReferences.mockResolvedValue(reply("a"));
    api.linkUnlinkedReference.mockRejectedValue("that mention is gone");
    const { c, onLinked } = setup();
    c.toggle();
    await flush();
    await c.link(c.rows()[0]!);
    expect(c.error()).toBe("that mention is gone");
    expect(c.rows()).toHaveLength(1);
    expect(c.linking().size).toBe(0);
    expect(onLinked).not.toHaveBeenCalled();
    expect(api.pageUnlinkedReferences).toHaveBeenCalledTimes(1);
  });
});

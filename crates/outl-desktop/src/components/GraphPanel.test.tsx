import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { openJournalFor, openPageBySlug, openRef } from "@outl/shared/api/commands";
import {
  graphSnapshot,
  openExistingPage,
  type GraphNode,
  type PageGraph,
} from "@outl/shared/api/graph";
import type { PageView } from "@outl/shared/api/types";

import { GraphPanel, JOURNALS_KEY } from "./GraphPanel";
import { appState, bumpPageList, setAppState } from "../lib/store";

vi.mock("@outl/shared/api/commands", () => ({
  openPageBySlug: vi.fn(),
  openJournalFor: vi.fn(),
  openRef: vi.fn(),
}));
vi.mock("@outl/shared/api/graph", () => ({ graphSnapshot: vi.fn(), openExistingPage: vi.fn() }));

// happy-dom has no canvas: the stand-in records the props the panel
// passes, which is the whole contract between the two.
const canvas = vi.hoisted(() => ({ props: null as null | Record<string, any> }));
vi.mock("../graph/GraphCanvas", () => ({
  default: (p: Record<string, any>) => {
    canvas.props = p;
    const el = document.createElement("div");
    el.setAttribute("data-testid", "graph-canvas");
    return el;
  },
}));

let dispose: (() => void) | undefined;

function node(slug: string, degree = 1, kind: GraphNode["kind"] = "page"): GraphNode {
  return { slug, title: slug === "2026-07-20" ? "July 20th, 2026" : slug.toUpperCase(), kind, tag: false, degree };
}

// a → b, a → journal, c alone.
const GRAPH: PageGraph = {
  nodes: [node("a", 2), node("b"), node("c", 0), node("2026-07-20", 1, "journal")],
  edges: [
    { source: 0, target: 1, weight: 1, tag_only: false },
    { source: 0, target: 3, weight: 1, tag_only: false },
  ],
};

function view(slug: string): PageView {
  return {
    page: { id: `page-${slug}`, slug, title: slug, kind: "page" },
    outline: [],
    backlinks: [],
    backlinks_order: "newest",
  };
}

function mountPanel(applyView = vi.fn(), setError = vi.fn()) {
  const host = document.createElement("div");
  document.body.appendChild(host);
  dispose = render(() => <GraphPanel applyView={applyView} setError={setError} />, host);
  return { host, applyView, setError };
}

async function open(graph: PageGraph = GRAPH, how: "global" | { focus: string } = "global") {
  // A fresh copy per call, like the real command.
  vi.mocked(graphSnapshot).mockImplementation(async () => structuredClone(graph));
  const m = mountPanel();
  setAppState("graphOpen", how);
  await vi.waitFor(() => expect(m.host.querySelector("[data-graph-row], [data-graph-empty]")).not.toBeNull());
  return m;
}

const rows = (host: HTMLElement) =>
  [...host.querySelectorAll<HTMLButtonElement>("button[data-graph-row]")].map((b) => b.dataset.slug);

const key = (el: Element, k: string) =>
  el.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true }));

beforeEach(() => {
  setAppState({ graphOpen: false, page: null });
  canvas.props = null;
  localStorage.clear();
});

afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  vi.clearAllMocks();
});

describe("GraphPanel", () => {
  it("starts the card below the window's traffic lights, like every other panel", async () => {
    // macOS draws close / minimise / zoom over the page at y=24
    // (`tauri.macos.conf.json` → `trafficLightPosition`). A card 24px
    // from the top put its header under them.
    const { host } = await open();
    const overlay = host.querySelector("[data-graph-panel]")!.parentElement!;
    expect(overlay.classList).toContain("pt-16");
    expect(overlay.classList).not.toContain("p-6");
  });

  it("costs nothing while closed: not at boot, not on a page-list bump, not on a peer reload", async () => {
    mountPanel();
    await new Promise((r) => setTimeout(r, 0));
    bumpPageList();
    // What `onPeerChange` does to the store: a reload swaps the page in.
    setAppState("page", view("b").page);
    await new Promise((r) => setTimeout(r, 0));
    expect(graphSnapshot).not.toHaveBeenCalled();

    vi.mocked(graphSnapshot).mockResolvedValue(GRAPH);
    setAppState("graphOpen", "global");
    await vi.waitFor(() => expect(graphSnapshot).toHaveBeenCalledTimes(1));
    expect(graphSnapshot).toHaveBeenCalledWith(null, null, true);
  });

  it("asks for the local graph with its focus and depth, and again when either changes", async () => {
    setAppState("page", view("a").page);
    const { host } = await open(GRAPH, { focus: "a" });
    expect(graphSnapshot).toHaveBeenLastCalledWith("a", 1, true);

    host.querySelector<HTMLButtonElement>('button[data-graph-depth="2"]')!.click();
    await vi.waitFor(() => expect(graphSnapshot).toHaveBeenLastCalledWith("a", 2, true));

    host.querySelector<HTMLButtonElement>('button[data-graph-mode="global"]')!.click();
    await vi.waitFor(() => expect(graphSnapshot).toHaveBeenLastCalledWith(null, null, true));
    expect(appState.graphOpen).toBe("global");

    host.querySelector<HTMLButtonElement>('button[data-graph-mode="local"]')!.click();
    await vi.waitFor(() => expect(appState.graphOpen).toEqual({ focus: "a" }));
  });

  it("hands the canvas the graph, its mode and its focus", async () => {
    await open(GRAPH, { focus: "a" });
    await vi.waitFor(() => expect(canvas.props).not.toBeNull());
    expect(canvas.props!.mode).toBe("local");
    expect(canvas.props!.focusSlug).toBe("a");
    expect(canvas.props!.graph.nodes).toHaveLength(4);
  });

  it("shows the totals for what is drawn", async () => {
    const { host } = await open();
    expect(host.querySelector("[data-graph-totals]")?.textContent).toBe("4 pages · 2 links · 1 without links");
  });

  it("lists nodes by degree, then by title", async () => {
    const { host } = await open();
    expect(rows(host)).toEqual(["a", "b", "2026-07-20", "c"]);
  });

  it("caps the list at 200 and says how many there are", async () => {
    const many: PageGraph = { nodes: Array.from({ length: 250 }, (_, k) => node(`p${k}`)), edges: [GRAPH.edges[0]!] };
    const { host } = await open(many);
    expect(rows(host)).toHaveLength(200);
    expect(host.querySelector("[data-graph-cap]")?.textContent).toContain("200 of 250");
  });

  it("filters the list by title", async () => {
    const { host } = await open();
    const input = host.querySelector<HTMLInputElement>("input[data-graph-filter]")!;
    input.value = "jul";
    input.dispatchEvent(new InputEvent("input", { bubbles: true }));
    await vi.waitFor(() => expect(rows(host)).toEqual(["2026-07-20"]));
  });

  it("selects and centres the node a row's focus lands on", async () => {
    const { host } = await open();
    await vi.waitFor(() => expect(canvas.props).not.toBeNull());
    host.querySelector<HTMLButtonElement>('button[data-slug="b"]')!.focus();
    expect(canvas.props!.selected).toBe(1);
    expect(canvas.props!.centerOn).toBe(1);
    canvas.props!.onSelect(2);
    expect(host.querySelector('button[data-slug="c"]')?.getAttribute("aria-selected")).toBe("true");
  });

  it("opens a page row and a journal row through the non-creating open, then closes", async () => {
    vi.mocked(openExistingPage).mockImplementation(async (slug) => view(slug));
    const { host, applyView } = await open();

    host.querySelector<HTMLButtonElement>('button[data-slug="b"]')!.click();
    await vi.waitFor(() => expect(applyView).toHaveBeenCalledTimes(1));
    expect(openExistingPage).toHaveBeenCalledWith("b");
    expect(appState.graphOpen).toBe(false);

    setAppState("graphOpen", "global");
    await vi.waitFor(() => expect(host.querySelector('button[data-slug="2026-07-20"]')).not.toBeNull());
    host.querySelector<HTMLButtonElement>('button[data-slug="2026-07-20"]')!.click();
    await vi.waitFor(() => expect(applyView).toHaveBeenCalledTimes(2));
    expect(openExistingPage).toHaveBeenCalledWith("2026-07-20");
    // The graph only reads: each of these creates a page that is not there.
    expect(openPageBySlug).not.toHaveBeenCalled();
    expect(openJournalFor).not.toHaveBeenCalled();
    expect(openRef).not.toHaveBeenCalled();
  });

  it("opens what the canvas asks for, by index into the graph it was given", async () => {
    vi.mocked(openExistingPage).mockResolvedValue(view("c"));
    const { applyView } = await open();
    await vi.waitFor(() => expect(canvas.props).not.toBeNull());
    canvas.props!.onOpen(2);
    await vi.waitFor(() => expect(applyView).toHaveBeenCalled());
    expect(openExistingPage).toHaveBeenCalledWith("c");
    expect(appState.graphOpen).toBe(false);
  });

  it("stays open and reports it when the page is gone", async () => {
    vi.mocked(openExistingPage).mockRejectedValue(new Error("page not found"));
    const { host, setError } = await open();
    host.querySelector<HTMLButtonElement>('button[data-slug="b"]')!.click();
    await vi.waitFor(() => expect(setError).toHaveBeenCalledWith("page not found"));
    expect(appState.graphOpen).toBe("global");
  });

  it("Esc clears the filter and the selection first, and closes on the second press", async () => {
    const { host } = await open();
    await vi.waitFor(() => expect(canvas.props).not.toBeNull());
    const input = host.querySelector<HTMLInputElement>("input[data-graph-filter]")!;
    input.value = "b";
    input.dispatchEvent(new InputEvent("input", { bubbles: true }));
    canvas.props!.onSelect(1);

    const outside = vi.fn();
    window.addEventListener("keydown", outside);
    key(input, "Escape");
    expect(appState.graphOpen).toBe("global");
    expect(input.value).toBe("");
    expect(canvas.props!.selected ?? null).toBeNull();

    key(input, "Escape");
    expect(appState.graphOpen).toBe(false);
    // Both presses were the panel's, not the window dispatcher's.
    expect(outside).not.toHaveBeenCalled();
    window.removeEventListener("keydown", outside);
  });

  it("says what to do when there are no links yet", async () => {
    const { host } = await open({ nodes: [node("a", 0)], edges: [] });
    expect(host.querySelector("[data-graph-empty]")?.textContent).toContain("No links yet");
    expect(host.querySelector("[data-testid=graph-canvas]")).toBeNull();
  });

  it("reports a failed read and retries on request", async () => {
    vi.mocked(graphSnapshot).mockRejectedValueOnce(new Error("disk on fire")).mockResolvedValue(GRAPH);
    const { host, setError } = mountPanel();
    setAppState("graphOpen", "global");
    await vi.waitFor(() => expect(host.querySelector("button[data-graph-retry]")).not.toBeNull());
    expect(setError).toHaveBeenCalledWith("disk on fire");
    host.querySelector<HTMLButtonElement>("button[data-graph-retry]")!.click();
    await vi.waitFor(() => expect(rows(host)).toHaveLength(4));
    expect(graphSnapshot).toHaveBeenCalledTimes(2);
  });

  it("asks the backend to leave journals out, and remembers it", async () => {
    // The real filter runs before the local walk, in Rust
    // (`PageGraph::without_journals`); the panel only asks.
    const pagesOnly: PageGraph = { nodes: GRAPH.nodes.slice(0, 3), edges: [GRAPH.edges[0]!] };
    const { host } = await open();
    vi.mocked(graphSnapshot).mockImplementation(async (_f, _d, journals) =>
      structuredClone(journals === false ? pagesOnly : GRAPH),
    );
    host.querySelector<HTMLButtonElement>("button[data-graph-journals]")!.click();
    await vi.waitFor(() => expect(graphSnapshot).toHaveBeenLastCalledWith(null, null, false));
    await vi.waitFor(() => expect(rows(host)).toEqual(["a", "b", "c"]));
    expect(localStorage.getItem(JOURNALS_KEY)).toBe("0");
    expect(host.querySelector("[data-graph-totals]")?.textContent).toBe("3 pages · 1 link · 1 without links");
    await vi.waitFor(() => expect(canvas.props!.graph.nodes).toHaveLength(3));

    dispose?.();
    document.body.innerHTML = "";
    setAppState("graphOpen", false);
    vi.mocked(graphSnapshot).mockClear();
    const again = mountPanel();
    setAppState("graphOpen", "global");
    await vi.waitFor(() => expect(graphSnapshot).toHaveBeenCalledWith(null, null, false));
    expect(again.host.querySelector("button[data-graph-journals]")?.getAttribute("aria-pressed")).toBe("false");
  });

  it("Enter on a row opens it, and the window dispatcher never sees the key", async () => {
    vi.mocked(openExistingPage).mockResolvedValue(view("b"));
    const { host, applyView } = await open();
    const outside = vi.fn();
    window.addEventListener("keydown", outside);
    const row = host.querySelector<HTMLButtonElement>('button[data-slug="b"]')!;
    row.focus();
    key(row, "Enter");
    await vi.waitFor(() => expect(applyView).toHaveBeenCalledTimes(1));
    expect(openExistingPage).toHaveBeenCalledWith("b");
    expect(outside).not.toHaveBeenCalled();
    window.removeEventListener("keydown", outside);
  });

  it("keeps plain keys from the window dispatcher, so the page behind cannot be edited", async () => {
    const { host } = await open();
    const outside = vi.fn();
    window.addEventListener("keydown", outside);
    const row = host.querySelector<HTMLButtonElement>('button[data-slug="a"]')!;
    for (const k of ["o", "d", "d", "u", "j", "Enter"]) key(host.querySelector("[data-graph-panel]")!, k);
    key(row, "x");
    expect(outside).not.toHaveBeenCalled();
    // A chord with a modifier is still the app's (Cmd+P, Cmd+K, …).
    host.querySelector("[data-graph-panel]")!.dispatchEvent(
      new KeyboardEvent("keydown", { key: "p", metaKey: true, bubbles: true, cancelable: true }),
    );
    expect(outside).toHaveBeenCalledTimes(1);
    window.removeEventListener("keydown", outside);
  });
});

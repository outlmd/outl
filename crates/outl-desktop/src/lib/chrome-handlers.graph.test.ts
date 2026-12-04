import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => ({ close: vi.fn() }) }));

import { chromeHandlers } from "./chrome-handlers";
import type { HandlerCtx } from "./handler-context";
import { appState, setAppState } from "./store";

function handlers(setError = vi.fn()) {
  // `chromeHandlers` reads `ctx.deps` and nothing else.
  const ctx = { deps: { applyView: vi.fn(), setError } } as unknown as HandlerCtx;
  return { h: chromeHandlers(ctx), setError };
}

const page = (slug: string) => ({ id: `p-${slug}`, slug, title: slug, kind: "page" as const });

afterEach(() => {
  setAppState({ graphOpen: false, page: null, tasksOpen: false });
});

describe("graph actions", () => {
  it("OpenGraphView opens the global graph, and a second press closes it", () => {
    const { h } = handlers();
    void h.OpenGraphView?.();
    expect(appState.graphOpen).toBe("global");
    void h.OpenGraphView?.();
    expect(appState.graphOpen).toBe(false);
  });

  it("OpenLocalGraph opens the graph around the page on screen", () => {
    setAppState("page", page("reading"));
    const { h } = handlers();
    void h.OpenLocalGraph?.();
    expect(appState.graphOpen).toEqual({ focus: "reading" });
  });

  it("OpenLocalGraph moves to the current page when another local graph is up", () => {
    setAppState("graphOpen", { focus: "old" });
    setAppState("page", page("new"));
    void handlers().h.OpenLocalGraph?.();
    expect(appState.graphOpen).toEqual({ focus: "new" });
  });

  it("OpenLocalGraph with no page open says so and opens nothing", () => {
    const { h, setError } = handlers();
    void h.OpenLocalGraph?.();
    expect(appState.graphOpen).toBe(false);
    expect(setError).toHaveBeenCalledWith(expect.stringMatching(/open a page/i));
  });

  it("Esc closes the graph before any panel under it", () => {
    setAppState({ graphOpen: "global", tasksOpen: true });
    const { h } = handlers();
    void h.ExitInsert?.();
    expect(appState.graphOpen).toBe(false);
    expect(appState.tasksOpen).toBe(true);
  });
});

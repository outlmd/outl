/**
 * The graph view: every page a node, every link an edge, drawn by the
 * interactive canvas in `src/graph/` (zoom, pan, drag a node and watch
 * the rest follow). Global, or local around one page with 1-3 hops.
 *
 * **Visualization only.** Opening a node is the one way out, and it goes
 * through `openExistingPage`, never `openPageBySlug` / `openJournalFor` /
 * `openRef`, which create a page that is not there (a peer may have
 * deleted or renamed it since the snapshot).
 *
 * This file is the light, eager shell: header, side list, states. The
 * canvas and d3 are a lazy chunk, loaded the first time the graph opens
 * (`diagram-chunk.test.ts` keeps them out of the entry). The edges, the
 * tag-page rule, the local graph and hiding journals all come from Rust
 * (`graph_snapshot`); the panel only counts and filters the list
 * (`graph/filter.ts`).
 *
 * The side list is the keyboard and screen-reader path into the graph:
 * focusing a row selects and centres its node, Enter opens it.
 *
 * Plain keys stop at the card. The window dispatcher would otherwise run
 * Normal-mode commands (`o`, `d d`, `u`) on the page hidden behind it,
 * and Enter on a row would reach `OpenRefUnderCursor` instead of the row.
 * Chords with Cmd / Ctrl / Alt still reach it, like any modal's.
 */

import {
  For,
  Show,
  Suspense,
  createEffect,
  createMemo,
  createResource,
  createSignal,
  lazy,
  on,
  type JSX,
} from "solid-js";

import { openExistingPage } from "@outl/shared/api/commands";
import { graphSnapshot, type GraphNode, type PageGraph } from "@outl/shared/api/graph";
import type { PageView } from "@outl/shared/api/types";

import { graphTotals, label, listRows } from "../graph/filter";
import { focusFirstRowOnOpen, rovingKeydown } from "../lib/keyboard-reach";
import { appState, setAppState } from "../lib/store";

const GraphCanvas = lazy(() => import("../graph/GraphCanvas"));

/** `localStorage` key for the Journals toggle: a per-device view choice. */
export const JOURNALS_KEY = "outl.graph.journals";

/** Rows in the side list; the header says how many there are past it. */
const LIST_CAP = 200;

const MAX_DEPTH = 3;

function readJournals(): boolean {
  try {
    return localStorage.getItem(JOURNALS_KEY) !== "0";
  } catch {
    return true;
  }
}

function writeJournals(on: boolean): void {
  try {
    localStorage.setItem(JOURNALS_KEY, on ? "1" : "0");
  } catch {
    // Storage blocked: the toggle still works for this session.
  }
}

const plural = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;

/** The node's own colour token, so a row and its dot on the canvas agree. */
function dotClass(n: GraphNode): string {
  if (n.tag) return "bg-(--color-outl-graph-tag-fg)";
  return n.kind === "journal" ? "bg-(--color-outl-graph-journal-fg)" : "bg-(--color-outl-graph-page-fg)";
}

export interface GraphPanelDeps {
  applyView: (view: PageView) => void;
  setError: (msg: string) => void;
}

interface Request {
  focus: string | null;
  depth: number | null;
  journals: boolean;
}

export function GraphPanel(props: GraphPanelDeps) {
  const [depth, setDepth] = createSignal(1);
  const [query, setQuery] = createSignal("");
  const [selected, setSelected] = createSignal<number | null>(null);
  const [centre, setCentre] = createSignal<number | null>(null);
  const [journals, setJournals] = createSignal(readJournals());
  const [failed, setFailed] = createSignal(false);
  const [lastSize, setLastSize] = createSignal<number | null>(null);

  const focus = (): string | null => {
    const g = appState.graphOpen;
    return typeof g === "object" ? g.focus : null;
  };

  // `undefined` while closed, so the resource never fires at boot, on a
  // page-list bump or on a peer reload: the component lives as long as
  // the app does. Compared by value, so only a real change refetches.
  const request = createMemo<Request | undefined>(
    () => {
      if (!appState.graphOpen) return undefined;
      const f = focus();
      return { focus: f, depth: f === null ? null : depth(), journals: journals() };
    },
    undefined,
    {
      equals: (a, b) => a?.focus === b?.focus && a?.depth === b?.depth && a?.journals === b?.journals,
    },
  );

  const [data, { refetch }] = createResource(request, async (r): Promise<PageGraph | null> => {
    setFailed(false);
    try {
      const g = await graphSnapshot(r.focus, r.depth, r.journals);
      setLastSize(g.nodes.length);
      return g;
    } catch (e) {
      props.setError(e instanceof Error ? e.message : String(e));
      setFailed(true);
      return null;
    }
  });

  // One object per fetch: the canvas restarts its layout on a new graph,
  // so a keystroke in the filter must not produce one.
  const view = createMemo(() => data() ?? null);
  const ready = () => (data.loading ? null : view());
  const totals = createMemo(() => {
    const v = ready();
    return v ? graphTotals(v) : null;
  });
  const list = createMemo(() => {
    const v = ready();
    return v ? listRows(v, query(), LIST_CAP) : { rows: [], total: 0 };
  });

  // Indices belong to one graph; a new one makes them point elsewhere.
  createEffect(
    on(view, () => {
      setSelected(null);
      setCentre(null);
    }, { defer: true }),
  );

  let card: HTMLDivElement | undefined;
  let listEl: HTMLDivElement | undefined;
  focusFirstRowOnOpen(() => Boolean(appState.graphOpen), data, () => card, "input[data-graph-filter]");

  createEffect(() => {
    const i = selected();
    if (i === null) return;
    listEl?.querySelector<HTMLElement>(`[data-graph-index="${i}"]`)?.scrollIntoView?.({ block: "nearest" });
  });

  const close = () => {
    setAppState("graphOpen", false);
    setQuery("");
    setSelected(null);
  };

  /** Select a node and bring it to the middle of the canvas. */
  const pick = (i: number) => {
    setSelected(i);
    // The canvas centres on a *change*; null first so a row picked twice
    // still pans back to its node.
    setCentre(null);
    setCentre(i);
  };

  async function openNode(i: number) {
    const n = view()?.nodes[i];
    if (!n) return;
    try {
      const v = await openExistingPage(n.slug);
      props.applyView(v);
      close();
    } catch (e) {
      // Deleted on another device since the graph loaded; closing would
      // hide the reason along with the node.
      props.setError(e instanceof Error ? e.message : String(e));
    }
  }

  const onKeyDown = (e: KeyboardEvent) => {
    // Visualization only: nothing typed here may reach the page behind.
    if (!e.metaKey && !e.ctrlKey && !e.altKey) e.stopPropagation();
    if (e.key !== "Escape") return;
    e.preventDefault();
    e.stopPropagation();
    if (query() !== "" || selected() !== null) {
      setQuery("");
      setSelected(null);
      return;
    }
    close();
  };

  const localSlug = () => focus() ?? appState.page?.slug ?? null;
  const chip = (on: boolean) =>
    `rounded-full px-2.5 py-0.5 ${on ? "bg-selected text-selected-fg" : "opacity-70 hover:opacity-100"}`;

  return (
    <Show when={appState.graphOpen}>
      {/* `pt-16` clears the macOS traffic lights (y=24, `tauri.macos.conf.json`),
          the same top every other panel's card keeps with `mt-16`. */}
      <div class="fixed inset-0 z-50 flex bg-black/50 px-6 pt-16 pb-6 backdrop-blur-sm" onClick={close}>
        <div
          ref={card}
          data-graph-panel
          role="dialog"
          aria-label="Graph view"
          class="flex min-h-0 w-full flex-col overflow-hidden rounded-lg border border-(--color-outl-border) bg-(--color-outl-bg-elev) shadow-2xl"
          onClick={(e) => e.stopPropagation()}
          onKeyDown={onKeyDown}
        >
          <header class="flex flex-wrap items-center gap-3 border-b border-(--color-outl-border) px-4 py-2.5 text-chrome">
            <h2 class="font-semibold">Graph</h2>
            <div role="group" aria-label="Scope" class="flex rounded-full border border-(--color-outl-border) p-0.5">
              <button
                type="button"
                data-graph-mode="global"
                aria-pressed={focus() === null}
                class={chip(focus() === null)}
                onClick={() => setAppState("graphOpen", "global")}
              >
                Global
              </button>
              <button
                type="button"
                data-graph-mode="local"
                aria-pressed={focus() !== null}
                disabled={localSlug() === null}
                title={localSlug() === null ? "Open a page to see its local graph" : undefined}
                class={`${chip(focus() !== null)} disabled:opacity-30`}
                onClick={() => {
                  const slug = localSlug();
                  if (slug) setAppState("graphOpen", { focus: slug });
                }}
              >
                Local
              </button>
            </div>
            <Show when={focus() !== null}>
              <div role="group" aria-label="Depth" class="flex items-center gap-0.5">
                <span class="mr-1 opacity-60">Depth</span>
                <For each={Array.from({ length: MAX_DEPTH }, (_, k) => k + 1)}>
                  {(d) => (
                    <button
                      type="button"
                      data-graph-depth={d}
                      aria-pressed={depth() === d}
                      class={chip(depth() === d)}
                      onClick={() => setDepth(d)}
                    >
                      {d}
                    </button>
                  )}
                </For>
              </div>
            </Show>
            <button
              type="button"
              data-graph-journals
              aria-pressed={journals()}
              class={chip(journals())}
              onClick={() => {
                const next = !journals();
                setJournals(next);
                writeJournals(next);
              }}
            >
              Journals
            </button>
            <input
              type="search"
              data-graph-filter
              aria-label="Filter pages by title"
              placeholder="Filter by title"
              value={query()}
              onInput={(e) => setQuery(e.currentTarget.value)}
              onKeyDown={(e) => {
                if (e.key !== "ArrowDown") return;
                e.preventDefault();
                listEl?.querySelector<HTMLElement>("[data-graph-row]")?.focus();
              }}
              class="w-48 rounded border border-(--color-outl-border) bg-(--color-outl-bg) px-2 py-0.5 outline-none focus:border-(--color-outl-accent)"
            />
            <span class="ml-auto text-chrome-secondary opacity-60">
              <Show when={totals()}>
                {(t) => (
                  <>
                    <span data-graph-totals>
                      {`${plural(t().pages, "page")} · ${plural(t().links, "link")} · ${t().isolated} without links`}
                    </span>
                    {" · "}
                  </>
                )}
              </Show>
              Esc to close
            </span>
          </header>

          <div class="flex min-h-0 flex-1">
            <div class="relative min-h-0 min-w-0 flex-1">
              <Show when={!failed()} fallback={<Failed onRetry={() => void refetch()} />}>
                <Show
                  when={ready()}
                  fallback={
                    <Placeholder>
                      Reading links across {lastSize() === null ? "your pages" : plural(lastSize()!, "page")}…
                    </Placeholder>
                  }
                >
                  {(g) => (
                    <Show
                      when={g().edges.length > 0}
                      fallback={
                        <Placeholder empty>
                          No links yet. Write <code class="font-mono">[[a page]]</code> in any block and it shows
                          up here.
                        </Placeholder>
                      }
                    >
                      <Suspense fallback={<Placeholder>Drawing the graph…</Placeholder>}>
                        <GraphCanvas
                          graph={g()}
                          mode={focus() === null ? "global" : "local"}
                          focusSlug={focus() ?? undefined}
                          selected={selected()}
                          centerOn={centre()}
                          onSelect={setSelected}
                          onOpen={(i) => void openNode(i)}
                        />
                      </Suspense>
                    </Show>
                  )}
                </Show>
              </Show>
            </div>

            <aside class="flex w-64 shrink-0 flex-col border-l border-(--color-outl-border)">
              <div
                ref={listEl}
                role="listbox"
                aria-label="Pages"
                class="min-h-0 flex-1 overflow-y-auto py-1"
                onKeyDown={(e) => rovingKeydown(e, "vertical")}
              >
                <For each={list().rows}>
                  {(r) => (
                    <button
                      type="button"
                      role="option"
                      data-graph-row
                      data-slug={r.node.slug}
                      data-graph-index={r.i}
                      aria-selected={selected() === r.i}
                      class="flex w-full items-center gap-2 px-3 py-1 text-left text-chrome active:bg-(--color-outl-border)/40 aria-selected:bg-selected aria-selected:text-selected-fg"
                      onFocus={() => pick(r.i)}
                      onClick={() => void openNode(r.i)}
                      onKeyDown={(e) => {
                        // Handled here, not left to the button's native
                        // activation: the window dispatcher would cancel it.
                        if (e.key !== "Enter" && e.key !== " ") return;
                        e.preventDefault();
                        e.stopPropagation();
                        void openNode(r.i);
                      }}
                    >
                      <span aria-hidden="true" class={`h-2 w-2 shrink-0 rounded-full ${dotClass(r.node)}`} />
                      <span class="min-w-0 flex-1 truncate">{label(r.node)}</span>
                      <span class="shrink-0 text-chrome-secondary opacity-50">{r.node.degree}</span>
                    </button>
                  )}
                </For>
              </div>
              <Show when={list().total > list().rows.length}>
                <p data-graph-cap class="border-t border-(--color-outl-border) px-3 py-1.5 text-chrome-secondary opacity-60">
                  {list().rows.length} of {list().total} · filter to find the rest
                </p>
              </Show>
            </aside>
          </div>
        </div>
      </div>
    </Show>
  );
}

function Placeholder(props: { children: JSX.Element; empty?: boolean }) {
  return (
    <div
      data-graph-empty={props.empty ? "" : undefined}
      class="absolute inset-0 flex items-center justify-center px-8 text-center text-chrome opacity-60"
    >
      <p>{props.children}</p>
    </div>
  );
}

function Failed(props: { onRetry: () => void }) {
  return (
    <div class="absolute inset-0 flex flex-col items-center justify-center gap-3 text-chrome">
      <p class="opacity-70">Couldn't read the links between your pages.</p>
      <button
        type="button"
        data-graph-retry
        class="rounded-full border border-(--color-outl-border) px-3 py-1 active:bg-(--color-outl-border)/40"
        onClick={() => props.onRetry()}
      >
        Retry
      </button>
    </div>
  );
}

// The journal stream's data model: which days exist, which are loaded, and
// which of those are worth keeping in the DOM.
//
// Stateless about the backend on purpose: `fetchSpine` / `fetchDays` are
// injected, so the same model drives desktop, mobile and the tests.
//
// Direction: the anchor day sits on top and scrolling down reveals OLDER
// days. The spine is the newest-first list of day slugs older than the anchor
// that have content; the Rust side owns every date calculation.

import { batch, createMemo, createSignal } from "solid-js";

import type { BlockNode, PageView } from "../api/types";

/** Days requested per batch. Also bounds how long a keystroke waits on the lock. */
export const STREAM_BATCH = 5;
/** Most days kept mounted beyond the ones on screen. */
export const MAX_MOUNTED_DAYS = 7;
/** Most outline rows mounted beyond the ones on screen. */
export const MAX_MOUNTED_ROWS = 800;
/** Most day views kept in memory; older ones keep a height and drop the tree. */
export const LRU_DAYS = 30;

const ROW_HEIGHT_ESTIMATE = 28;
const HEADING_HEIGHT_ESTIMATE = 56;

/** One entry of the `journal_stream_days` reply. */
export interface StreamDayReply {
  slug: string;
  /** `null`: the day vanished between the spine and the batch. */
  view: PageView | null;
  /** Rows beyond the preview cap that the reply left out. */
  hidden_rows: number;
}

export interface StreamDay {
  /** `null` once evicted by the LRU; refetch with `ensureLoaded`. */
  view: PageView | null;
  hiddenRows: number;
  /** `gone`: the day no longer exists; it is never shown. */
  status: "ready" | "evicted" | "gone";
  /** Rows of the last loaded view, kept after eviction for the spacer estimate. */
  rows: number;
  /** Measured pixel height, reported by the client while the day was mounted. */
  height?: number;
}

export type WindowEntry =
  | { slug: string; kind: "mounted" }
  | { slug: string; kind: "spacer"; height: number };

export interface JournalStreamOptions {
  fetchSpine: (before: string) => Promise<string[]>;
  fetchDays: (slugs: string[]) => Promise<StreamDayReply[]>;
  anchorSlug: string;
}

function countRows(nodes: BlockNode[]): number {
  let n = 0;
  for (const node of nodes) n += 1 + countRows(node.children ?? []);
  return n;
}

function errorMessage(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

export function createJournalStream(opts: JournalStreamOptions) {
  const [anchor, setAnchor] = createSignal(opts.anchorSlug);
  const [spine, setSpine] = createSignal<string[]>([]);
  const [spineReady, setSpineReady] = createSignal(false);
  const [days, setDays] = createSignal<ReadonlyMap<string, StreamDay>>(new Map());
  const [error, setError] = createSignal<string | null>(null);
  const [loading, setLoading] = createSignal(false);

  // Not reactive: bookkeeping that must not trigger renders.
  let generation = 0;
  let spineFetch: Promise<void> | null = null;
  let inFlight: Promise<void> | null = null;
  let tick = 0;
  const lastUsed = new Map<string, number>();

  const shown = createMemo(() => {
    const map = days();
    return spine().filter((slug) => {
      const d = map.get(slug);
      return d !== undefined && d.status !== "gone";
    });
  });

  const pending = createMemo(() => {
    const map = days();
    return spine().filter((slug) => !map.has(slug));
  });

  const cursor = createMemo(() => {
    const map = days();
    const list = spine();
    for (let i = list.length - 1; i >= 0; i--) if (map.has(list[i])) return i + 1;
    return 0;
  });

  const exhausted = createMemo(() => spineReady() && pending().length === 0);

  function cachedViews(): number {
    let n = 0;
    for (const d of days().values()) if (d.view) n++;
    return n;
  }

  /**
   * The days `windowFor` last mounted. Never evicted: a day under the
   * reader's eyes (or the caret) that loses its tree mounts empty, gets
   * measured at that collapsed height, and its refetch then evicts the
   * next-oldest commit, which is the neighbour on screen.
   */
  let pinned = new Set<string>();

  function evictBeyondLru(map: Map<string, StreamDay>) {
    const held = [...map.entries()].filter(([slug, d]) => d.view && !pinned.has(slug));
    const total = held.length + [...map.entries()].filter(([slug, d]) => d.view && pinned.has(slug)).length;
    if (total <= LRU_DAYS) return;
    held.sort((a, b) => (lastUsed.get(a[0]) ?? 0) - (lastUsed.get(b[0]) ?? 0));
    for (const [slug, d] of held.slice(0, total - LRU_DAYS)) {
      map.set(slug, { ...d, view: null, status: "evicted" });
    }
  }

  function commit(replies: StreamDayReply[], gen: number) {
    if (gen !== generation) return;
    const next = new Map(days());
    for (const r of replies) {
      const prev = next.get(r.slug);
      lastUsed.set(r.slug, ++tick);
      if (!r.view) {
        next.set(r.slug, { view: null, hiddenRows: 0, status: "gone", rows: 0 });
        continue;
      }
      next.set(r.slug, {
        view: r.view,
        hiddenRows: r.hidden_rows,
        status: "ready",
        rows: countRows(r.view.outline),
        height: prev?.height,
      });
    }
    evictBeyondLru(next);
    setDays(next);
  }

  function ensureSpine(gen: number): Promise<void> {
    if (spineReady()) return Promise.resolve();
    if (!spineFetch) {
      const fetching = opts.fetchSpine(anchor()).then((list) => {
        if (gen !== generation) return;
        batch(() => {
          setSpine(list);
          setSpineReady(true);
        });
      });
      spineFetch = fetching;
      fetching.catch(() => {
        // Lets the next call retry instead of caching a rejected promise.
        if (gen === generation) spineFetch = null;
      });
    }
    return spineFetch;
  }

  async function runBatch(gen: number) {
    setLoading(true);
    try {
      await ensureSpine(gen);
      if (gen !== generation) return;
      const slugs = pending().slice(0, STREAM_BATCH);
      if (slugs.length === 0) return;
      const replies = await opts.fetchDays(slugs);
      // A day the reply omits is as gone as one it flags.
      const answered = new Set(replies.map((r) => r.slug));
      const missing = slugs
        .filter((s) => !answered.has(s))
        .map((slug): StreamDayReply => ({ slug, view: null, hidden_rows: 0 }));
      commit([...replies, ...missing], gen);
      setError(null);
    } catch (e) {
      if (gen === generation) setError(errorMessage(e));
    } finally {
      if (gen === generation) {
        inFlight = null;
        setLoading(false);
      }
    }
  }

  /** Single-flight: concurrent callers share one batch. No-op at the end of history. */
  function loadMore(): Promise<void> {
    if (inFlight) return inFlight;
    if (exhausted()) return Promise.resolve();
    inFlight = runBatch(generation);
    return inFlight;
  }

  /** Re-reads the given days in one batch. Never moves the cursor. */
  async function refresh(mountedSlugs: string[]): Promise<void> {
    const gen = generation;
    const known = days();
    const slugs = mountedSlugs.filter((s) => known.has(s)).slice(0, STREAM_BATCH * 2);
    if (slugs.length === 0) return;
    try {
      commit(await opts.fetchDays(slugs), gen);
      setError(null);
    } catch (e) {
      if (gen === generation) setError(errorMessage(e));
    }
  }

  /** Loads views that were evicted for days about to mount. */
  async function ensureLoaded(slugs: string[]): Promise<void> {
    const map = days();
    const need = slugs.filter((s) => map.get(s)?.status === "evicted");
    if (need.length > 0) await refresh(need);
  }

  /** Swaps in a fresher spine. Shown days stay; days it lost are dropped. */
  function mergeSpine(next: string[]) {
    const keep = new Set(next);
    batch(() => {
      setSpine(next);
      setSpineReady(true);
      const map = new Map(days());
      for (const slug of map.keys()) if (!keep.has(slug)) map.delete(slug);
      setDays(map);
    });
  }

  /** New anchor: window, cursor and spine reset, spine fetched again. */
  async function reanchor(slug: string): Promise<void> {
    generation++;
    spineFetch = null;
    inFlight = null;
    lastUsed.clear();
    batch(() => {
      setAnchor(slug);
      setSpine([]);
      setSpineReady(false);
      setDays(new Map());
      setError(null);
      setLoading(false);
    });
    try {
      await ensureSpine(generation);
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  function touch(slug: string) {
    lastUsed.set(slug, ++tick);
  }

  function setHeight(slug: string, height: number) {
    const d = days().get(slug);
    // An evicted day mounts as a placeholder: what it measures is not the
    // day, and would replace the height its spacer is trying to keep.
    if (!d || !d.view || d.height === height) return;
    const next = new Map(days());
    next.set(slug, { ...d, height });
    setDays(next);
  }

  function rowsOf(slug: string): number {
    return days().get(slug)?.rows ?? 0;
  }

  function spacerHeight(slug: string): number {
    const d = days().get(slug);
    if (d?.height !== undefined) return d.height;
    return HEADING_HEIGHT_ESTIMATE + ROW_HEIGHT_ESTIMATE * Math.max(d?.rows ?? 1, 1);
  }

  /**
   * Which shown days stay in the DOM. Visible and focused days always mount
   * (a spacer under the reader's eyes, or under the caret, is a bug); the
   * overscan around the visible ones is capped by days and by rows.
   */
  function windowFor(visible: string[], focused: string | null): WindowEntry[] {
    const order = shown();
    const index = new Map(order.map((s, i) => [s, i]));
    const mounted = new Set<string>();
    let rows = 0;
    const take = (slug: string) => {
      if (mounted.has(slug) || !index.has(slug)) return;
      mounted.add(slug);
      rows += rowsOf(slug);
    };

    if (focused) take(focused);
    for (const slug of visible) take(slug);

    const anchors = visible.map((s) => index.get(s)).filter((i): i is number => i !== undefined);
    if (anchors.length > 0) {
      const distance = (i: number) => Math.min(...anchors.map((a) => Math.abs(a - i)));
      const neighbours = order
        .map((slug, i) => ({ slug, d: distance(i) }))
        .filter((n) => !mounted.has(n.slug))
        .sort((a, b) => a.d - b.d);
      for (const { slug } of neighbours) {
        if (mounted.size >= MAX_MOUNTED_DAYS) break;
        if (rows + rowsOf(slug) > MAX_MOUNTED_ROWS) break;
        take(slug);
      }
    }

    pinned = mounted;
    for (const slug of mounted) lastUsed.set(slug, ++tick);

    return order.map((slug): WindowEntry =>
      mounted.has(slug)
        ? { slug, kind: "mounted" }
        : { slug, kind: "spacer", height: spacerHeight(slug) },
    );
  }

  return {
    anchor,
    spine,
    shown,
    cursor,
    exhausted,
    loading,
    error,
    day: (slug: string) => days().get(slug),
    cachedViews,
    rowsOf,
    loadMore,
    refresh,
    ensureLoaded,
    mergeSpine,
    reanchor,
    touch,
    setHeight,
    spacerHeight,
    windowFor,
  };
}

export type JournalStream = ReturnType<typeof createJournalStream>;

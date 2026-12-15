/**
 * A recording stand-in for `PluginContext`. Reads answer synchronously from the
 * arrays it was built with (like the real runtime), writes are only recorded:
 * under describe then apply a write is not visible to a read in the same turn.
 */

import type { Block, Page, PluginContext, Props } from "@outl/plugin-sdk";

export type Write =
  | { op: "create"; slug: string }
  | { op: "setProp"; slug: string; key: string; value: string | null }
  | { op: "appendTree"; slug: string; tree: unknown }
  | { op: "blockAppendTree"; parent: string; tree: unknown }
  | { op: "delete"; id: string }
  | { op: "storage"; key: string; value: unknown };

export interface Fake {
  ctx: PluginContext;
  writes: Write[];
  notes: string[];
  store: Map<string, unknown>;
  handlers: Map<
    string,
    (args?: Record<string, unknown>) => void | Promise<void>
  >;
  views: Map<string, (page: never) => unknown>;
  fences: Map<string, (body: string) => unknown>;
  hooks: Array<(ev: never) => unknown>;
}

export interface FakeOptions {
  pages?: Page[];
  blocks?: Block[];
  today?: string;
  /** Answer reads with a Promise, like the SDK types say. */
  asyncReads?: boolean;
}

export function page(slug: string, props?: Props, title = slug): Page {
  return { slug, title, kind: "page", ...(props ? { props } : {}) };
}

export function article(slug: string, props: Props = {}, title = slug): Page {
  return page(slug, { type: "article", reading: "unread", ...props }, title);
}

export function block(
  id: string,
  pageSlug: string,
  text: string,
  props?: Props,
  parent: string | null = null,
): Block {
  return {
    id,
    text,
    parent,
    page: pageSlug,
    todo: null,
    ...(props ? { props } : {}),
  };
}

export function fakeCtx(opts: FakeOptions = {}): Fake {
  const writes: Write[] = [];
  const notes: string[] = [];
  const store = new Map<string, unknown>();
  const handlers: Fake["handlers"] = new Map();
  const views: Fake["views"] = new Map();
  const fences: Fake["fences"] = new Map();
  const hooks: Fake["hooks"] = [];
  const read = <T>(v: T): T | Promise<T> =>
    opts.asyncReads ? Promise.resolve(v) : v;

  const ctx = {
    page: {
      list: () => read(opts.pages ?? []),
      create: (slug: string) => void writes.push({ op: "create", slug }),
      setProp: (slug: string, key: string, value: string | null) =>
        void writes.push({ op: "setProp", slug, key, value }),
      appendTree: (slug: string, tree: unknown) =>
        void writes.push({ op: "appendTree", slug, tree }),
      today: () => opts.today ?? "2026-06-01",
    },
    blocks: {
      query: (f: { page?: string }) =>
        read(
          (opts.blocks ?? []).filter(
            (b) => f.page === undefined || b.page === f.page,
          ),
        ),
      appendTree: (parent: string, tree: unknown) =>
        void writes.push({ op: "blockAppendTree", parent, tree }),
      delete: (id: string) => void writes.push({ op: "delete", id }),
    },
    ui: { notify: (m: string) => void notes.push(m) },
    storage: {
      get: (k: string) => store.get(k) ?? null,
      set: (k: string, v: unknown) => {
        store.set(k, v);
        writes.push({ op: "storage", key: k, value: v });
      },
    },
    commands: {
      register: (
        id: string,
        h: Fake["handlers"] extends Map<string, infer H> ? H : never,
      ) => void handlers.set(id, h),
    },
    views: {
      register: (t: string, fn: (page: never) => unknown) =>
        void views.set(t, fn),
    },
    content: {
      register: (lang: string, fn: (body: string) => unknown) =>
        void fences.set(lang, fn),
    },
    capture: {
      onReadLater: (cb: (ev: never) => unknown) => void hooks.push(cb),
    },
  } as unknown as PluginContext;

  return { ctx, writes, notes, store, handlers, views, fences, hooks };
}

/** The writes that touched page properties, as `key=value` strings. */
export function propWrites(f: Fake, slug: string): string[] {
  return f.writes.flatMap((w) =>
    w.op === "setProp" && w.slug === slug ? [`${w.key}=${w.value}`] : [],
  );
}

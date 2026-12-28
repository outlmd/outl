/**
 * A stand-in for the host: a workspace, the plugin's context and a turn.
 *
 * It keeps the two habits of the real host that shape this plugin. A read sees
 * the workspace as it was when the turn began, and `query` answers in no
 * particular order (here: a different one every time).
 */

import type { Block, FetchOptions, Page, PluginContext, Props } from "@outl/plugin-sdk";
import plugin from "../src/index";
import type { FakeAnki } from "./fake-anki";

export function page(slug: string, props?: Props, title = slug): Page {
  return { slug, title, kind: "page", ...(props ? { props } : {}) };
}

export function block(
  id: string,
  text: string,
  over: Partial<Pick<Block, "parent" | "page" | "props">> = {},
): Block {
  return { id, text, parent: null, page: "notes", todo: null, ...over };
}

export interface Reply {
  ok: boolean;
  status: number;
  body?: string;
  error?: string;
}

export class FakeHost {
  logs: string[] = [];
  notes: string[] = [];
  config: Record<string, unknown> | null = null;
  /** Writes the host will skip this turn, as it does when the user edits meanwhile. */
  skipWrites = false;
  /** Stands between the plugin and Anki: lose a reply, answer something else, wait. */
  net: (action: string, answer: () => Reply) => Reply | Promise<Reply> = (_, answer) =>
    answer();
  /** Every request as it reached the host. */
  readonly sent: Array<{ url: string; opts: FetchOptions }> = [];
  private pending: Array<{ id: string; key: string; value: string | null }> = [];
  private command?: () => void | Promise<void>;
  private turns = 0;

  constructor(
    public blocks: Block[],
    readonly anki: FakeAnki,
    public pages: Page[] = [page("notes")],
  ) {
    plugin.activate(this.ctx());
  }

  /** Run the command the menu and the timer share, then apply its writes. */
  async sync(): Promise<void> {
    await this.command?.();
    this.apply();
  }

  /** Start a run without waiting for it. */
  start(): Promise<void> {
    return Promise.resolve(this.command?.());
  }

  apply(): void {
    for (const { id, key, value } of this.pending.splice(0)) {
      const target = this.blocks.find((b) => b.id === id);
      if (this.skipWrites || !target) continue;
      const { [key]: _, ...props } = target.props ?? {};
      target.props = value === null ? props : { ...props, [key]: value };
    }
  }

  block(id: string): Block {
    return this.blocks.find((b) => b.id === id)!;
  }

  private shuffled(blocks: Block[]): Block[] {
    this.turns += 1;
    const at = this.turns % Math.max(1, blocks.length);
    return structuredClone([...blocks.slice(at), ...blocks.slice(0, at)].reverse());
  }

  private ctx(): PluginContext {
    return {
      page: { list: () => structuredClone(this.pages) },
      blocks: {
        query: (f: { page?: string; textContains?: string }) =>
          this.shuffled(
            this.blocks.filter(
              (b) =>
                (f.page === undefined || b.page === f.page) &&
                b.text.toLowerCase().includes(f.textContains ?? ""),
            ),
          ),
        get: (id: string) => structuredClone(this.block(id) ?? null),
        setProp: (id: string, key: string, value: string | null) =>
          void this.pending.push({ id, key, value }),
      },
      commands: {
        register: (id: string, run: () => void | Promise<void>) => {
          if (id === "anki-sync") this.command = run;
        },
      },
      config: { get: () => this.config },
      log: {
        info: (m: string) => void this.logs.push(m),
        warn: (m: string) => void this.logs.push(m),
        error: (m: string) => void this.logs.push(m),
      },
      ui: { notify: (m: string) => void this.notes.push(m) },
      net: { fetch: (url: string, opts: FetchOptions) => this.fetch(url, opts) },
    } as unknown as PluginContext;
  }

  private async fetch(url: string, opts: FetchOptions): Promise<unknown> {
    this.sent.push({ url, opts });
    const request = JSON.parse(opts.body ?? "");
    const { body = "", ...reply } = await this.net(request.action, () => ({
      ok: true,
      status: 200,
      body: JSON.stringify(this.anki.handle(request)),
    }));
    return { headers: {}, ...reply, text: () => body, json: () => JSON.parse(body) };
  }
}

/** What the host hands back when nothing listens on the port. */
export const REFUSED: Reply = { ok: false, status: 0, error: "connection refused" };

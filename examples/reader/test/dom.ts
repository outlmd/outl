/**
 * A happy-dom harness for the two frame scripts.
 *
 * The scripts run exactly as shipped, inside a happy-dom window, with the
 * environment faked around them: `parent.postMessage` is captured, time and
 * timers are a manual clock (`advance`), and happy-dom has no layout, so the
 * geometry the scripts read (`scrollHeight`, `getBoundingClientRect`,
 * `scrollIntoView`) comes from a small model: every `[data-i]` paragraph is a
 * 100px box every 120px starting at 100px, and the document is one screen
 * taller than that.
 */

import { readFileSync } from "node:fs";
import { join } from "node:path";
import { Window } from "happy-dom";
import type { PageViewPage, PluginContext } from "@outl/plugin-sdk";
import { block, fakeCtx } from "./fake-ctx";

export const DEMO = join(import.meta.dir, "..", "demo-workspace");

/** A message the frame posted to the host. */
export interface Posted {
  type: string;
  command: string;
  args: Record<string, unknown>;
}

export interface FrameOptions {
  /** `window.name` at load: what the previous frame of this page left behind. */
  name?: string;
  /** Viewport height. */
  innerHeight?: number;
  /** Override the modelled document height. */
  scrollHeight?: number;
  /** Starting Date.now(). */
  now?: number;
}

type Timer = { id: number; at: number; fn: () => void };

export class Frame {
  readonly win: Window;
  readonly doc: Document;
  readonly posts: Posted[] = [];
  /** The fake clock at each post, parallel to every post ever made (`take` does not shift it). */
  readonly times: number[] = [];
  /** Anything that threw inside the page: uncaught errors and `console.error`. */
  readonly errors: string[] = [];
  /** Every `scrollIntoView` call, as the paragraph index it was made on. */
  readonly scrolledTo: number[] = [];
  now: number;
  /** The modelled document height; change it to change what the scripts compute. */
  scrollHeight: number;
  private timers: Timer[] = [];
  private nextId = 1;

  constructor(html: string, opts: FrameOptions = {}) {
    this.now = opts.now ?? 1_700_000_000_000;
    const win = new Window({
      url: "https://frame.test/",
      width: 800,
      height: opts.innerHeight ?? 600,
      settings: {
        enableJavaScriptEvaluation: true,
        suppressInsecureJavaScriptEnvironmentWarning: true,
      },
    });
    this.win = win;
    this.doc = win.document as unknown as Document;
    const w = win as unknown as Record<string, unknown>;
    // The frame is its own parent in happy-dom: capture what it posts.
    w.postMessage = (msg: Posted) => {
      this.times.push(this.now);
      this.posts.push(JSON.parse(JSON.stringify(msg)) as Posted);
    };
    if (opts.name !== undefined) win.name = opts.name;
    win.addEventListener("error", (ev) => {
      const e = ev as unknown as { error?: Error; message?: string };
      this.errors.push(String(e.error?.stack ?? e.message));
    });
    win.console.error = (...a: unknown[]) => void this.errors.push(a.map(String).join(" "));
    this.installClock(w);
    this.scrollHeight = opts.scrollHeight ?? -1;
    this.installGeometry();
    this.doc.write(html);
  }

  // ---- time --------------------------------------------------------------

  private installClock(w: Record<string, unknown>): void {
    const frame = this;
    const RealDate = Date;
    class FakeDate extends RealDate {
      constructor(...a: unknown[]) {
        if (a.length === 0) super(frame.now);
        else super(...(a as [number]));
      }
      static override now(): number {
        return frame.now;
      }
    }
    w.Date = FakeDate;
    const add = (fn: () => void, ms: number): number => {
      const id = this.nextId++;
      this.timers.push({ id, at: this.now + Math.max(0, ms), fn });
      return id;
    };
    w.setTimeout = (fn: () => void, ms = 0) => add(fn, ms);
    w.clearTimeout = (id: number) => {
      this.timers = this.timers.filter((t) => t.id !== id);
    };
    w.requestAnimationFrame = (fn: () => void) => add(fn, 16);
    w.cancelAnimationFrame = w.clearTimeout;
  }

  /** Move the clock forward, running every timer that falls due, in order. */
  advance(ms: number): void {
    const end = this.now + ms;
    for (;;) {
      const due = this.timers
        .filter((t) => t.at <= end)
        .sort((a, b) => a.at - b.at || a.id - b.id)[0];
      if (!due) break;
      this.timers = this.timers.filter((t) => t !== due);
      this.now = Math.max(this.now, due.at);
      due.fn();
    }
    this.now = end;
  }

  /** How many timers are still pending. */
  get pending(): number {
    return this.timers.length;
  }

  // ---- geometry ----------------------------------------------------------

  private paragraphs(): Element[] {
    return Array.from(this.doc.querySelectorAll("#art [data-i]"));
  }

  private installGeometry(): void {
    const frame = this;
    const win = this.win;
    const proto = (win as unknown as { Element: { prototype: object } }).Element
      .prototype;
    const rect = (top: number, height: number) => ({
      top,
      bottom: top + height,
      left: 100,
      right: 500,
      width: 400,
      height,
      x: 100,
      y: top,
      toJSON() {},
    });
    const zero = rect(0, 0);
    Object.defineProperty(proto, "getBoundingClientRect", {
      configurable: true,
      value(this: Element) {
        const i = frame.paragraphs().indexOf(this);
        if (i >= 0) return rect(100 + i * 120 - win.scrollY, 100);
        return zero;
      },
    });
    Object.defineProperty(proto, "scrollHeight", {
      configurable: true,
      get(this: Element) {
        if (this !== frame.doc.documentElement) return 0;
        return frame.scrollHeight >= 0
          ? frame.scrollHeight
          : 100 + frame.paragraphs().length * 120 + win.innerHeight;
      },
    });
    Object.defineProperty(proto, "scrollIntoView", {
      configurable: true,
      value(this: Element) {
        const i = frame.paragraphs().indexOf(this);
        if (i < 0) return;
        frame.scrolledTo.push(i);
        win.scrollTo(0, Math.max(0, 100 + i * 120 + 50 - win.innerHeight / 2));
      },
    });
    const range = (win as unknown as { Range: { prototype: object } }).Range
      .prototype;
    Object.defineProperty(range, "getBoundingClientRect", {
      configurable: true,
      value() {
        return rect(150 - win.scrollY, 20);
      },
    });
  }

  // ---- driving -----------------------------------------------------------

  $<T extends Element = HTMLElement>(sel: string): T {
    const el = this.doc.querySelector(sel);
    if (!el) throw new Error(`no element matches ${sel}`);
    return el as unknown as T;
  }

  all(sel: string): Element[] {
    return Array.from(this.doc.querySelectorAll(sel));
  }

  /** A key on `target` (the document body by default). */
  key(
    key: string,
    target: Element | Document = this.doc,
    init: Record<string, unknown> = {},
  ): KeyboardEvent {
    const ev = new this.win.KeyboardEvent("keydown", {
      key,
      bubbles: true,
      cancelable: true,
      ...init,
    });
    target.dispatchEvent(ev as unknown as Event);
    return ev as unknown as KeyboardEvent;
  }

  click(el: Element): void {
    el.dispatchEvent(
      new this.win.MouseEvent("click", {
        bubbles: true,
        cancelable: true,
      }) as unknown as Event,
    );
  }

  /** Scroll to `y` and let the frame's scroll handler run (it works on animation frames). */
  scroll(y: number): void {
    this.win.scrollTo(0, y);
    this.fire(this.win, "scroll");
    this.advance(16);
  }

  /** Select `start..end` of paragraph `i`'s text, then run the selectionchange debounce. */
  select(i: number, start: number, end: number): void {
    const p = this.paragraphs()[i];
    if (!p) throw new Error(`no paragraph ${i}`);
    const a = locate(p, start);
    const b = locate(p, end);
    const r = this.doc.createRange();
    r.setStart(a.node, a.offset);
    r.setEnd(b.node, b.offset);
    const sel = this.win.getSelection();
    sel.removeAllRanges();
    sel.addRange(r as never);
    this.settleSelection();
  }

  /** Select from `start` in paragraph `i` to `end` in paragraph `j`. */
  selectAcross(i: number, start: number, j: number, end: number): void {
    const ps = this.paragraphs();
    const a = locate(ps[i] as Element, start);
    const b = locate(ps[j] as Element, end);
    const r = this.doc.createRange();
    r.setStart(a.node, a.offset);
    r.setEnd(b.node, b.offset);
    const sel = this.win.getSelection();
    sel.removeAllRanges();
    sel.addRange(r as never);
    this.settleSelection();
  }

  clearSelection(): void {
    this.win.getSelection().removeAllRanges();
    this.settleSelection();
  }

  private settleSelection(): void {
    this.fire(this.doc, "selectionchange");
    this.advance(250);
  }

  /** The text of paragraph `i`, as the script sees it. */
  text(i: number): string {
    return this.paragraphs()[i]?.textContent ?? "";
  }

  /** Take (and forget) what was posted so far. */
  take(): Posted[] {
    return this.posts.splice(0);
  }

  /** A plain event (`scroll`, `pagehide`, `selectionchange`...) on the window or the document. */
  fire(target: Window | Document, type: string): void {
    (target as unknown as EventTarget).dispatchEvent(
      new this.win.Event(type) as unknown as Event,
    );
  }

  /** Select a ready-made range, as the user's drag would, and let the debounce run. */
  selectRange(r: Range): void {
    const sel = this.win.getSelection();
    sel.removeAllRanges();
    sel.addRange(r as never);
    this.settleSelection();
  }

  hidden(id: string): boolean {
    return Boolean((this.doc.getElementById(id) as HTMLElement).hidden);
  }

  close(): void {
    this.win.close();
  }
}

/** The text node and offset that sit `offset` UTF-16 units into `el`'s `textContent`. */
export function locate(
  el: Element,
  offset: number,
): { node: Node; offset: number } {
  let left = offset;
  let last: { node: Node; offset: number } | null = null;
  const walk = (n: Node): { node: Node; offset: number } | null => {
    for (const c of Array.from(n.childNodes)) {
      if (c.nodeType === 3) {
        const len = (c.textContent ?? "").length;
        last = { node: c, offset: len };
        if (left <= len) return { node: c, offset: left };
        left -= len;
      } else if (c.nodeType === 1) {
        const hit = walk(c);
        if (hit) return hit;
      }
    }
    return null;
  };
  const hit = walk(el) ?? last;
  if (!hit) throw new Error(`offset ${offset} is outside the paragraph`);
  return hit;
}

// ---- documents ------------------------------------------------------------

/** `key:: value` lines at the top of a demo page. */
export function demoProps(slug: string): Record<string, string> {
  const props: Record<string, string> = {};
  const md = readFileSync(join(DEMO, "pages", `${slug}.md`), "utf8");
  for (const line of md.split("\n")) {
    const m = /^([a-z-]+):: (.*)$/.exec(line);
    if (!m) break;
    props[m[1] as string] = m[2] as string;
  }
  return props;
}

export const ARTICLE = "a-small-case-for-slow-mail";

/** A context whose `assets.readText` reads the demo workspace. */
export function demoCtx(store: Record<string, unknown> = {}, md?: string): PluginContext {
  const f = fakeCtx();
  for (const [k, v] of Object.entries(store)) f.store.set(k, v);
  const readText = (path: string): string | null => {
    if (md !== undefined) return md;
    try {
      return readFileSync(join(DEMO, path), "utf8");
    } catch {
      return null;
    }
  };
  return {
    ...f.ctx,
    assets: { readText },
    log: { info() {}, error() {}, warn() {} },
  } as unknown as PluginContext;
}

export interface HighlightSeed {
  id: string;
  at: string;
  quote?: string;
  notes?: string[];
}

/** The demo article as a page, with `reading`, `progress` and highlights as asked. */
export function demoPage(
  over: Record<string, string> = {},
  highlights: HighlightSeed[] = [],
  slug = ARTICLE,
): PageViewPage {
  const blocks = highlights.flatMap((h) => [
    block(h.id, slug, `> ${h.quote ?? "quote"}`, { at: h.at }),
    ...(h.notes ?? []).map((n, i) =>
      block(`${h.id}-n${i}`, slug, n, undefined, h.id),
    ),
  ]);
  return {
    slug,
    title: slug,
    kind: "page",
    props: { ...demoProps(slug), ...over },
    blocks,
    form: "rich",
  };
}

/** Pull the plugin's declared command ids out of plugin.json. */
export function declaredCommands(): string[] {
  const manifest = JSON.parse(
    readFileSync(join(import.meta.dir, "..", "plugin.json"), "utf8"),
  ) as {
    contributes: { commands: { id: string }[] };
  };
  return manifest.contributes.commands.map((c) => c.id);
}

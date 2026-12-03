/**
 * The long-press menu drawn by the OS, not by the webview.
 *
 * **JS stays the owner of the actions**: ids, labels, sections, glyphs
 * and the destructive flag go over the bridge, `onSelect` never does.
 * Native presents the rows and answers with the id picked, or `null`
 * when the user dismissed it. Where a row sits (its section, the Copy
 * submenu) is `@outl/shared/context-actions`' `layoutContextMenu`, the
 * same for every client.
 *
 * Two ways in, by platform:
 *
 * - **iOS recognises the hold itself** (`OutlContextMenu.swift`, a
 *   `UIContextMenuInteraction` on the webview): the row lifts, the
 *   background blurs, the menu is the system's. Its delegate has to
 *   answer synchronously whether a point is a target, before any message
 *   from that touch could arrive, so the page keeps native told where the
 *   visible, enabled targets are ({@link registerNativeMenuTarget},
 *   {@link flushNativeMenuTargets}). Native then asks for the rows with
 *   `window.__outlContextMenuRows(id, x, y)` ({@link answerNativeMenuRequest}),
 *   which hit-tests the held point again, opens the menu the way the JS
 *   hold would have and returns what the caller handed
 *   {@link openNativeMenu}. Native announces this mode through the bridge
 *   handshake; until it does, nothing changes.
 * - **Android (and an iOS shell that predates the interaction)** keeps
 *   the JS hold: {@link openNativeMenu} posts `{ token, entries, anchor }`
 *   and native draws a `PopupMenu` (`OutlContextMenu.kt`).
 *
 * Both answer through `window.__outlApplyContextMenu({ token, id })`. The
 * picked row runs **synchronously inside that call**: WKWebView evaluates
 * native's script as a user gesture, and a row that ends in a text field
 * (`armsKeyboard`) needs one to raise the keyboard.
 *
 * Every way of not having a native menu (a browser, Vitest, a bridge
 * that is not registered yet, one that throws) makes
 * {@link openNativeMenu} answer `false`, and the caller shows the HTML
 * sheet instead. Nothing becomes unreachable because a bridge is missing.
 *
 * `setNativeMenuBackend` is the seam the tests use.
 */
import {
  layoutContextMenu,
  contextActionSpec,
  type ContextSection,
} from "@outl/shared/context-actions";

import type { PressAnchor } from "./long-press";
import { installNativeBridge, postToNative } from "./native-bridge";

/** One row a caller hands in. */
export interface NativeMenuRow {
  id: string;
  label: string;
  /** Red on iOS and drawn last on both platforms. */
  destructive?: boolean;
  /** For a row `@outl/shared/context-actions` has no spec for; a shared
   *  action's own section and glyph always win. */
  section?: ContextSection;
  /** SF Symbol name, same rule as `section`. */
  symbol?: string;
  onSelect: () => void;
}

/** One row as native draws it. */
export interface NativeMenuEntry {
  id: string;
  label: string;
  destructive: boolean;
  section: ContextSection;
  /** SF Symbol name; `null` draws no glyph. */
  symbol: string | null;
}

/** A submenu inside a section (the Copy rows). */
export interface NativeMenuGroup {
  label: string;
  symbol: string;
  children: NativeMenuEntry[];
}

/** One band of the menu, separated from the next by the OS. */
export interface NativeMenuSection {
  section: ContextSection;
  items: (NativeMenuEntry | NativeMenuGroup)[];
}

export interface NativeMenuBackend {
  /**
   * Present `sections`, pointing at `anchor` where the platform has an
   * arrow. Returns `false` when there is no native menu here; otherwise
   * calls `done` with the picked id, or `null` on cancel.
   */
  open(
    sections: NativeMenuSection[],
    anchor: PressAnchor | null,
    done: (id: string | null) => void,
  ): boolean;
}

const BRIDGE = "ContextMenu";

type MenuWin = Window & {
  __outlApplyContextMenu?: (raw: unknown) => void;
  __outlContextMenuRows?: (id: number, x?: number, y?: number) => string | null;
};

let token = 0;
/** The menu native may still answer. Kept past a cancel, because a pick
 *  can follow it (see `openNativeMenu`); the next menu replaces it. */
let pending: { token: number; done: (id: string | null) => void } | null = null;
/** iOS draws its own menu on a long-press (see the module doc). */
let interaction = false;

function parseMessage(
  raw: unknown,
): { token?: unknown; id?: unknown; interaction?: unknown } | null {
  try {
    const value = typeof raw === "string" ? JSON.parse(raw) : raw;
    return value && typeof value === "object" ? value : null;
  } catch {
    return null;
  }
}

/** Everything native sends on this bridge: the announcement, or an answer. */
function onMessage(raw: unknown): void {
  const msg = parseMessage(raw);
  if (!msg) return;
  if (msg.interaction === true) {
    interaction = true;
    watchTargets();
    return;
  }
  if (!pending || msg.token !== pending.token) return;
  const current = pending;
  if (typeof msg.id === "string") pending = null;
  current.done(typeof msg.id === "string" ? msg.id : null);
}

/** The anchor in document CSS px, which is what native converts from. */
function toDocument(anchor: PressAnchor | null): PressAnchor | null {
  if (!anchor) return null;
  return {
    x: anchor.x + (window.scrollX || 0),
    y: anchor.y + (window.scrollY || 0),
    width: anchor.width,
    height: anchor.height,
  };
}

const bridgeBackend: NativeMenuBackend = {
  open(sections, anchor, done) {
    // The shell recognises its own hold and draws no menu on request:
    // posting one would open nothing. The caller draws its sheet.
    if (interaction) return false;
    (window as MenuWin).__outlApplyContextMenu = onMessage;
    const previous = pending;
    const next = { token: ++token, done };
    pending = next;
    const entries = flatten(sections);
    if (!postToNative(BRIDGE, { token: next.token, entries, anchor: toDocument(anchor) })) {
      pending = previous;
      return false;
    }
    // One menu at a time: the one this replaced will never answer.
    previous?.done(null);
    return true;
  },
};

let backend: NativeMenuBackend = bridgeBackend;

/** Swap the backend; `null` restores the bridge. Tests only. */
export function setNativeMenuBackend(next: NativeMenuBackend | null): void {
  backend = next ?? bridgeBackend;
  pending = null;
}

function toEntry(r: NativeMenuRow): NativeMenuEntry {
  const spec = contextActionSpec(r.id);
  return {
    id: r.id,
    label: r.label,
    destructive: r.destructive === true,
    section: spec?.section ?? r.section ?? (r.destructive ? "danger" : "other"),
    symbol: spec?.symbol ?? r.symbol ?? null,
  };
}

/** The rows as bands, in drawing order (`layoutContextMenu`'s rules). */
export function layoutNativeMenuSections(rows: NativeMenuRow[]): NativeMenuSection[] {
  return layoutContextMenu(rows).map(({ section, items }) => ({
    section,
    items: items.map((item) =>
      item.kind === "row"
        ? toEntry(item.row)
        : { label: item.label, symbol: item.symbol, children: item.rows.map(toEntry) },
    ),
  }));
}

function flatten(sections: NativeMenuSection[]): NativeMenuEntry[] {
  return sections.flatMap((s) =>
    s.items.flatMap((item) => ("children" in item ? item.children : [item])),
  );
}

/** The rows in drawing order, one flat list (Android's `PopupMenu`). */
export function layoutNativeMenu(rows: NativeMenuRow[]): NativeMenuEntry[] {
  return flatten(layoutNativeMenuSections(rows));
}

// ── Answering iOS's request ─────────────────────────────────────

/** Armed only while {@link answerNativeMenuRequest} runs the press's
 *  `open`, so the menu that opens lands here instead of being posted. */
let capturing = false;
type Captured = { sections: NativeMenuSection[]; done: (id: string | null) => void };
let captured: Captured | null = null;

/**
 * Present `rows` as the OS's menu. `true` once native took it: the
 * picked row's `onSelect`, or `onCancel`, runs later.
 * `false` when nothing was presented, and the caller shows its own sheet.
 *
 * A pick runs once, and a cancel runs once, and a pick still runs after
 * a cancel: UIKit may report the menu ending before it calls the chosen
 * action, and the row the user tapped is the one that has to happen.
 */
export function openNativeMenu(
  rows: NativeMenuRow[],
  opts: { anchor?: PressAnchor | null; onCancel?: () => void } = {},
): boolean {
  if (rows.length === 0) return false;
  let picked = false;
  let cancelled = false;
  const done = (id: string | null) => {
    if (picked) return;
    const row = id === null ? undefined : rows.find((r) => r.id === id);
    if (row) {
      picked = true;
      row.onSelect();
      return;
    }
    if (cancelled) return;
    cancelled = true;
    opts.onCancel?.();
  };
  const sections = layoutNativeMenuSections(rows);
  if (capturing) {
    captured = { sections, done };
    return true;
  }
  try {
    return backend.open(sections, opts.anchor ?? null, done);
  } catch {
    return false;
  }
}

/** True once native announced it recognises the hold itself. */
export function nativeMenuInteraction(): boolean {
  return interaction;
}

// ── The targets iOS hit-tests ───────────────────────────────────

/** The kinds of thing a hold opens a menu on. Native only logs it. */
export type NativeMenuTargetKind = "block" | "backlink" | "page";

/** What a registered target does when native asks for its menu. */
export interface NativeMenuTargetHooks {
  /** What the JS hold would have run: opens the caller's menu through
   *  {@link openNativeMenu}. Return `false` to refuse. */
  open: () => void | boolean;
  /** A target that is disabled right now is not published, so a hold on
   *  it (a row being edited, with its text field) stays WebKit's. */
  disabled?: () => boolean;
  /** The menu opened: the click the hold leaves behind is not a tap. */
  opened?: () => void;
}

interface Target extends NativeMenuTargetHooks {
  id: number;
  kind: NativeMenuTargetKind;
  el: Element;
  /** The scroll container the row is clipped by; `undefined` until asked. */
  clip?: Element | null;
}

let targetSeq = 0;
const targets = new Map<number, Target>();
let byElement = new WeakMap<Element, Target>();

/** After the last layout change, scroll or mutation: one read per settle,
 *  never one per scroll event. */
const PUBLISH_MS = 80;
let publishTimer: ReturnType<typeof setTimeout> | undefined;
let lastPublished = "";
/** Rows the IntersectionObserver reported off screen, which are not
 *  measured. A row it has not reported on yet is measured. */
let offScreen = new WeakSet<Element>();
let watcher: { io: IntersectionObserver | null; stop: () => void } | null = null;

/**
 * `el` opens a menu on a hold. iOS's delegate has to answer "is there a
 * menu here" synchronously, so the page keeps native told where every
 * visible, enabled target is ({@link flushNativeMenuTargets}), and which
 * one the finger is on is decided again, from the point, when native
 * asks for the rows ({@link answerNativeMenuRequest}). Returns the
 * disposer: a target that is gone answers nothing.
 */
export function registerNativeMenuTarget(
  kind: NativeMenuTargetKind,
  el: Element,
  hooks: NativeMenuTargetHooks,
): () => void {
  const target: Target = { id: ++targetSeq, kind, el, ...hooks };
  targets.set(target.id, target);
  byElement.set(el, target);
  watcher?.io?.observe(el);
  schedulePublish();
  return () => {
    if (!targets.delete(target.id)) return;
    if (byElement.get(el) === target) {
      byElement.delete(el);
      watcher?.io?.unobserve(el);
      offScreen.delete(el);
    }
    schedulePublish();
  };
}

function schedulePublish(): void {
  if (!interaction) return;
  if (publishTimer !== undefined) clearTimeout(publishTimer);
  publishTimer = setTimeout(flushNativeMenuTargets, PUBLISH_MS);
}

function usable(t: Target): boolean {
  return targets.get(t.id) === t && t.el.isConnected && !(t.disabled?.() ?? false);
}

/** The part of `t` the user can see, in viewport px, or `null`. */
function visibleRect(t: Target): DOMRect | null {
  const r = t.el.getBoundingClientRect();
  let left = Math.max(r.left, 0);
  let top = Math.max(r.top, 0);
  let right = Math.min(r.right, window.innerWidth);
  let bottom = Math.min(r.bottom, window.innerHeight);
  if (t.clip === undefined) t.clip = t.el.parentElement?.closest(".ios-scroll") ?? null;
  if (t.clip) {
    const c = t.clip.getBoundingClientRect();
    left = Math.max(left, c.left);
    top = Math.max(top, c.top);
    right = Math.min(right, c.right);
    bottom = Math.min(bottom, c.bottom);
  }
  if (right <= left || bottom <= top) return null;
  return new DOMRect(left, top, right - left, bottom - top);
}

/** Something drawn over the row (a sheet, its backdrop) owns the touch. */
function covered(t: Target, r: DOMRect): boolean {
  if (typeof document.elementFromPoint !== "function") return false;
  const hit = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
  return hit !== null && !t.el.contains(hit);
}

/**
 * Tells native where the targets are now, in document px. Runs on its
 * own after a debounce; exported for the tests. Measures only what is on
 * screen, and posts nothing when nothing moved.
 */
export function flushNativeMenuTargets(): void {
  if (publishTimer !== undefined) clearTimeout(publishTimer);
  publishTimer = undefined;
  if (!interaction) return;
  const sx = window.scrollX || 0;
  const sy = window.scrollY || 0;
  const out: { id: number; kind: NativeMenuTargetKind; x: number; y: number; width: number; height: number }[] = [];
  for (const t of targets.values()) {
    if (offScreen.has(t.el)) continue;
    if (!usable(t)) continue;
    const r = visibleRect(t);
    if (!r || covered(t, r)) continue;
    out.push({ id: t.id, kind: t.kind, x: r.left + sx, y: r.top + sy, width: r.width, height: r.height });
  }
  const json = JSON.stringify(out);
  if (json === lastPublished) return;
  lastPublished = json;
  postToNative(BRIDGE, { targets: out });
}

/** Starts keeping native told, once it announced it hit-tests itself. */
function watchTargets(): void {
  lastPublished = "";
  if (watcher) {
    schedulePublish();
    return;
  }
  const io =
    typeof IntersectionObserver === "function"
      ? new IntersectionObserver((entries) => {
          for (const e of entries) {
            if (e.isIntersecting) offScreen.delete(e.target);
            else offScreen.add(e.target);
          }
          schedulePublish();
        })
      : null;
  for (const t of targets.values()) io?.observe(t.el);
  const mo =
    typeof MutationObserver === "function" ? new MutationObserver(schedulePublish) : null;
  mo?.observe(document.body, {
    childList: true,
    subtree: true,
    attributes: true,
    attributeFilter: ["class", "style", "hidden"],
  });
  const opts = { capture: true, passive: true } as const;
  document.addEventListener("scroll", schedulePublish, opts);
  window.addEventListener("resize", schedulePublish);
  watcher = {
    io,
    stop() {
      io?.disconnect();
      mo?.disconnect();
      document.removeEventListener("scroll", schedulePublish, opts);
      window.removeEventListener("resize", schedulePublish);
    },
  };
  schedulePublish();
}

/** The registered target `el` belongs to, walking up from the hit. */
function targetAt(el: Element | null): Target | null {
  for (let n = el; n; n = n.parentElement) {
    const t = byElement.get(n);
    if (t) return t;
  }
  return null;
}

/**
 * Which target the hold is on. The point native held, when it sent one,
 * is the authority: the list native hit-tested may be one layout old, and
 * a row disposed mid-hold, covered by a sheet or now being edited must
 * not open a menu.
 */
function resolveTarget(id: number, x?: number, y?: number): Target | null {
  if (typeof x === "number" && typeof y === "number" && typeof document.elementFromPoint === "function") {
    const t = targetAt(
      document.elementFromPoint(x - (window.scrollX || 0), y - (window.scrollY || 0)),
    );
    return t && usable(t) ? t : null;
  }
  const t = targets.get(id);
  return t && usable(t) ? t : null;
}

/**
 * Native's request for the rows of target `id`, held at document point
 * (`x`, `y`), as JSON `{ token, sections }`, or `null` when nothing there
 * opens a menu (gone, disabled, covered, or the caller refused). Opens the
 * menu exactly the way the JS hold does, so the caller's code path is one.
 */
export function answerNativeMenuRequest(id: number, x?: number, y?: number): string | null {
  const target = resolveTarget(id, x, y);
  if (!target) return null;
  // Whatever native said about the menu before this one, it is over: its
  // state closes first, or a menu still flagged open never sees this
  // opening.
  if (pending) {
    const previous = pending;
    pending = null;
    previous.done(null);
  }
  capturing = true;
  captured = null;
  try {
    target.open();
  } catch {
    captured = null;
  } finally {
    capturing = false;
  }
  // Written by `openNativeMenu` inside `open()`; TS cannot see that.
  const got = captured as Captured | null;
  captured = null;
  if (!got) return null;
  target.opened?.();
  pending = { token: ++token, done: got.done };
  return JSON.stringify({ token: pending.token, sections: got.sections });
}

let installed = false;

/**
 * Wires the bridge at boot: the announcement handshake, the reply hook
 * and the request hook native calls.
 */
export function installNativeContextMenu(): void {
  if (installed) return;
  installed = true;
  (window as MenuWin).__outlContextMenuRows = answerNativeMenuRequest;
  installNativeBridge(BRIDGE, onMessage);
}

/** Tests only: back to a page that has heard nothing from native. */
export function resetNativeMenu(): void {
  interaction = false;
  pending = null;
  captured = null;
  capturing = false;
  installed = false;
  watcher?.stop();
  watcher = null;
  offScreen = new WeakSet();
  targets.clear();
  byElement = new WeakMap();
  if (publishTimer !== undefined) clearTimeout(publishTimer);
  publishTimer = undefined;
  lastPublished = "";
}

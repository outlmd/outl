/**
 * Keyboard reach for the window chrome: everything the mouse can hit,
 * the keyboard can reach without a chord to memorise.
 *
 * - Toolbars and lists use roving focus: Tab enters once, arrows move
 *   inside, Home/End jump to the ends, and it wraps.
 * - F6 / Shift+F6 cycle the regions marked `data-outl-region`
 *   (sidebar, outline, backlinks header, chrome), the convention native
 *   apps use.
 * - Esc from the sidebar, the chrome or the backlinks header puts you
 *   back in the outline.
 * - The page header is a roving group of its own
 *   ({@link pageHeaderKeydown}), so the title's rename door and the two
 *   icon buttons beside the slug need no chord to reach.
 *
 * Text fields are skipped on purpose: arrows there move the caret.
 */

import { createEffect, createMemo, type Resource } from "solid-js";

const FOCUSABLE =
  'button:not([disabled]), a[href], [role="button"]:not([aria-disabled="true"]), [tabindex]:not([tabindex="-1"]), input, select, textarea';

export type Orientation = "horizontal" | "vertical";

/** Inputs whose arrows mean nothing, so the list may take them. */
const ARROWLESS_INPUTS = new Set(["checkbox", "button", "submit", "reset"]);

function isTextField(el: Element | null): boolean {
  if (!el) return false;
  const tag = el.tagName;
  if (tag === "INPUT") return !ARROWLESS_INPUTS.has((el as HTMLInputElement).type);
  return tag === "TEXTAREA" || tag === "SELECT" || (el as HTMLElement).isContentEditable;
}

function visible(el: HTMLElement): boolean {
  return !el.closest("[hidden],[inert]");
}

function focusables(root: Element, selector: string = FOCUSABLE): HTMLElement[] {
  return Array.from(root.querySelectorAll<HTMLElement>(selector)).filter(visible);
}

/**
 * The item focus belongs to, which is not always the item focus is *on*.
 *
 * Only resolved when the caller narrowed the stops: without `items`
 * every focusable is its own stop, so there is nothing to resolve and
 * walking up would change behaviour for every caller that passes
 * nothing.
 *
 * **Not `closest`.** That answers only the nested shape, and the panel
 * this was written for does not have it: `TrashPanel`'s Restore button
 * is the row's *sibling* inside a flex wrapper, so `closest` finds
 * nothing and the index stays `-1`. The question is "which item does
 * this focus belong to", and the answer that covers both shapes is the
 * innermost ancestor that **is, or holds,** an item.
 *
 * The walk stops *before* `container`: the container holds every item,
 * so including it would answer "the first one" for anything — which is
 * the `-1 → 0` jump this exists to remove, wearing a different mask.
 * Focus genuinely outside every item keeps today's `-1`, so an arrow
 * from the container itself still enters at the top.
 */
function activeItem(container: HTMLElement, items?: string): HTMLElement | null {
  const active = document.activeElement as HTMLElement | null;
  if (!items || !active) return active;
  for (let n: HTMLElement | null = active; n && n !== container; n = n.parentElement) {
    if (n.matches(items)) return n;
    const held = n.querySelector<HTMLElement>(items);
    if (held) return held;
  }
  return active;
}

/**
 * Wire as `onKeyDown` on a toolbar or list container. With
 * `includeFields` (forms such as Settings) arrows can land on a text
 * field or select too; once there, arrows belong to it again.
 *
 * `items` narrows what counts as a stop, for a list whose rows contain
 * controls. {@link FOCUSABLE} is a *selector list*, so `button` matches
 * on its own tag and `tabindex="-1"` on a button removes nothing — a
 * row holding a button is therefore two arrow stops, and arrowing off
 * row 0 lands on row 0's own button instead of row 1. Passing the row
 * selector makes the container say what its items are rather than
 * leaving a generic selector to guess, which is the only thing that can
 * answer it: whether a descendant is a *stop* or part of the row is the
 * container's question, not the element's.
 *
 * Narrowing the stops is only half of it: focus can still be **on** one
 * of the controls a narrowed `items` excluded, because clicking a
 * button focuses it (WebKitGTK, the Linux desktop runtime) and a
 * mutation that then refuses leaves it there. `indexOf` answered `-1`
 * for that, `(-1 + 1) % len` is `0`, and ArrowDown from a focused
 * button jumped to row 0 while ArrowUp landed on row n-2. So the active
 * element is resolved **up** to the item that contains it before the
 * index is taken — the same question `items` answers, asked of focus
 * rather than of the walk.
 */
export function rovingKeydown(
  e: KeyboardEvent,
  orientation: Orientation,
  opts: { includeFields?: boolean; items?: string } = {},
): void {
  const container = e.currentTarget as HTMLElement | null;
  if (!container || isTextField(e.target as Element)) return;
  const [prev, next] = orientation === "horizontal" ? ["ArrowLeft", "ArrowRight"] : ["ArrowUp", "ArrowDown"];
  if (![prev, next, "Home", "End"].includes(e.key)) return;
  const items = focusables(container, opts.items).filter(
    (el) => opts.includeFields || !isTextField(el),
  );
  if (items.length === 0) return;
  const active = activeItem(container, opts.items);
  const at = active ? items.indexOf(active) : -1;
  let to: number;
  if (e.key === "Home") to = 0;
  else if (e.key === "End") to = items.length - 1;
  else to = (at + (e.key === next ? 1 : -1) + items.length) % items.length;
  e.preventDefault();
  items[to].focus();
}

/**
 * Marks a page-header control as one of the header's arrow stops: the
 * title's rename affordance, Attach file, Page history, and the page
 * property band's open / close toggle.
 *
 * A selector and not a component, because the stops do not share a
 * parent — the title is the `<h1>`, two are in the eyebrow row above
 * it, the band sits below it — and "which of my descendants is a stop" is the
 * container's question to answer ({@link rovingKeydown}'s `items`).
 */
export const PAGE_HEADER_STOP = "[data-outl-header-stop]";

/**
 * Wire as `onKeyDown` on the element holding every stop of one page: a
 * stream day's header, or the outline `<main>` on a single page, whose
 * property band sits in the scroller.
 *
 * The header's controls are **chrome, not catalog actions**: the title
 * is a door to renaming, not an `Action` with a chord — minting one
 * cascades through four exhaustive `match`es, a generated parity doc
 * and a TS parity test, and binds every client to a verdict. So they
 * get reach instead, which is this module's job.
 *
 * Two guards, both load-bearing:
 *
 * - **Only from a stop.** The header also holds the page's property
 *   chips and their value fields, which `items` correctly excludes from
 *   the stop list — but an arrow pressed *there* would resolve to index
 *   `-1`, and `(-1 + 1) % len` is `0`, so it would jump to the title.
 * - **A consumed arrow stops here.** The Normal-mode dispatcher listens
 *   on `window` and reads arrows as cursor movement; an arrow the header
 *   just used is not also a request to move the selection.
 */
export function pageHeaderKeydown(e: KeyboardEvent): void {
  if (!(e.target as HTMLElement | null)?.closest?.(PAGE_HEADER_STOP)) return;
  rovingKeydown(e, "horizontal", { items: PAGE_HEADER_STOP });
  if (e.defaultPrevented) e.stopPropagation();
}

/**
 * The Backlinks header's arrow stops: the fold toggle, a chip's ×, the
 * filter button and the order toggle.
 *
 * Chrome, not catalog actions, for the reason {@link PAGE_HEADER_STOP}
 * gives. Nothing else in the section is a stop: the rows are the cursor
 * region's (`j` / `k`), and the Nested pages / Mentions headers stay
 * pointer-only like their rows.
 */
export const BACKLINKS_STOP = "[data-backlinks-stop]";

/**
 * Wire as `onKeyDown` on the Backlinks `<header data-outl-region>`.
 *
 * Only from a stop, then a horizontal roving group. Two rules that are
 * not obvious, both from the dispatcher listening on `window`:
 *
 * - **Enter and Space are the button's.** A focused `<button>` resolves
 *   to Normal mode, where Enter is `OpenRefUnderCursor` and the
 *   dispatcher `preventDefault`s it, so the button would never
 *   activate. Stopping propagation here, without `preventDefault`, lets
 *   the native activation run and keeps the dispatcher out of it.
 * - **A consumed arrow stops too**, as {@link pageHeaderKeydown} does.
 */
export function backlinksHeaderKeydown(e: KeyboardEvent): void {
  if (!(e.target as HTMLElement | null)?.closest?.(BACKLINKS_STOP)) return;
  if (e.key === "Enter" || e.key === " ") {
    e.stopPropagation();
    return;
  }
  rovingKeydown(e, "horizontal", { items: BACKLINKS_STOP });
  if (e.defaultPrevented) e.stopPropagation();
}

/**
 * Land focus on a list's first row once per open, when the rows arrive.
 *
 * {@link rovingKeydown} only moves focus that is already inside the
 * list, so something has to put it there first. Two rules make that
 * subtle enough to own in one place, both learned from the panels that
 * call this:
 *
 * - **Once per open, not once per fetch.** Every mutation in a panel
 *   refetches, and a rule keyed on the data throws the user back to the
 *   top each time.
 * - **Not while loading.** On a reopen the resource still holds the
 *   previous open's rows until the fresh fetch lands, and focus landed
 *   on one of those is lost the moment they are replaced.
 *
 * Call it from the component body: it owns a `createEffect`, so it needs
 * a Solid owner. The row is resolved inside a microtask, after render.
 */
export function focusFirstRowOnOpen<T>(
  open: () => boolean,
  rows: Resource<T>,
  list: () => HTMLElement | undefined,
  rowSelector: string,
): void {
  let focused = false;
  createEffect(() => {
    if (!open()) focused = false;
    else if (!focused && !rows.loading && rows()) {
      focused = true;
      queueMicrotask(() => list()?.querySelector<HTMLElement>(rowSelector)?.focus());
    }
  });
}

/**
 * Keep the keyboard cursor on screen.
 *
 * `j` / `k` moved the selection and nothing moved the page with it, so
 * the cursor walked off the bottom and kept going: on an 80-row page,
 * 60 presses left the view still showing row 1 with the selection
 * ~55 rows below the fold. Pressing `j` then looks like it does
 * nothing, which reads as "navigation is skipping". vim scrolls its
 * buffer for exactly this reason. `zz` (`CenterViewport`) was the only
 * way back, and a key has to be known about before it can be pressed.
 *
 * `block: "nearest"` is deliberate: centring on every keypress makes
 * the page lurch under someone stepping one row at a time, and nearest
 * does nothing at all while the row is already visible — so this is
 * inert for the common case and only acts at the edges.
 *
 * Keyed on the id rather than wired into the two movement handlers, so
 * every path that moves the cursor inherits it: `g g`, `G`, a search
 * hit, a jump out of a panel.
 *
 * `attr` names the row attribute the id is found under. The page has
 * two cursors and each needs its own follower: the outline's rows carry
 * `data-block-id`, the backlinks section's carry `data-backlink-row`
 * (a row key, `lib/cursor-region.ts`). With only the outline followed,
 * `j` past the last block put the cursor in the backlinks and the page
 * stayed where it was while the cursor walked below the fold.
 *
 * The memo is what makes "follow the cursor" mean *the cursor moved*.
 * `backlinkCursor()` also reads the section's visibility and row count,
 * so without it a backlinks refetch would re-scroll, yanking the view
 * back to a row the user had scrolled away from with the mouse.
 */
export function followSelection(
  selected: () => string | null,
  attr: RowAttr = "data-block-id",
): void {
  const id = createMemo(selected);
  createEffect(() => {
    const at = id();
    if (!at) return;
    reveal(attr, at, "nearest");
  });
}

type RowAttr = "data-block-id" | "data-backlink-row";

/**
 * Scroll a block's row into view if it is not already. Split out of
 * {@link followSelection} so a move, which changes the order and not the
 * selection, can ask for the same thing. Deferred a microtask: the row
 * may be rendering in this same tick.
 *
 * `block` defaults to `"nearest"`, so every existing caller keeps its
 * behaviour; a navigation that lands on a block (a backlink's
 * breadcrumb) asks for `"center"`.
 */
export function revealBlock(
  id: string,
  block: ScrollLogicalPosition = "nearest",
): void {
  reveal("data-block-id", id, block);
}

function reveal(attr: RowAttr, id: string, block: ScrollLogicalPosition): void {
  queueMicrotask(() => {
    document
      .querySelector<HTMLElement>(`[${attr}="${CSS.escape(id)}"]`)
      ?.scrollIntoView({ block });
  });
}

function regions(): HTMLElement[] {
  return Array.from(document.querySelectorAll<HTMLElement>("[data-outl-region]")).filter(visible);
}

function enter(region: HTMLElement): void {
  if (region.getAttribute("data-outl-region") === "outline") {
    region.focus();
    return;
  }
  (focusables(region)[0] ?? region).focus();
}

/** Move focus to the next (`1`) or previous (`-1`) region. */
export function cycleRegion(dir: 1 | -1): void {
  const all = regions();
  if (all.length === 0) return;
  // The **innermost** region holding focus: the backlinks header sits
  // inside the outline's `<main>`, and the first match would be that
  // `<main>`, so F6 out of the header would re-enter it.
  let at = -1;
  all.forEach((r, i) => {
    if (r.contains(document.activeElement)) at = i;
  });
  const to = at < 0 ? (dir === 1 ? 0 : all.length - 1) : (at + dir + all.length) % all.length;
  enter(all[to]);
}

/** Global F6 and Esc handling. Returns the cleanup. */
export function installRegionKeys(): () => void {
  const onKey = (e: KeyboardEvent) => {
    if (e.key === "F6") {
      e.preventDefault();
      cycleRegion(e.shiftKey ? -1 : 1);
      return;
    }
    if (e.key !== "Escape" || isTextField(document.activeElement)) return;
    const region = (document.activeElement as HTMLElement | null)?.closest("[data-outl-region]");
    const name = region?.getAttribute("data-outl-region");
    if (name === "sidebar" || name === "chrome" || name === "backlinks") {
      const outline = document.querySelector<HTMLElement>('[data-outl-region="outline"]');
      if (outline) {
        e.preventDefault();
        outline.focus();
      }
    }
  };
  window.addEventListener("keydown", onKey);
  return () => window.removeEventListener("keydown", onKey);
}

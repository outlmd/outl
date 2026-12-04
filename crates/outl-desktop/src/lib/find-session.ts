/**
 * The find bar's session: where it was opened from, and the three ways
 * it ends. `<FindBar />` owns the query and the matching; this module
 * owns the state that has to survive the bar, so it is the one writer of
 * the selection on the way out.
 *
 * A module signal and not a `findOpen` store field on purpose: a
 * `*Open` field is a `PanelFlag`, and `togglePanel` could then open a
 * bar with no origin to restore.
 *
 * - **Cancel** (`Esc`) puts the selection, the block being edited (an
 *   outline row or a backlink row) and its caret, focus and the scroll
 *   back where the bar opened.
 * - **Accept** (`Enter`) keeps the hit, and unfolds the blocks above it
 *   through `unfold_ancestors` when it is folded: an `Op::SetCollapsed`
 *   in the log (invariant 7), never a client-side fold.
 * - **Keep** (a click away, another page) keeps whatever the preview
 *   selected and writes nothing.
 */
import { unfoldAncestors } from "@outl/shared/api/commands";
import type { FindHit } from "@outl/shared/find";
import { utf16OffsetToCharOffset } from "@outl/shared/paste";
import { createEffect, createRoot, createSignal, on } from "solid-js";

import { pendingConfirm } from "./confirm";
import { backlinkRowIds, startBacklinkEdit } from "./cursor-region";
import { lookupBlock } from "./handler-context";
import { revealBlock } from "./keyboard-reach";
import { applyView } from "./outline-navigation";
import { quickCaptureOpen } from "./quick-capture";
import { appState, landedMarks, setAppState, type PanelFlag } from "./store";
import { exitVisual } from "./visual-handlers";

/** What `Esc` restores. */
export interface FindOrigin {
  selectedBlockId: string | null;
  selectedBacklinkBlockId: string | null;
  /** The block whose editor was focused, re-entered on cancel. */
  editingBlockId: string | null;
  /** The backlink row whose editor was focused, re-entered on cancel. */
  editingBacklink: { pageId: string; blockId: string; key?: string } | null;
  /** Code point caret inside that editor (`0` from Normal), also where
   *  the first hit is looked for. */
  caret: number;
  /** The outline scroller's `scrollTop`, `null` when not mounted. */
  scrollTop: number | null;
  /** What had focus outside an editor (the sidebar after `F6`, a chrome
   *  button), `null` for nothing: cancel focuses it again. */
  focus: HTMLElement | null;
}

const [origin, setOrigin] = createSignal<FindOrigin | null>(null);

/** The open session's origin, `null` while the bar is closed. */
export const findOrigin = origin;

let focusBar: (() => void) | null = null;

/** `<FindBar />` hands over "focus my input and select the query", so a
 *  second `Cmd+F` reaches an input this module cannot see. */
export function registerFindInput(focus: () => void): () => void {
  focusBar = focus;
  return () => {
    if (focusBar === focus) focusBar = null;
  };
}

function scroller(): HTMLElement | null {
  return document.querySelector<HTMLElement>("[data-outl-scroller]");
}

function outlineRegion(): HTMLElement | null {
  return document.querySelector<HTMLElement>('[data-outl-region="outline"]');
}

/** Read synchronously, from the keydown: the editor still has focus and
 *  its caret, and loses both the moment the bar's input mounts. */
function captureOrigin(): FindOrigin {
  const el = document.activeElement;
  const editing = appState.editingBlockId;
  const backlink = appState.editingBacklink;
  const inEditor = (editing !== null || backlink !== null) && el instanceof HTMLTextAreaElement;
  return {
    selectedBlockId: appState.selectedBlockId ?? editing,
    selectedBacklinkBlockId: appState.selectedBacklinkBlockId,
    editingBlockId: editing,
    editingBacklink: backlink ? { ...backlink } : null,
    caret: inEditor ? utf16OffsetToCharOffset(el.value, el.selectionStart ?? 0) : 0,
    scrollTop: scroller()?.scrollTop ?? null,
    focus: !inEditor && el instanceof HTMLElement && el !== document.body ? el : null,
  };
}

/** The side panels sit beside the page; every other `*Open` flag is a
 *  modal with a backdrop. Listed by exclusion, so a new modal is
 *  covered the day its flag lands. Truthy, not `=== true`: `graphOpen`
 *  is open as `"global"` or `{ focus }`, never `true`. */
const SIDE_PANELS = new Set<PanelFlag>(["sidebarOpen", "backlinksOpen"]);

/**
 * A modal is on screen. `FindInPage` is a `Global` chord, so it reaches
 * the dispatcher from inside the picker's input too; a bar opened then
 * mounts under the modal's backdrop (`z-50` over the bar's `z-30`) and
 * takes its focus, so the modal stops answering keys while what is
 * typed moves a selection nobody can see.
 */
function modalOpen(): boolean {
  if (quickCaptureOpen() || pendingConfirm() !== null) return true;
  return (Object.keys(appState) as Array<keyof typeof appState>).some(
    (k) => k.endsWith("Open") && !SIDE_PANELS.has(k as PanelFlag) && Boolean(appState[k]),
  );
}

/** `FindInPage`: open the bar, or re-focus it and select its query.
 *  Nothing while a modal is up: the dispatcher has already kept the
 *  chord from the webview. */
export function openFind(): void {
  if (origin()) {
    focusBar?.();
    return;
  }
  if (modalOpen()) return;
  stopWaiting?.();
  // The batch toolbar sits where the bar goes, and a Visual range has no
  // meaning once the selection starts following hits.
  if (appState.mode === "vim-visual") exitVisual();
  setOrigin(captureOrigin());
}

/** A block id still on the page, else `null` (a peer deleted it). */
function live(id: string | null): string | null {
  return id && lookupBlock(id) ? id : null;
}

/** The preview's "nothing visible to show": the origin's selection,
 *  without touching focus, which stays in the bar. */
export function previewOrigin(o: FindOrigin): void {
  setAppState({
    selectedBlockId: live(o.selectedBlockId),
    selectedBacklinkBlockId: o.selectedBacklinkBlockId,
  });
}

/** The preview of a visible hit: select its row. Writes nothing. */
export function previewHit(blockId: string): void {
  setAppState({ selectedBlockId: blockId, selectedBacklinkBlockId: null });
}

/** Which editor is mounted, as one comparable value. */
function openEditor(): string | null {
  const row = appState.editingBacklink;
  if (appState.editingBlockId !== null) return `block:${appState.editingBlockId}`;
  return row ? `backlink:${row.key ?? row.blockId}` : null;
}

/** Disposes a re-entry still waiting on a commit (see `reenter`). */
let stopWaiting: (() => void) | null = null;

/**
 * Put the caret back in the editor the bar was opened from, or say
 * there was none. The editor focuses itself on mount and applies
 * `caretIntent`.
 *
 * Opening the bar blurred that editor, and a changed draft commits on
 * blur: `editBlock` round-trips, and only then does the row close its
 * editor. An `Esc` inside that window finds the editor still mounted,
 * so writing the same `editingBlockId` would remount nothing, and the
 * commit would close it a moment later. So it waits for that editor to
 * close, then opens it again; anything else opening meanwhile means the
 * user moved on, and the wait is dropped.
 */
function reenter(o: FindOrigin): boolean {
  const block = live(o.editingBlockId);
  const row = o.editingBacklink;
  const key = row ? (row.key ?? row.blockId) : null;
  const rowOnScreen = key !== null && backlinkRowIds().includes(key);
  if (!block && !rowOnScreen) return false;
  const open = () => {
    if (origin()) return; // the bar was opened again meanwhile
    if (block) {
      setAppState({ caretIntent: o.caret, editingBlockId: block });
    } else if (row && key !== null) {
      setAppState("caretIntent", o.caret);
      startBacklinkEdit({ pageId: row.pageId, blockId: row.blockId }, key);
    }
  };
  const before = openEditor();
  if (before === null) {
    open();
    return true;
  }
  stopWaiting?.();
  createRoot((dispose) => {
    stopWaiting = () => {
      stopWaiting = null;
      dispose();
    };
    createEffect(
      on(
        openEditor,
        (now) => {
          if (now === before) return;
          stopWaiting?.();
          if (now === null) open();
        },
        { defer: true },
      ),
    );
  });
  return true;
}

/** Focus what had it when the bar opened, else the outline. */
function focusBack(el: HTMLElement | null): void {
  if (el?.isConnected) el.focus({ preventScroll: true });
  else outlineRegion()?.focus({ preventScroll: true });
}

function restore(o: FindOrigin): void {
  previewOrigin(o);
  if (!reenter(o)) focusBack(o.focus);
  const top = o.scrollTop;
  if (top !== null) {
    // After the selection's own reveal, which is queued the same way.
    queueMicrotask(() => {
      const s = scroller();
      if (s) s.scrollTop = top;
    });
  }
}

/** `Esc`: close and put everything back. */
export function cancelFind(): void {
  const o = origin();
  if (!o) return;
  setOrigin(null);
  restore(o);
}

/** A click away or another page: keep the previewed selection. */
export function keepFind(): void {
  setOrigin(null);
}

/**
 * `Enter`: keep `hit`, unfolding what hides it. No hit puts the origin
 * back, as `Esc` would. `hit` is the bar's live match, re-matched on
 * every reload and addressed by block id, so an outline that changed
 * under the bar cannot point the unfold at another block.
 */
export async function acceptFind(hit: FindHit | null): Promise<void> {
  const o = origin();
  if (!o) return;
  setOrigin(null);
  if (!hit) {
    restore(o);
    return;
  }
  if (hit.hidden) {
    const pageId = appState.page?.id;
    if (!pageId) return;
    try {
      const view = await unfoldAncestors(pageId, hit.blockId);
      if (appState.page?.id !== pageId) return;
      applyView(view);
    } catch (e) {
      setAppState("lastError", e instanceof Error ? e.message : String(e));
      restore(o);
      return;
    }
  }
  setAppState({ selectedBlockId: hit.blockId, selectedBacklinkBlockId: null });
  landedMarks.mark(hit.blockId);
  revealBlock(hit.blockId, "center");
  outlineRegion()?.focus({ preventScroll: true });
}

/** Tests only: drop a session a failed test left open. */
export function resetFindSessionForTests(): void {
  setOrigin(null);
  focusBar = null;
  stopWaiting?.();
}

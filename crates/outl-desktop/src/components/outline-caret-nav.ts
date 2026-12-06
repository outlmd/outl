/**
 * The desktop's half of an arrow key that walks out of the block being
 * edited.
 *
 * `@outl/shared/caret-nav` owns the whole decision — whether the
 * keystroke leaves the block (`caretExit`) and which block it hands the
 * caret to (`resolveCaretExit`). What is left here is the two things
 * only this client knows: which blocks the cursor may walk
 * (`visibleRoots()`, so a zoom is honoured), and how it enters Insert
 * (`caretIntent` + `editingBlockId`). Mobile wraps the same pair with
 * its own signals, which is what stops the two from drifting.
 *
 * **It is two functions, and the split is load-bearing.**
 * `resolveCaretExit` is pure and synchronous so the editor can decide
 * whether to `preventDefault` *before* it awaits anything: a
 * `preventDefault` only counts during the synchronous dispatch, so a
 * handler that commits first and looks for a neighbour after has
 * already let the browser move the caret. And the editor must not
 * commit on a keystroke that goes nowhere — a `←` in the page's first
 * block would then drop the user out of Insert, which is the opposite
 * of what they pressed. So: resolve, bail when there is no neighbour,
 * commit, then `openCaretLanding`.
 *
 * Its own module for the reason `./outline-paste` and
 * `./outline-structure` are: the sequence deserves a test, and
 * `<OutlineView />` mounts the whole 3-pane shell.
 *
 * Deps are accessors, never values — Solid's reactivity rides the
 * getter.
 */

import type { BlockNode } from "@outl/shared/api/types";
import {
  type CaretExit,
  type CaretLandingTarget,
  resolveCaretExit,
} from "@outl/shared/caret-nav";
import { findBlock, rawTextWithTodo } from "@outl/shared/outline";

import { appState } from "../lib/store";
import { canStepInStream, stepInStream } from "../lib/stream-nav";

export type { CaretLandingTarget };

export interface CaretNavOpsDeps {
  /** The blocks the cursor may walk: the zoom's rows, else the page. */
  navBlocks: () => BlockNode[];
  /** Where the caret should land in the block being opened. */
  setCaretIntent: (offset: number) => void;
  setSelectedBlockId: (id: string) => void;
  setEditingId: (id: string) => void;
}

/** Targets that mean "cross into the next day", not "land in this block". */
const crossings = new WeakMap<CaretLandingTarget, CaretExit>();

export function createCaretNavOps(deps: CaretNavOpsDeps) {
  /** Edit-mode edge of a day: keep walking into the neighbouring day. */
  async function crossDay(origin: CaretLandingTarget, exit: CaretExit): Promise<void> {
    const forward = exit.to === "next";
    const result = await stepInStream(forward ? "older" : "newer", forward ? "first" : "last");
    // Landed on a day with no blocks: focus moved, and there is nothing to
    // open an editor on (reopening `origin` would edit the day just left).
    if (result === "moved" && appState.selectedBlockId === null) return;
    const landed = result === "moved" ? deps.navBlocks() : null;
    const id = landed ? (appState.selectedBlockId ?? origin.id) : origin.id;
    if (!landed) {
      deps.setCaretIntent(origin.caret);
    } else {
      const found = findBlock(landed, id);
      const text = found ? rawTextWithTodo(found) : "";
      deps.setCaretIntent(forward ? 0 : [...text].length);
    }
    deps.setSelectedBlockId(id);
    deps.setEditingId(id);
  }

  return {
    /** Which block `exit` hands the caret to, or `null` when the
     *  keystroke goes nowhere and belongs to the browser. */
    resolveCaretExit: (id: string, exit: CaretExit): CaretLandingTarget | null => {
      const target = resolveCaretExit(deps.navBlocks(), id, exit);
      if (target) return target;
      // The edge of the day, and the stream has a day on that side: the
      // caret steps into it like it steps into a block. With none (the top
      // of the anchor, the end of the journal) the key stays with the
      // browser, so nothing commits and no editor remounts for nothing.
      if (!canStepInStream(exit.to === "next" ? "older" : "newer")) return null;
      const here = findBlock(deps.navBlocks(), id);
      const text = here ? rawTextWithTodo(here) : "";
      const origin: CaretLandingTarget = {
        id,
        caret: exit.to === "next" ? [...text].length : 0,
        text,
      };
      crossings.set(origin, exit);
      return origin;
    },

    /**
     * Put Insert mode on `target`, caret included.
     *
     * Called after the editor committed its draft, so `editingBlockId`
     * is `null` and the fresh `<BlockEditor />` reads the intent on
     * mount — the same contract `EnterInsertAtEnd` and the Tab handler
     * already use.
     */
    openCaretLanding(target: CaretLandingTarget) {
      const exit = crossings.get(target);
      if (exit) {
        void crossDay(target, exit);
        return;
      }
      deps.setCaretIntent(target.caret);
      deps.setSelectedBlockId(target.id);
      deps.setEditingId(target.id);
    },
  };
}

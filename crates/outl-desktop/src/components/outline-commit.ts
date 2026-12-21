/**
 * The desktop's two ways of writing a block's draft: the commit that
 * ends the edit, and the save that keeps it open.
 *
 * `<BlockEditor />` commits on Esc and on a blur the user caused. A blur
 * from outside outl (Cmd+Tab, a writing assistant taking focus to type a
 * correction) saves instead, so the textarea stays mounted for the text
 * that follows. Which is which: `./block-blur`.
 *
 * Its own module for the same reason `./outline-structure` is one: the
 * sequence is worth a test of its own, and `<OutlineView />` mounts the
 * whole 3-pane shell, which is not where that test can live.
 *
 * Deps are accessors, never values: Solid's reactivity rides the
 * getter, and a snapshot taken here would freeze at first render.
 */

import type { PageView } from "@outl/shared/api/types";
import { editBlock } from "@outl/shared/api/commands";

import { syncHooks } from "../lib/sync-hooks";

export interface CommitOpsDeps {
  /** The open page's id, or `undefined` before the first view lands. */
  pageId: () => string | undefined;
  /** Await a command, recording a failure instead of throwing. */
  handleError: <T>(promise: Promise<T>) => Promise<T | undefined>;
  /** Fold a reply into the store if its page is still the one shown. */
  applyViewIfCurrent: (pageId: string, view: PageView) => boolean;
  /** Leave edit mode, unless the user already moved to another block. */
  clearEditingIfStill: (id: string) => void;
  /** The fading "saved" dot: the op is on disk. */
  markSaved: (id: string) => void;
  setLastError: (message: string) => void;
  /** Fold a hook sweep's view in: dropped off-page, deferred mid-edit. */
  applyPluginView: (view: PageView) => void;
  playPluginViews: (html: readonly string[] | undefined) => void;
}

export function createCommitOps(deps: CommitOpsDeps) {
  async function onCommit(id: string, text: string) {
    const pageId = deps.pageId();
    if (!pageId) return;
    const view = await deps.handleError(editBlock(pageId, id, text));
    // A reply for a page the user already left must not put it back
    // on screen, nor drop the edit they started elsewhere meanwhile.
    if (view && deps.applyViewIfCurrent(pageId, view)) deps.markSaved(id);
    deps.clearEditingIfStill(id);
    // Plugin `onOp` hooks run OFF the input path — fire-and-forget, no
    // `await`. `sync_hooks` runs the 2 plugins' JS through Boa (tens of
    // ms even in release) and blocking the commit on it stole that time
    // from the next keystroke. It dispatches EVERY op since the host's
    // last sweep, so catching it a beat later still picks up structural
    // ops (indent / move / delete). The re-render / confetti overlay
    // land whenever the hook resolves. Async-by-default (see the outl
    // async-writes principle): nothing the user waits on runs a plugin.
    void deps.handleError(syncHooks(pageId)).then((hooked) => {
      if (hooked?.view) deps.applyPluginView(hooked.view);
      for (const err of hooked?.errors ?? []) deps.setLastError(err);
      if (hooked) deps.playPluginViews(hooked.views);
    });
  }

  async function onSaveDraft(id: string, text: string) {
    const pageId = deps.pageId();
    if (!pageId) return;
    const view = await deps.handleError(editBlock(pageId, id, text));
    if (!view) return;
    // The reply is not applied: re-rendering the outline would remount
    // the textarea a writing tool is about to write into. Plugin hooks
    // wait for the commit, whose sweep picks up every op since the last.
    if (!view.dropped_edit) {
      deps.markSaved(id);
      return;
    }
    // The block left the tree while the user was in another app, and the
    // backend kept the text in a new block. Staying in a dead block would
    // re-target the next commit too and keep the text twice, so this ends
    // the edit the way `onCommit` does.
    deps.applyViewIfCurrent(pageId, view);
    deps.clearEditingIfStill(id);
  }

  return { onCommit, onSaveDraft };
}

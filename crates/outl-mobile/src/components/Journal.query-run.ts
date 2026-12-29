/**
 * Running a page's `query` blocks when the user opens it.
 *
 * A trigger of its own rather than a line in `applyView`, which is where
 * the desktop has it: here `applyView` also folds in every edit reply and
 * the 3 s peer poll, so hanging the run there would execute a query per
 * keystroke-commit, and two devices on one page would answer each other's
 * results forever. Opening a page and asking for a refresh are the user's
 * own gestures, and they are the only two that run it.
 */

import { runAutoRunBlocks } from "@outl/shared/api/commands";
import type { PageView } from "@outl/shared/api/types";

import { nextPaint } from "./Journal.boot";

export interface QueryRunDeps {
  openPageId: () => string | null;
  /**
   * Folds the refreshed page in. The caller's guard (`guardPluginView`)
   * decides what a late reply may touch: never a page the user left, and
   * never an open editor.
   */
  land: (view: PageView) => void;
  painted?: () => Promise<void>;
}

export function createQueryRun(deps: QueryRunDeps): (opened: PageView) => Promise<void> {
  const painted = deps.painted ?? nextPaint;
  let latest = 0;
  return async (opened) => {
    const pid = opened.page.id;
    const token = ++latest;
    // The page first: the run reads the disk the paint is waiting on.
    await painted();
    if (token !== latest || deps.openPageId() !== pid) return;
    try {
      const reply = await runAutoRunBlocks(pid);
      if (reply.ran > 0) deps.land(reply.view);
    } catch {
      // The page stays as it opened, showing its last result. A query that
      // does not parse is not this path: it writes its error as the result.
    }
  };
}

/**
 * `outl://daily/…?append=…`: this client's side of a link that proposes a
 * block.
 *
 * The flow and its wording are `@outl/shared/api/link-append-flow`'s
 * (`runLinkAppend`); this file only maps its five dependencies onto the
 * desktop's chrome: the confirm dialog, the page paint, the notice toast
 * and the status line. Nothing here decides when to ask or what to say.
 *
 * Only the nonce reaches the webview, so there is no path from here to a
 * write that carries text the OS did not deliver.
 */

import { openJournalFor } from "@outl/shared/api/commands";
import { openExistingPage } from "@outl/shared/api/graph";
import {
  runLinkAppend,
  type LinkAppendDeps,
} from "@outl/shared/api/link-append-flow";
import type { PageView } from "@outl/shared/api/types";
import { findBlock } from "@outl/shared/outline";

import { askConfirm, type ConfirmRequest } from "./confirm";
import { revealBlock } from "./keyboard-reach";
import { applyView } from "./outline-navigation";
import { resetForNavigation } from "./page-change";
import { landedMarks, setAppState } from "./store";

/** What the mapping needs from the shell; the defaults are the real ones. */
export interface LinkAppendEnv {
  ask(request: ConfirmRequest): Promise<boolean>;
  /** Paint a page the user is navigating to. */
  show(view: PageView): void;
  /** Open a page that must already exist (never creates one). */
  openPage(slug: string): Promise<PageView>;
  openDay(date: string): Promise<PageView>;
  /** Select a block on the open page and bring it into view. */
  focusBlock(id: string): void;
  notify(message: string): void;
  setError(message: string): void;
}

const realEnv: LinkAppendEnv = {
  ask: askConfirm,
  show(view) {
    resetForNavigation();
    applyView(view);
  },
  openPage: openExistingPage,
  openDay: openJournalFor,
  focusBlock(id) {
    setAppState("selectedBlockId", id);
    landedMarks.mark(id);
    revealBlock(id, "center");
  },
  notify: (message) => setAppState("notice", [message]),
  setError: (message) => setAppState("lastError", message),
};

/** Map the shared flow's dependencies onto `env`. */
export function linkAppendDeps(env: LinkAppendEnv): LinkAppendDeps {
  /** Paint `view`, then select `blockId` if it is on it. A block a peer
   *  moved or deleted since leaves the page open and nothing selected. */
  const showAt = (view: PageView, blockId: string): void => {
    env.show(view);
    if (findBlock(view.outline, blockId)) env.focusBlock(blockId);
  };
  return {
    // Adding a block is undoable and writes one line: not destructive.
    ask: (q) =>
      env.ask({
        label: q.label,
        // The label names the target day; mobile shows it as the title.
        title: q.label,
        message: q.message,
        detail: q.detail,
        confirmLabel: q.confirmLabel,
      }),
    land: showAt,
    openExisting: async (slug, blockId) =>
      showAt(await env.openPage(slug), blockId),
    openDay: async (date) => env.show(await env.openDay(date)),
    notify: env.notify,
    setError: env.setError,
  };
}

/** Run the link whose proposal is parked under `nonce`. Never throws. */
export function startLinkAppend(nonce: string): Promise<void> {
  return runLinkAppend(nonce, linkAppendDeps(realEnv));
}

/**
 * The phone's half of `outl://daily/…?append=…`: where the question is
 * asked and where the answer lands.
 *
 * The flow (status, ask, confirm, navigate) and every sentence of it are
 * `@outl/shared/api/link-append-flow`'s `runLinkAppend`; this file only maps
 * its five deps onto the journal's chrome, so the desktop and the phone
 * cannot order the steps or word the question differently.
 *
 * The question is a module-level queue rather than a `Journal` signal
 * because `navigateDeepLink` is also the cold-start path, which runs
 * before anything below `Journal` has a chance to register itself.
 * `DeepLinkAppendDialog` (mounted under `JournalDeleteDialogs`) is the
 * only reader of `linkAppendQuestion`; a second link replaces the first
 * and refuses it, so nothing is written for a question nobody can see.
 */

import { openJournalFor, openPageBySlug } from "@outl/shared/api/commands";
import {
  runLinkAppend,
  type LinkAppendDeps,
  type LinkAppendQuestion,
} from "@outl/shared/api/link-append-flow";
import type { PageView } from "@outl/shared/api/types";
import { createConfirmQueue } from "@outl/shared/confirm";
import { parseJournalSlug } from "@outl/shared/journal";

import { landedMarks } from "../lib/landed";
import { revealCentred } from "./Journal.landing";

const questions = createConfirmQueue<LinkAppendQuestion>();

/** The open question, or `null`. Read by `DeepLinkAppendDialog`. */
export const linkAppendQuestion = questions.pending;

/** Answer the open question: `true` only for an explicit Add. */
export const answerLinkAppend = questions.answer;

/** What the journal lends this flow. */
export interface LinkAppendNav {
  /** Show a page the user asked for (resets zoom and selection). */
  openView: (v: PageView) => void;
  /** A one-line notice, on the toast's success tone. */
  notify: (message: string) => void;
  /** A failure, on the toast's destructive tone. */
  setError: (message: string | null) => void;
}

/** Scroll the block into view and mark it, once the page has painted. */
function revealLanded(id: string): void {
  requestAnimationFrame(() => {
    revealCentred(id);
    landedMarks.mark(id);
  });
}

/**
 * The five deps `runLinkAppend` takes, over the journal's navigation.
 *
 * A journal slug opens through `openJournalFor`, never `openPageBySlug`,
 * which would create a plain page named like the date.
 */
export function createLinkAppendDeps(
  nav: LinkAppendNav,
  ask: LinkAppendDeps["ask"] = questions.ask,
): LinkAppendDeps {
  const open = (slug: string) =>
    parseJournalSlug(slug) ? openJournalFor(slug) : openPageBySlug(slug);
  return {
    ask,
    land(view, blockId) {
      nav.openView(view);
      nav.setError(null);
      revealLanded(blockId);
    },
    async openExisting(slug, blockId) {
      nav.openView(await open(slug));
      nav.setError(null);
      revealLanded(blockId);
    },
    async openDay(date) {
      nav.openView(await openJournalFor(date));
    },
    notify: nav.notify,
    setError: nav.setError,
  };
}

/** Run the flow for the nonce a `daily-append` payload carries. */
export function startLinkAppend(nav: LinkAppendNav, nonce: string): Promise<void> {
  return runLinkAppend(nonce, createLinkAppendDeps(nav));
}

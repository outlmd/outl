/**
 * The one flow both GUI clients run for a deep link that proposes a block,
 * and the confirmation's wording.
 *
 * `runLinkAppend` fixes the order of ask / write / navigate, so it cannot
 * differ between clients. A client maps the six `deps` onto its own chrome
 * and holds no flow logic. Not a wire mirror: nothing here crosses IPC, so
 * it stays out of `ts_parser::MIRROR_FILES` (the wire shapes and wrappers
 * are `link-append.ts`).
 */

import {
  cancelLinkAppend,
  confirmLinkAppend,
  linkAppendStatus,
  type LinkAppendStatus,
} from "./link-append";
import type { PageView } from "./types";

/** The question a client puts in front of the user. */
export interface LinkAppendQuestion {
  /** Accessible name of the dialog. */
  label: string;
  /** One sentence naming who asks. */
  message: string;
  /** The exact markdown, to be shown as **plain text** and never rendered. */
  detail: string;
  confirmLabel: string;
}

/** What a sender that did not name itself is called. */
export const UNKNOWN_SOURCE = "unknown app";

const WEEKDAYS = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const MONTHS = [
  "January",
  "February",
  "March",
  "April",
  "May",
  "June",
  "July",
  "August",
  "September",
  "October",
  "November",
  "December",
];

/**
 * `2026-12-10` as `Thursday, 10 December 2026`. Spelled out rather than
 * asked of `toLocaleDateString`, because the comma after the weekday
 * depends on the webview's ICU version, and a confirmation's wording is
 * not something that should differ between devices. Falls back to the
 * input when it is not a date.
 */
export function longDay(iso: string): string {
  const [y, m, d] = iso.split("-").map(Number);
  if (!y || !m || !d || m > 12) return iso;
  const weekday = WEEKDAYS[new Date(Date.UTC(y, m - 1, d)).getUTCDay()];
  return `${weekday}, ${d} ${MONTHS[m - 1]} ${y}`;
}

/** The single owner of the confirmation's wording, for every client. */
export function linkAppendCopy(
  status: Extract<LinkAppendStatus, { state: "pending" }>,
): LinkAppendQuestion {
  const day = longDay(status.date);
  return {
    label: `Add to ${day}?`,
    message: `${status.source ?? UNKNOWN_SOURCE} wants to add this to your journal:`,
    detail: status.markdown,
    confirmLabel: "Add",
  };
}

/** The notice for a link whose block was written once and deleted since. */
export function linkAppendTrashedNotice(status: Extract<LinkAppendStatus, { state: "trashed" }>): string {
  return `Already added from this link on ${longDay(status.date)}, then deleted. Restore it from Trash.`;
}

/** What a client supplies; each one maps onto its own chrome. */
export interface LinkAppendDeps {
  /** Show the question; resolve `true` only on an explicit Add. */
  ask(question: LinkAppendQuestion): Promise<boolean>;
  /** Show the page the block landed on and focus the block. */
  land(view: PageView, blockId: string): void | Promise<void>;
  /** The block was written earlier and is alive: open its page and focus it. */
  openExisting(slug: string, blockId: string): void | Promise<void>;
  /** Open a day (the notice's context for a deleted block). */
  openDay(date: string): void | Promise<void>;
  /** A one-line notice. */
  notify(message: string): void;
  /** A failure, in the backend's words. */
  setError(message: string): void;
}

/**
 * Run a deep link that proposed a block.
 *
 * - `existing`: navigate, no question, no write.
 * - `trashed`: open the day and say so, no question, no write.
 * - `pending`: ask. Add confirms **once**; anything else cancels and
 *   leaves the user where they were.
 */
export async function runLinkAppend(nonce: string, deps: LinkAppendDeps): Promise<void> {
  try {
    const status = await linkAppendStatus(nonce);
    if (status.state === "existing") {
      await deps.openExisting(status.slug, status.block_id);
      return;
    }
    if (status.state === "trashed") {
      await deps.openDay(status.date);
      deps.notify(linkAppendTrashedNotice(status));
      return;
    }
    const yes = await deps.ask(linkAppendCopy(status));
    if (!yes) {
      await cancelLinkAppend(nonce);
      return;
    }
    const landed = await confirmLinkAppend(nonce);
    await deps.land(landed.view, landed.block_id);
  } catch (e) {
    deps.setError(typeof e === "string" ? e : e instanceof Error ? e.message : String(e));
  }
}

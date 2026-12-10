/**
 * A deep link that proposes a block: `outl://daily/…?append=…&key=…`.
 *
 * The link **proposes**, the user decides. The backend parks the parsed
 * proposal under a one-time nonce and the webview only ever holds that
 * nonce, so there is no command here that takes markdown: `confirm`
 * writes what the OS delivered, never what a frontend supplies. Listed in
 * the wire-mirror files (`outl-tauri-shared/tests/ts_parser`), so it holds
 * only wire shapes and wrappers; the flow and its client-only types are
 * in `link-append-flow.ts`.
 */

import { invoke } from "@tauri-apps/api/core";

import type { PageView } from "./types";

/**
 * What to do with the link. Mirrors `LinkAppendStatus` in
 * `outl-tauri-shared`.
 *
 * `pending` is the only state that writes anything, and only after a yes;
 * `existing` and `trashed` write nothing and ask nothing.
 */
export type LinkAppendStatus =
  | { state: "pending"; nonce: string; date: string; source: string | null; markdown: string }
  | { state: "existing"; slug: string; block_id: string }
  | { state: "trashed"; date: string };

/** What the confirm wrote. Mirrors `LinkAppendLanded`. */
export interface LinkAppendLanded {
  view: PageView;
  block_id: string;
}

/** Ask the backend what the link at `nonce` should do. Writes nothing. */
export function linkAppendStatus(nonce: string): Promise<LinkAppendStatus> {
  return invoke<LinkAppendStatus>("deep_link_append_status", { nonce });
}

/** The user said yes: write the proposed block. Rejects when the link expired. */
export function confirmLinkAppend(nonce: string): Promise<LinkAppendLanded> {
  return invoke<LinkAppendLanded>("deep_link_append_confirm", { nonce });
}

/** The user said no: drop the proposal. Writes nothing. */
export function cancelLinkAppend(nonce: string): Promise<void> {
  return invoke<void>("deep_link_append_cancel", { nonce });
}

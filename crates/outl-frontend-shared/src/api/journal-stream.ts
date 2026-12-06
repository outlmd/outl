/**
 * Command wrappers and the envelope type for the continuous journal
 * stream: scrolling past the end of a day shows the days before it.
 *
 * Its own file because `commands.ts` and `types.ts` are at their size
 * ratchet, and listed in the wire-mirror files
 * (`outl-tauri-shared/tests/ts_parser`) so the key set of
 * {@link StreamDayReply} is pinned against the Rust DTO.
 *
 * **Nothing here decides which days exist or in what order.** The spine
 * comes from `outl_actions::journal_stream::journal_spine`; a client
 * slices it, it never computes dates.
 */

import { invoke } from "@tauri-apps/api/core";

import type { PageView } from "./types";

/**
 * One day of a batch. Mirrors
 * `outl_tauri_shared::commands::journal_stream::StreamDayReply`.
 */
export interface StreamDayReply {
  slug: string;
  /** `null` when the day vanished between the spine and the batch.
   * Never an error, and the day is never created. */
  view: PageView | null;
  /** Rows beyond the preview cap, so a long day can say "N more". */
  hidden_rows: number;
}

/** Journal slugs strictly before `before` (a `YYYY-MM-DD` slug), newest first. */
export function journalSpine(before: string): Promise<string[]> {
  return invoke<string[]>("journal_spine", { before });
}

/** One read-only view per slug, in the order asked. Writes nothing. */
export function journalStreamDays(slugs: string[]): Promise<StreamDayReply[]> {
  return invoke<StreamDayReply[]>("journal_stream_days", { slugs });
}

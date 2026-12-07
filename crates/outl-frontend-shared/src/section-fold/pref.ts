import { createSignal } from "solid-js";

import { persistSectionFold } from "../api/commands";
import type { FoldableSection, SectionFolds } from "../api/types";

export type { FoldableSection } from "../api/types";

/**
 * Which sections below the outline fold. One value per workspace, never per
 * page, and it **syncs** (RFC 0683): the source of truth is the workspace,
 * written through `persistSectionFold` and read back from the open commands'
 * `PageView.section_folds`. The signal below is only the optimistic copy a
 * header draws from.
 *
 * Hydration happens at boot, a workspace switch, a peer reload and the
 * write's own reply, never from a stream or snapshot view: those carry no
 * folds, or stale ones. A reply may have been built before a write the user
 * has made since, so every hydration carries a {@link FoldTicket} taken
 * **before** the ask, and a write that started in between voids it.
 */

/** `true` = folded. Backlinks open, Nested pages open, Mentions folded. Pinned to `outl_actions::SectionFolds::default()`. */
export const SECTION_FOLD_DEFAULTS: Readonly<Record<FoldableSection, boolean>> = {
  backlinks: false,
  "nested-pages": false,
  "namespace-mentions": true,
};

type Folds = Record<FoldableSection, boolean>;

const fromWire = (f: SectionFolds): Folds => ({
  backlinks: f.backlinks,
  "nested-pages": f.nested_pages,
  "namespace-mentions": f.namespace_mentions,
});

const [folds, setFolds] = createSignal<Folds>({ ...SECTION_FOLD_DEFAULTS });

/** Bumped when a write starts; a ticket older than it is void. */
let writeCounter = 0;
let pendingWrites = 0;
let onError: (message: string) => void = () => {};

/** What a client must hold before it sends an open / reopen. */
export interface FoldTicket {
  readonly counter: number;
  readonly pending: boolean;
}

/** Each client wires its error surface once (desktop `lastError`, mobile toast). */
export function configureSectionFold(opts: { onError: (message: string) => void }): void {
  onError = opts.onError;
}

/** Call before sending an open; pass the result to {@link hydrateSectionFolds}. */
export function foldReadTicket(): FoldTicket {
  return { counter: writeCounter, pending: pendingWrites > 0 };
}

/**
 * Install folds read from the workspace. No-op on `null` / `undefined`
 * ("not read here", never "defaults"), and when a write was pending at
 * ticket time or started since: the reply may predate it and would flip the
 * fold back.
 */
export function hydrateSectionFolds(
  next: SectionFolds | null | undefined,
  ticket: FoldTicket,
): void {
  if (!next || ticket.pending || ticket.counter !== writeCounter) return;
  setFolds(fromWire(next));
}

/** Whether `section` is folded. Reactive. */
export function sectionFolded(section: FoldableSection): boolean {
  return folds()[section];
}

/**
 * Fold or unfold `section` now, then write it. A failed write puts the
 * fold back (unless a later write took over) and reports through
 * {@link configureSectionFold}: a fold that silently springs back is the
 * defect.
 */
export function setSectionFolded(section: FoldableSection, folded: boolean): void {
  const before = folds()[section];
  setFolds((prev) => ({ ...prev, [section]: folded }));
  const mine = ++writeCounter;
  pendingWrites += 1;
  persistSectionFold(section, folded).then(
    (stored) => {
      pendingWrites -= 1;
      hydrateSectionFolds(stored, { counter: mine, pending: false });
    },
    (e: unknown) => {
      pendingWrites -= 1;
      if (mine === writeCounter) setFolds((prev) => ({ ...prev, [section]: before }));
      onError(e instanceof Error ? e.message : String(e));
    },
  );
}

/** Flip `section` and return its new state (`true` = folded). */
export function toggleSectionFolded(section: FoldableSection): boolean {
  const next = !sectionFolded(section);
  setSectionFolded(section, next);
  return next;
}

/** Back to the defaults with no write in flight. For tests. */
export function resetSectionFolds(): void {
  writeCounter += 1;
  pendingWrites = 0;
  setFolds({ ...SECTION_FOLD_DEFAULTS });
}

/**
 * Headless state of the "Unlinked references" section, shared by the GUI
 * clients.
 *
 * The fold is local and starts collapsed on every page: the backend scan
 * runs only once the user expands, so it is deliberately not one of the
 * synced section folds (`../section-fold`).
 */

import { createComputed, createSignal, on, type Accessor } from "solid-js";

import { createBacklinksKey } from "../namespace";
import {
  linkUnlinkedReference,
  pageUnlinkedReferences,
  type UnlinkedRef,
} from "../api/unlinked-references";
import type { PageMeta, PageView } from "../api/types";

export interface UnlinkedReferencesOptions {
  /** The open page. A change of page clears and collapses the section. */
  page: Accessor<Pick<PageMeta, "slug" | "title"> | null | undefined>;
  /**
   * A mention was linked: `view` is the page the block lives on. Awaited
   * before the list is asked again.
   */
  onLinked: (view: PageView, row: UnlinkedRef) => void | Promise<void>;
}

export interface UnlinkedReferencesController {
  open: Accessor<boolean>;
  loading: Accessor<boolean>;
  rows: Accessor<UnlinkedRef[]>;
  /** `null` until a reply lands for this page. */
  total: Accessor<number | null>;
  /** The backend's sentence for the last failure. */
  error: Accessor<string | null>;
  /** Block ids being linked right now. */
  linking: Accessor<ReadonlySet<string>>;
  toggle: () => void;
  link: (row: UnlinkedRef) => Promise<void>;
}

const sentence = (e: unknown) => (e instanceof Error ? e.message : String(e));

export function createUnlinkedReferences(
  options: UnlinkedReferencesOptions,
): UnlinkedReferencesController {
  const [open, setOpen] = createSignal(false);
  const [loading, setLoading] = createSignal(false);
  const [rows, setRows] = createSignal<UnlinkedRef[]>([]);
  const [total, setTotal] = createSignal<number | null>(null);
  const [error, setError] = createSignal<string | null>(null);
  const [linking, setLinking] = createSignal<ReadonlySet<string>>(new Set<string>());
  const key = createBacklinksKey(options.page);

  // `ticket` drops late list replies; `visit` tells a link that outlived
  // its page to stay out of the new one.
  let ticket = 0;
  let visit = 0;

  createComputed(
    on(key, () => {
      ticket++;
      visit++;
      setOpen(false);
      setLoading(false);
      setRows([]);
      setTotal(null);
      setError(null);
      setLinking(new Set<string>());
    }),
  );

  async function fetchRows(slug: string): Promise<void> {
    const mine = ++ticket;
    setLoading(true);
    setError(null);
    try {
      const reply = await pageUnlinkedReferences(slug);
      if (mine !== ticket) return;
      setRows(reply.references);
      setTotal(reply.total);
    } catch (e) {
      if (mine !== ticket) return;
      setError(sentence(e));
    }
    setLoading(false);
  }

  function toggle(): void {
    const page = key();
    if (!page) return;
    if (open()) {
      ticket++;
      setOpen(false);
      setLoading(false);
      return;
    }
    setOpen(true);
    void fetchRows(page.slug);
  }

  function setInFlight(blockId: string, inFlight: boolean): void {
    const next = new Set(linking());
    if (inFlight) next.add(blockId);
    else next.delete(blockId);
    setLinking(next);
  }

  async function link(row: UnlinkedRef): Promise<void> {
    const target = key();
    const source = row.source_page;
    if (!target || !source || linking().has(row.block_id)) return;
    const startedOn = visit;
    setInFlight(row.block_id, true);
    setError(null);
    try {
      const view = await linkUnlinkedReference(target.slug, source.slug, row.block_id);
      // The write happened, so the client hears of it even after a page change.
      await options.onLinked(view, row);
      if (startedOn === visit && open()) await fetchRows(target.slug);
    } catch (e) {
      if (startedOn === visit) setError(sentence(e));
    } finally {
      if (startedOn === visit) setInFlight(row.block_id, false);
    }
  }

  return { open, loading, rows, total, error, linking, toggle, link };
}

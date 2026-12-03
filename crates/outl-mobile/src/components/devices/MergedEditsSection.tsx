/**
 * Concurrent edits the CRDT merged, each with a diff and an Undo.
 *
 * Only on screen when there is something to show: an empty log is the
 * normal case, and a section that says "nothing" is noise. The list itself
 * is the shared `MergedEditsList`.
 */

import { Show, createSignal, onMount } from "solid-js";

import type { MergedEdit } from "@outl/shared/api/trust";
import { MergedEditsList, visibleMerges, withoutMerge } from "@outl/shared/trust";

interface MergedEditsSectionProps {
  load: () => Promise<MergedEdit[]>;
  undo: (id: string) => Promise<unknown>;
}

export function MergedEditsSection(props: MergedEditsSectionProps) {
  const [list, setList] = createSignal<MergedEdit[]>([]);
  const [error, setError] = createSignal<string | null>(null);

  onMount(() => {
    props.load().then(
      (l) => setList(l),
      (e) => setError(String(e)),
    );
  });

  const onUndo = (id: string) =>
    props.undo(id).then(
      () => setList((l) => withoutMerge(l, id)),
      (e) => setError(String(e)),
    );

  return (
    <Show when={visibleMerges(list()).length > 0 || error()}>
      <section class="mb-5" aria-label="Merged edits">
        <h3 class="mb-2 text-[11px] font-semibold uppercase tracking-wider text-(--color-outl-fg-dim)">
          Merged edits
        </h3>
        <Show when={error()}>
          <p class="mb-2 text-[12px] text-(--color-outl-warn)" role="alert">
            {error()}
          </p>
        </Show>
        <MergedEditsList merges={list()} onUndo={(id) => void onUndo(id)} />
      </section>
    </Show>
  );
}

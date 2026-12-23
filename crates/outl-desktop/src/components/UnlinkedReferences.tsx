import { createMemo, For, Show } from "solid-js";

import { PageGlyph } from "@outl/shared/icons";
import { FoldHeaderView } from "@outl/shared/section-fold";
import type { PageMeta } from "@outl/shared/api/types";
import type { UnlinkedRef } from "@outl/shared/api/unlinked-references";

import { appState } from "../lib/store";
import { unlinkedReferences as unlinked } from "../lib/unlinked-references";
import { UnlinkedReferenceRow } from "./UnlinkedReferenceRow";

interface Group {
  page: PageMeta | null;
  title: string;
  rows: UnlinkedRef[];
}

/**
 * Blocks that name this page in plain text. Collapsed on every page, and
 * nothing is scanned until it is expanded.
 */
export function UnlinkedReferences() {
  const groups = createMemo(() => {
    const bySlug = new Map<string, Group>();
    for (const row of unlinked.rows()) {
      const key = row.source_page?.slug ?? "";
      let group = bySlug.get(key);
      if (!group) {
        const title = row.source_page?.title ?? "(orphan)";
        group = { page: row.source_page, title, rows: [] };
        bySlug.set(key, group);
      }
      group.rows.push(row);
    }
    return [...bySlug.values()];
  });

  return (
    <Show when={appState.page}>
      <section class="mt-6" data-unlinked-references>
        <div class="border-t border-(--color-outl-border) opacity-60" />
        <FoldHeaderView
          class="mt-2"
          title="Unlinked references"
          count={unlinked.total()}
          hideCount={unlinked.total() === null}
          folded={!unlinked.open()}
          onToggle={unlinked.toggle}
        />
        <Show when={unlinked.open()}>
          <Show when={unlinked.error()}>
            <p role="alert" class="px-1 text-chrome-secondary text-(--color-outl-warn)">
              {unlinked.error()}
            </p>
          </Show>
          <Show when={unlinked.loading() && unlinked.rows().length === 0}>
            <p class="px-1 text-chrome-secondary opacity-60">Searching for mentions…</p>
          </Show>
          <Show when={!unlinked.loading() && unlinked.total() === 0}>
            <p class="px-1 text-chrome-secondary opacity-60">No unlinked references.</p>
          </Show>
          <div class="space-y-4">
            <For each={groups()}>
              {(group) => (
                <div>
                  <div class="flex items-baseline gap-2 px-1 py-0.5 text-chrome font-semibold">
                    <PageGlyph
                      icon={group.page?.icon}
                      kind={group.page?.kind}
                      class="self-center"
                    />
                    <span>{group.title}</span>
                  </div>
                  <ul class="mt-1 space-y-1 pl-2">
                    <For each={group.rows}>
                      {(row) => (
                        <UnlinkedReferenceRow
                          row={row}
                          sourceTitle={group.title}
                          linking={unlinked.linking().has(row.block_id)}
                          onLink={() => void unlinked.link(row)}
                        />
                      )}
                    </For>
                  </ul>
                </div>
              )}
            </For>
          </div>
          <Show when={(unlinked.total() ?? 0) > unlinked.rows().length}>
            <p class="px-1 text-chrome-secondary opacity-60">
              Showing {unlinked.rows().length} of {unlinked.total()}
            </p>
          </Show>
        </Show>
      </section>
    </Show>
  );
}

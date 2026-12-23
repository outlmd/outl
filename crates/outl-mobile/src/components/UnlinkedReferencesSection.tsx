import { createEffect, createMemo, For, type JSX, Show } from "solid-js";

import type { Backlink, PageMeta } from "@outl/shared/api/types";
import type { UnlinkedRef } from "@outl/shared/api/unlinked-references";
import { PageGlyph } from "@outl/shared/icons";
import { CrumbTrail, isBlockQuoted, QuoteWrap } from "@outl/shared/markdown";
import { FoldHeaderView } from "@outl/shared/section-fold";
import { createUnlinkedReferences } from "@outl/shared/unlinked-references";

import type { BacklinkCommit } from "./BacklinksSection.row-ops";
import { BlockReadBody } from "./BlockReadBody";
import { createEmbedResolver } from "./Journal.embeds";

export interface UnlinkedReferencesSectionProps {
  /** The open page; `undefined` draws nothing. */
  page: PageMeta | undefined;
  /** The same door a backlink row's commit goes through. */
  onEditCommitted: (commit: BacklinkCommit) => void | Promise<void>;
  onOpenPage: (slug: string, kind: PageMeta["kind"]) => void;
  onRefClick?: (target: string) => void;
  onTagClick?: (tag: string) => void;
  onLinkClick?: (href: string) => void;
  onJumpToCrumb?: (link: Backlink) => void;
}

interface Group {
  page: PageMeta | null;
  title: string;
  rows: UnlinkedRef[];
}

/**
 * Blocks that name this page in plain text. Collapsed on every page, and
 * nothing is scanned until it is expanded.
 */
export function UnlinkedReferencesSection(
  props: UnlinkedReferencesSectionProps,
): JSX.Element {
  const unlinked = createUnlinkedReferences({
    page: () => props.page,
    onLinked: async (view, row) => {
      if (!row.source_page) return;
      await props.onEditCommitted({ sourcePageId: row.source_page.id, view });
    },
  });

  const embedResolver = createEmbedResolver(
    () => unlinked.rows().map((r) => r.block_id).join(","),
    { refCounts: false },
  );
  createEffect(() => {
    const roots = unlinked.rows().map((r) => r.source_block);
    if (roots.length > 0) embedResolver.resolve(roots);
  });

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
    <Show when={props.page}>
      <section class="px-5 pt-4" data-unlinked-references>
        <FoldHeaderView
          title="Unlinked references"
          count={unlinked.total()}
          hideCount={unlinked.total() === null}
          folded={!unlinked.open()}
          onToggle={unlinked.toggle}
          sizeClass="text-footnote"
          buttonClass="min-h-11"
        />
        <Show when={unlinked.open()}>
          <Show when={unlinked.error()}>
            <p role="alert" class="py-2 text-footnote text-(--color-outl-warn)">
              {unlinked.error()}
            </p>
          </Show>
          <Show when={unlinked.loading() && unlinked.rows().length === 0}>
            <p class="py-2 text-footnote text-(--color-outl-fg-dim)">
              Searching for mentions…
            </p>
          </Show>
          <Show when={!unlinked.loading() && unlinked.total() === 0}>
            <p class="py-2 text-footnote text-(--color-outl-fg-dim)">
              No unlinked references.
            </p>
          </Show>
          <div class="space-y-3">
            <For each={groups()}>
              {(group) => (
                <div class="overflow-hidden rounded-2xl bg-(--color-outl-bg-elev)">
                  <button
                    type="button"
                    disabled={!group.page}
                    onClick={() =>
                      group.page && props.onOpenPage(group.page.slug, group.page.kind)
                    }
                    class="flex min-h-11 w-full items-center gap-2 px-4 text-left active:opacity-60"
                  >
                    <PageGlyph
                      icon={group.page?.icon}
                      kind={group.page?.kind}
                      class="self-center"
                    />
                    <span class="flex-1 text-footnote font-medium text-(--color-outl-accent)">
                      {group.title}
                    </span>
                  </button>
                  <For each={group.rows}>
                    {(row) => (
                      <div class="flex items-start gap-2 px-4 py-2" data-unlinked-row={row.block_id}>
                        <div class="min-w-0 flex-1">
                          <Show when={row.ancestors.length > 0}>
                            <p
                              class="flex min-h-11 items-center text-caption1 text-(--color-outl-fg-dimmer)"
                              role="link"
                              tabindex={0}
                              onClick={() => props.onJumpToCrumb?.(row)}
                              onKeyDown={(e) => e.key === "Enter" && props.onJumpToCrumb?.(row)}
                            >
                              <span class="min-w-0 break-words">
                                <CrumbTrail
                                  crumbs={row.ancestors}
                                  onRefClick={props.onRefClick}
                                  onTagClick={props.onTagClick}
                                />
                              </span>
                            </p>
                          </Show>
                          <QuoteWrap
                            quoted={isBlockQuoted(row.source_block.text)}
                            baseClass="flex min-w-0"
                            chromeClass="rounded-r-md border-l-2 border-(--color-outl-fg-dim)/40 bg-(--color-outl-fg-dim)/[0.05] pl-2"
                          >
                            <div class="min-w-0 flex-1">
                              <BlockReadBody
                                block={row.source_block}
                                onRefClick={props.onRefClick}
                                onTagClick={props.onTagClick}
                                onLinkClick={props.onLinkClick}
                                embeds={embedResolver.embeds()}
                                pageEmbeds={embedResolver.pageEmbeds()}
                              />
                            </div>
                          </QuoteWrap>
                        </div>
                        <Show when={row.source_page}>
                          <button
                            type="button"
                            class="min-h-11 min-w-11 shrink-0 rounded-lg px-3 text-footnote font-medium text-(--color-outl-accent) active:opacity-60 disabled:opacity-40"
                            aria-label={`Link mention in ${group.title}`}
                            disabled={unlinked.linking().has(row.block_id)}
                            onClick={() => void unlinked.link(row)}
                          >
                            Link
                          </button>
                        </Show>
                      </div>
                    )}
                  </For>
                </div>
              )}
            </For>
          </div>
          <Show when={(unlinked.total() ?? 0) > unlinked.rows().length}>
            <p class="py-2 text-caption1 text-(--color-outl-fg-dimmer)">
              Showing {unlinked.rows().length} of {unlinked.total()}
            </p>
          </Show>
        </Show>
      </section>
    </Show>
  );
}

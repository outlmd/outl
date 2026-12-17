import { For, Show, createEffect, createMemo } from "solid-js";

import type { Backlink } from "@outl/shared/api/types";
import { CrumbTrail } from "@outl/shared/markdown";
import { groupTasksByPage } from "@outl/shared/tasks";

import { createSheetDrag } from "../lib/sheet-drag";
import { BlockReadBody } from "./BlockReadBody";
import { createEmbedResolver } from "./Journal.embeds";

/**
 * The blocks that cite one block with `((blk-...))` or `!((blk-...))`,
 * grouped by the page they live on: the rows the page backlinks panel
 * draws, behind the count at the end of a row.
 *
 * Presentational on purpose. `Journal.blockRefs.ts` owns the load and
 * its race guard and hands `links` as `null` while the list is in
 * flight, so the sheet shows a placeholder in its own body and never
 * blocks anything else (UX.md, never block a keystroke). A tap on a row
 * is `onJump`, which the host maps onto the same landing a backlink
 * breadcrumb uses: open the page, unfold, scroll, light the block.
 */
export function BlockRefsSheet(props: {
  open: boolean;
  links: Backlink[] | null;
  onClose: () => void;
  onJump: (link: Backlink) => void;
}) {
  // `groupTasksByPage` is "one section per page, in order of first
  // appearance" over anything with a `source_slug`; a citing block's
  // page is the same idea, so the grouping stays one owner.
  const groups = createMemo(() =>
    groupTasksByPage(
      (props.links ?? []).map((link) => ({
        source_slug: link.source_page?.slug ?? "",
        link,
      })),
    ),
  );
  // The citing text is itself a `((blk-...))`, which renders as its raw
  // handle until resolved. Own resolver, like the backlinks panel's, and
  // no counts: this list draws none.
  const embedResolver = createEmbedResolver(
    () => (props.links ?? []).map((l) => l.block_id).join(","),
    { refCounts: false },
  );
  createEffect(() => {
    const roots = (props.links ?? []).map((l) => l.source_block);
    if (roots.length > 0) embedResolver.resolve(roots);
  });
  const title = (slug: string, links: { link: Backlink }[]) =>
    links[0]?.link.source_page?.title ?? slug;
  const drag = createSheetDrag(() => props.onClose());

  return (
    <Show when={props.open}>
      <div class="outl-fade-in fixed inset-0 z-50 bg-black/40 backdrop-blur-md" onClick={props.onClose} />
      <div
        class="outl-sheet-up fixed inset-x-0 bottom-0 z-50 flex flex-col overflow-hidden rounded-t-2xl bg-(--color-outl-bg)/90 shadow-2xl backdrop-blur-2xl backdrop-saturate-150"
        style={{
          top: "calc(var(--safe-area-inset-top) + 48px)",
          "padding-bottom": "var(--safe-area-inset-bottom)",
          transform: `translateY(${drag.translateY()}px)`,
          transition: drag.dragging() ? "none" : "transform 220ms var(--ease-spring-in)",
        }}
        onClick={(e) => e.stopPropagation()}
      >
        <header class="outl-chrome-type px-4 pt-3 pb-2">
          <span
            class="mx-auto block h-3 w-16 cursor-grab py-1"
            style={{ "touch-action": "none" }}
            onPointerDown={drag.onPointerDown}
            onPointerMove={drag.onPointerMove}
            onPointerUp={drag.onPointerUp}
            onPointerCancel={drag.onPointerCancel}
            aria-label="Drag to close"
            role="button"
          >
            <span aria-hidden="true" class="mx-auto block h-1 w-10 rounded-full bg-(--color-outl-border)" />
          </span>
          <div class="mt-2 flex items-baseline justify-between">
            <h2 class="text-title2 font-semibold tracking-tight">Referenced by</h2>
            <Show when={props.links}>
              {(links) => (
                <span class="text-footnote text-(--color-outl-fg-dim) tabular-nums">
                  {links().length}
                </span>
              )}
            </Show>
          </div>
        </header>
        <div class="ios-scroll flex-1 overflow-y-auto px-4 pb-6">
          <Show
            when={props.links}
            fallback={
              <p data-block-refs-loading class="py-16 text-center text-subheadline text-(--color-outl-fg-dim)">
                Loading...
              </p>
            }
          >
            <Show
              when={groups().length > 0}
              fallback={
                <p class="py-16 text-center text-subheadline text-(--color-outl-fg-dim)">
                  Nothing cites this block any more.
                </p>
              }
            >
              <For each={groups()}>
                {(g) => (
                  <section class="mt-4" data-block-refs-group={g.slug}>
                    <h3 class="mb-1 text-caption1 font-medium uppercase tracking-wide text-(--color-outl-fg-dimmer)">
                      {title(g.slug, g.tasks)}
                    </h3>
                    <ul class="overflow-hidden rounded-xl bg-(--color-outl-bg-elev)">
                      <For each={g.tasks}>
                        {(row) => (
                          <li class="border-b border-(--color-outl-border)/50 last:border-b-0">
                            {/* A div, not a button: the body may hold a ref or a
                                fence, interactive content a button may not contain. */}
                            <div
                              role="button"
                              tabindex="0"
                              data-block-refs-row={row.link.block_id}
                              onClick={() => props.onJump(row.link)}
                              onKeyDown={(e) => e.key === "Enter" && props.onJump(row.link)}
                              class="flex min-h-11 w-full cursor-pointer flex-col items-stretch gap-1 px-3 py-2.5 text-left active:bg-(--color-outl-border)/40"
                            >
                              <Show when={row.link.ancestors.length > 0}>
                                <span class="min-w-0 break-words text-caption1 text-(--color-outl-fg-dimmer)">
                                  <CrumbTrail crumbs={row.link.ancestors} />
                                </span>
                              </Show>
                              <span class="min-w-0 text-subheadline leading-snug">
                                <BlockReadBody
                                  block={row.link.source_block}
                                  embeds={embedResolver.embeds()}
                                  pageEmbeds={embedResolver.pageEmbeds()}
                                />
                              </span>
                            </div>
                          </li>
                        )}
                      </For>
                    </ul>
                  </section>
                )}
              </For>
            </Show>
          </Show>
        </div>
      </div>
    </Show>
  );
}

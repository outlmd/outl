import { For, Show, createSignal, onCleanup, onMount } from "solid-js";

import { blockRefBacklinks } from "@outl/shared/api/block-refs";
import type { Backlink } from "@outl/shared/api/types";
import { PageGlyph } from "@outl/shared/icons";
import { CrumbTrail, MarkdownInline, crumbTrailText } from "@outl/shared/markdown";

import { openBacklinkContext } from "../lib/backlink-jump";
import { closeBlockRefs } from "../lib/block-refs";
import { POPUP_SHELL_CLASS } from "../lib/chrome-classes";
import { rovingKeydown } from "../lib/keyboard-reach";
import { appState, setAppState } from "../lib/store";

const ROW = "[data-block-ref-row]";

/**
 * Who cites this block: the page, the breadcrumb and the text of each
 * citing block, read from the same rows the page's backlinks panel draws.
 *
 * Mounted only while open and asks **once, on mount** (invariant 15: a
 * list nobody opened is a column behind a closed panel). The fetch has its
 * own "Loading..." line and touches no page state, so the editor under it
 * keeps taking keys (`UX.md` -> Never block a keystroke).
 *
 * The rows are read-only. A click opens the citing block's page at that
 * block (`openBacklinkContext`) and closes the popover, because the block
 * this list is about may no longer be on screen.
 *
 * **It owns the keyboard**, as `<BacklinkFilterPopover />` does: every key
 * is `stopPropagation`ed so the window dispatcher never reads an arrow as
 * a Normal-mode motion. Esc closes it and gives focus back to the count.
 */
export function BlockRefsPopover(props: { blockId: string }) {
  const [rows, setRows] = createSignal<Backlink[] | null>(null);
  let root!: HTMLDivElement;
  let alive = true;

  const close = (restoreFocus: boolean) => {
    const button = root.parentElement?.querySelector<HTMLElement>("[data-block-ref-count]");
    closeBlockRefs(props.blockId);
    if (restoreFocus) button?.focus();
  };

  onMount(() => {
    root.focus();
    blockRefBacklinks(props.blockId)
      .then((r) => alive && setRows(r))
      .catch((e) => {
        if (!alive) return;
        setAppState("lastError", e instanceof Error ? e.message : String(e));
        setRows([]);
      });
  });

  const outside = (e: MouseEvent) => {
    const anchor = root.parentElement;
    if (anchor && !anchor.contains(e.target as Node)) close(false);
  };
  document.addEventListener("mousedown", outside);
  // Unmounting (the row left the page, or a navigation) closes it, so the
  // same block coming back does not reopen a list nobody asked for.
  onCleanup(() => {
    alive = false;
    document.removeEventListener("mousedown", outside);
    closeBlockRefs(props.blockId);
  });

  function jump(link: Backlink) {
    close(false);
    void openBacklinkContext(link);
  }

  return (
    <div
      ref={root}
      role="dialog"
      aria-label="Blocks that cite this block"
      data-block-refs-popover
      tabindex="-1"
      class={`absolute top-full right-0 z-30 mt-1 w-96 max-w-[80vw] outline-none ${POPUP_SHELL_CLASS}`}
      onClick={(e) => e.stopPropagation()}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === "Escape") {
          e.preventDefault();
          close(true);
        }
      }}
    >
      <Show
        when={rows() !== null}
        fallback={<p class="px-2 py-1.5 text-chrome-secondary opacity-60">Loading references…</p>}
      >
        <Show
          when={rows()!.length > 0}
          fallback={<p class="px-2 py-1.5 text-chrome-secondary opacity-60">No references found.</p>}
        >
          <ul role="list" onKeyDown={(e) => rovingKeydown(e, "vertical", { items: ROW })}>
            <For each={rows()!}>
              {(link) => (
                <li>
                  {/* Not a `<button>`: the rendered text can hold links and
                      chips, and a button may not contain another control. */}
                  <div
                    role="link"
                    tabindex="0"
                    data-block-ref-row
                    onClick={() => jump(link)}
                    onKeyDown={(e) => {
                      if (e.key !== "Enter") return;
                      e.preventDefault();
                      jump(link);
                    }}
                    class="block w-full rounded-md px-2 py-1.5 text-left opacity-90 hover:opacity-100 focus-visible:bg-selected/20"
                  >
                    <span class="flex items-center gap-2 text-chrome-secondary text-(--color-outl-fg-dimmer)">
                      <PageGlyph
                        kind={link.source_page?.kind === "journal" ? "journal" : "page"}
                        class="self-center"
                      />
                      <span class="min-w-0 flex-1 truncate">
                        {link.source_page?.title ?? "(no page)"}
                      </span>
                    </span>
                    <Show when={link.ancestors.length > 0}>
                      <span
                        class="block break-words text-chrome-tertiary text-(--color-outl-fg-dimmer) opacity-70"
                        title={crumbTrailText(link.ancestors)}
                      >
                        <CrumbTrail crumbs={link.ancestors} />
                      </span>
                    </Show>
                    <span class="block break-words">
                      <MarkdownInline
                        tokens={link.source_block.tokens}
                        variant="inline"
                        embeds={appState.embeds}
                        pageEmbeds={appState.pageEmbeds}
                      />
                    </span>
                  </div>
                </li>
              )}
            </For>
          </ul>
        </Show>
      </Show>
    </div>
  );
}

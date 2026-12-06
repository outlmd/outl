import { For, Show } from "solid-js";

import { FirstRunTips, isBlankOutline } from "@outl/shared/polish";
import type { BlockNode } from "@outl/shared/api/types";
import { PageAheadOfLogBanner, ParseWarningsBanner } from "@outl/shared/warnings";

import { appState } from "../lib/store";
import { BlockRow, type BlockCallbacks } from "./BlockRow";
import { PageSections } from "./PageSections";

/**
 * Boot placeholder for the outline body.
 *
 * Rendered only while `appState.page` is still null (the background
 * opener hasn't handed us today's journal yet). It occupies the same
 * column the real rows fill, so the content area reads as "already
 * laid out, filling in" instead of a bare `Loading…` that the outline
 * then displaces. Purely decorative — `aria-hidden` keeps it off the
 * a11y tree.
 */
function OutlineSkeleton() {
  // Row widths (percent) picked to look like natural outline text,
  // not a uniform block. Static list → stable across renders.
  const widths = [86, 68, 92, 54, 78, 64];
  return (
    <div class="animate-pulse space-y-3 pt-1" aria-hidden="true">
      <For each={widths}>
        {(w) => (
          <div class="flex items-center gap-2">
            <span class="h-1.5 w-1.5 shrink-0 rounded-full bg-(--color-outl-fg)/15" />
            <span
              class="h-3.5 rounded bg-(--color-outl-fg)/10"
              style={{ width: `${w}%` }}
            />
          </div>
        )}
      </For>
    </div>
  );
}

interface LiveDayBodyProps {
  rootBlocks: () => BlockNode[];
  editingId: () => string | null;
  visualSet: () => Set<string> | null;
  cb: BlockCallbacks;
  /** True while zoomed into a block: page sections stay hidden. */
  zoomed: () => boolean;
  /** Drawn as one day of the journal stream: no first-run tips between days. */
  inStream?: boolean;
  onAddFirstBlock: () => void;
  onOpenPage: (slug: string) => void;
}

/**
 * The editable body of the open page: warning banners, the block rows
 * (or the loading / empty state), then backlinks and sibling sections.
 *
 * Props are read through getters on purpose: Solid reactivity rides the
 * call, so destructuring would freeze the first render.
 */
export function LiveDayBody(props: LiveDayBodyProps) {
  return (
    <>
      <PageAheadOfLogBanner info={appState.mdAheadOfLog} client="desktop" />
      <ParseWarningsBanner warnings={appState.parseWarnings} />
      <Show
        when={props.rootBlocks().length > 0}
        fallback={
          // Loading → a skeleton in the outline's shape. Loaded and empty
          // (or zoomed into a leaf) → first-run tips and add-first-block.
          <Show when={appState.page} fallback={<OutlineSkeleton />}>
            <Show when={!props.inStream}>
              <FirstRunTips client="desktop" onStart={props.onAddFirstBlock} />
            </Show>
            <button
              type="button"
              onClick={props.onAddFirstBlock}
              class="rounded px-3 py-2 text-sm opacity-60 hover:bg-(--color-outl-fg)/5 hover:opacity-100"
            >
              Click to add the first block
            </button>
          </Show>
        }
      >
        <For each={props.rootBlocks()}>
          {(block) => (
            <BlockRow
              block={block}
              depth={0}
              editingId={props.editingId()}
              visualSet={props.visualSet()}
              cb={props.cb}
            />
          )}
        </For>
      </Show>

      {/* Backlinks, nested pages, namespace mentions — in that order
          below the outline (TUI parity), and none of them while
          zoomed: the header is a block there, so the page's
          references would read as that block's. */}
      <PageSections
        blank={!props.inStream && isBlankOutline(props.rootBlocks())}
        zoomed={props.zoomed()}
        onOpenPage={props.onOpenPage}
      />
    </>
  );
}

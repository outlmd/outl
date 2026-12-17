import { Show } from "solid-js";

import { blockRefCount, openBlockId, toggleBlockRefs } from "../lib/block-refs";
import { BlockRefsPopover } from "./BlockRefsPopover";

/**
 * The dim count at the end of a block's row: how many blocks cite it
 * with `((blk-...))` or `!((blk-...))`. Nothing when the answer is zero.
 *
 * Always visible, not `.outl-row-chrome`: a count that appears only on
 * hover tells you about a reference after you have already stopped
 * reading. It is a `shrink-0` flex sibling of the body, so it takes its
 * own width instead of reflowing the editor, and it sits inside the row's
 * right padding, clear of `.outl-saved-mark`.
 *
 * The count arrives behind the page (`lib/outline-transclusions.ts`), so
 * a row paints without it and gains it when the batched answer lands.
 */
export function BlockRefCount(props: { blockId: string }) {
  const count = () => blockRefCount(props.blockId);
  const open = () => openBlockId() === props.blockId;

  return (
    <Show when={count() > 0}>
      <span class="relative mt-[3px] ml-2 shrink-0">
        <button
          type="button"
          data-block-ref-count
          aria-label={`Referenced by ${count()} ${count() === 1 ? "block" : "blocks"}`}
          aria-expanded={open()}
          onClick={(e) => {
            e.stopPropagation();
            toggleBlockRefs(props.blockId);
          }}
          class="rounded px-1 text-chrome-secondary text-(--color-outl-fg-dimmer) hover:text-(--color-outl-fg)"
        >
          {count()}
        </button>
        <Show when={open()}>
          <BlockRefsPopover blockId={props.blockId} />
        </Show>
      </span>
    </Show>
  );
}

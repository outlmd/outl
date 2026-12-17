import { For, Show, type JSX } from "solid-js";

import type { BlockNode } from "@outl/shared/api/types";
import { QuoteWrap, isBlockQuoted, type BlockRefClickHandler, type EmbedMap, type PageEmbedMap } from "@outl/shared/markdown";

import type { StreamIntent } from "@outl/shared/journal-stream";
import { haptic } from "../lib/haptics";
import { INTERACTIVE_TAP_TARGETS, rowPadLeft } from "./BlockBody";
import { BulletOrCheckbox } from "./BlockMarkers";
import { BlockReadBody } from "./BlockReadBody";

export interface StreamPreviewRowProps {
  node: BlockNode;
  depth?: number;
  /** Every gesture on a preview is a request to move focus to its day. */
  onActivate: (blockId: string, intent: StreamIntent) => void;
  embeds?: EmbedMap;
  pageEmbeds?: PageEmbedMap;
  onRefClick?: (target: string) => void;
  onBlockRefClick?: BlockRefClickHandler;
  onTagClick?: (tag: string) => void;
  onLinkClick?: (href: string) => void;
}

/**
 * One block of a day that is shown but not focused, with its subtree.
 *
 * A preview is a drawing, not a row of the page on screen. It draws the
 * block with `BlockReadBody`, the same read renderer the outline and the
 * backlinks use, and differs from `BlockRow` in what it refuses:
 *
 * - **No `data-block-id`.** Drop targets, the caret and find resolve that
 *   attribute against the page on screen. A preview carries
 *   `data-stream-block-id`, which `findBlockAnchor` also understands.
 * - **No long-press menu, no swipe, no fold.** Each of those would act on a
 *   page that is not the open one. Folding is the page's state, not the
 *   preview's, so a collapsed block stays collapsed.
 * - **Nothing writes from here.** A tap, the checkbox and the bullet all
 *   call `onActivate`, which makes the day the open one first.
 */
export function StreamPreviewRow(props: StreamPreviewRowProps): JSX.Element {
  const depth = () => props.depth ?? 0;
  const activate = (intent: StreamIntent) => {
    haptic("light");
    props.onActivate(props.node.id, intent);
  };
  return (
    <div data-stream-block-id={props.node.id}>
      <div
        class="flex items-start gap-2.5 rounded-md py-[5px] pr-4"
        style={{ "padding-left": `${rowPadLeft(depth())}px` }}
        onClick={(e) => {
          // A ref, a tag, a link or the bullet handled its own tap.
          if ((e.target as HTMLElement | null)?.closest(INTERACTIVE_TAP_TARGETS)) {
            return;
          }
          activate("edit");
        }}
      >
        <BulletOrCheckbox
          todo={props.node.todo}
          onToggle={() => activate("toggle-todo")}
          onFocus={() => activate("edit")}
        />
        <QuoteWrap
          quoted={isBlockQuoted(props.node.text)}
          baseClass="flex min-w-0 flex-1"
          chromeClass="rounded-r-md border-l-2 border-(--color-outl-fg-dim)/40 bg-(--color-outl-fg-dim)/[0.05] pl-2"
        >
          <div class="min-w-0 flex-1">
            <BlockReadBody
              block={props.node}
              embeds={props.embeds}
              pageEmbeds={props.pageEmbeds}
              onRefClick={props.onRefClick}
              onBlockRefClick={props.onBlockRefClick}
              onTagClick={props.onTagClick}
              onLinkClick={props.onLinkClick}
            />
          </div>
        </QuoteWrap>
      </div>
      <Show when={!props.node.collapsed && props.node.children.length > 0}>
        <For each={props.node.children}>
          {(child) => <StreamPreviewRow {...props} node={child} depth={depth() + 1} />}
        </For>
      </Show>
    </div>
  );
}

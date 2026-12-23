import { Show } from "solid-js";

import { CrumbTrail, crumbTrailText, isBlockQuoted, QuoteWrap } from "@outl/shared/markdown";
import type { UnlinkedRef } from "@outl/shared/api/unlinked-references";

import { openBacklinkContext, openBlockRefSource } from "../lib/backlink-jump";
import {
  handleLinkClick,
  handleOpenPage,
  handleRefClick,
  handleTagClick,
} from "../lib/outline-navigation";
import type { BodyCallbacks } from "./block-callbacks";
import { BlockBody } from "./BlockBody";

export interface UnlinkedReferenceRowProps {
  row: UnlinkedRef;
  /** Title of the page the block lives on, for the button's name. */
  sourceTitle: string;
  linking: boolean;
  onLink: () => void;
}

/**
 * One mention: breadcrumb, the block as the page draws it, and `Link`.
 * The block is read-only here; a click opens it on its own page.
 */
export function UnlinkedReferenceRow(props: UnlinkedReferenceRowProps) {
  const open = () => void openBacklinkContext(props.row);
  const callbacks: BodyCallbacks = {
    // A run writes to the block's page, so it happens over there.
    onRunCodeBlock: () => openBacklinkContext(props.row),
    onOpenPage: (slug) => void handleOpenPage(slug),
    onRefClick: (target) => void handleRefClick(target),
    onBlockRefClick: (_handle, resolved) => void openBlockRefSource(resolved),
    onTagClick: handleTagClick,
    onLinkClick: handleLinkClick,
  };
  return (
    <li class="flex items-start gap-2" data-unlinked-row={props.row.block_id}>
      <div class="min-w-0 flex-1">
        <Show when={props.row.ancestors.length > 0}>
          <div
            class="break-words px-1 pt-0.5 text-chrome-secondary opacity-40"
            title={crumbTrailText(props.row.ancestors)}
          >
            <CrumbTrail
              crumbs={props.row.ancestors}
              onRefClick={callbacks.onRefClick}
              onTagClick={callbacks.onTagClick}
            />
          </div>
        </Show>
        <QuoteWrap
          quoted={isBlockQuoted(props.row.source_block.text)}
          baseClass="flex min-w-0 rounded px-1 py-0.5 text-sm leading-snug"
          chromeClass="rounded-r-md border-l-2 border-(--color-outl-fg-dimmer)/50 bg-(--color-outl-fg-dimmer)/[0.06] pl-2"
        >
          <div class="min-w-0 flex-1">
            <BlockBody block={props.row.source_block} cb={callbacks} onStartEdit={open} />
          </div>
        </QuoteWrap>
      </div>
      <Show when={props.row.source_page}>
        <button
          type="button"
          class="shrink-0 rounded border border-(--color-outl-border) px-2 py-0.5 text-chrome-secondary hover:text-(--color-outl-accent) disabled:opacity-40"
          aria-label={`Link mention in ${props.sourceTitle}`}
          disabled={props.linking}
          onClick={() => props.onLink()}
        >
          Link
        </button>
      </Show>
    </li>
  );
}

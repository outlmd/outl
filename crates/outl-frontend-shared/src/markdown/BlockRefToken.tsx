import { Show, type JSX } from "solid-js";

import type { ResolvedBlock } from "../api/types";

/** Fired when the user follows a resolved `((blk-…))` ref or `!((blk-…))`
 *  embed. `handle` is the token's text and `resolved` carries the source
 *  page and block. It is never a page name: a client opens
 *  `resolved.page_slug` and selects `resolved.block_id`, and must not hand
 *  the handle to `openRef`, which would open or create a page called
 *  `blk-…`. */
export type BlockRefClickHandler = (
  handle: string,
  resolved: ResolvedBlock,
) => void;

/** Task glyph prefix for a resolved block's `status`. Same glyphs the TUI
 *  draws. */
function statusMark(status: ResolvedBlock["status"]): string {
  if (status === "done") return "✓ ";
  if (status === "doing") return "◐ ";
  if (status === "todo") return "☐ ";
  return "";
}

interface BlockRefTokenProps {
  kind: "blockref" | "embed";
  /** The handle as written, `blk-XXXXXX`. */
  handle: string;
  inline: boolean;
  /** Read lazily: the resolve lands a round-trip after the row mounts. */
  embeds: () => Record<string, ResolvedBlock> | undefined;
  onBlockRefClick?: BlockRefClickHandler;
}

/**
 * A `((blk-…))` ref or `!((blk-…))` embed. Resolved, it shows the source
 * block's text and, when the host passes `onBlockRefClick`, follows to the
 * source. Orphans (unresolved handles) stay inert, like the TUI. Without
 * the handler the click is not stopped, so it reaches the row (edit on
 * desktop, select on mobile), the same rule as `[[ref]]`.
 */
export function BlockRefToken(props: BlockRefTokenProps): JSX.Element {
  const attr = () =>
    props.kind === "embed"
      ? { "data-outl-embed": props.handle }
      : { "data-outl-blockref": props.handle };
  const follow = (resolved: ResolvedBlock) => ({
    role: props.onBlockRefClick ? ("button" as const) : undefined,
    onClick: (e: MouseEvent) => {
      if (!props.onBlockRefClick) return;
      e.stopPropagation();
      props.onBlockRefClick(props.handle, resolved);
    },
  });
  const pointer = () => ({ "cursor-pointer": !!props.onBlockRefClick });

  return (
    <Show
      when={props.embeds()?.[props.handle]}
      fallback={
        props.kind === "embed" ? (
          <span class="rounded bg-(--color-outl-accent)/12 px-1 font-mono text-[length:calc(13px*var(--outl-type-scale,1))] text-(--color-outl-accent)">
            !{props.handle}
          </span>
        ) : (
          <span class="rounded bg-(--color-outl-border)/30 px-1 font-mono text-[length:calc(13px*var(--outl-type-scale,1))] text-(--color-outl-fg-dim)">
            {props.handle}
          </span>
        )
      }
    >
      {(resolved) =>
        props.kind === "embed" ? (
          <span
            {...attr()}
            {...follow(resolved())}
            classList={pointer()}
            class="rounded bg-(--color-outl-accent)/8 px-1 py-0.5 text-[length:calc(13px*var(--outl-type-scale,1))] text-(--color-outl-fg)"
          >
            ↳ {statusMark(resolved().status)}
            {resolved().text}
          </span>
        ) : (
          <span
            {...attr()}
            {...follow(resolved())}
            classList={pointer()}
            class={
              props.inline
                ? "text-(--color-outl-ref-link-fg)"
                : "rounded-md bg-(--color-outl-accent)/12 px-1.5 py-0.5 text-[length:calc(15px*var(--outl-type-scale,1))] font-medium text-(--color-outl-accent)"
            }
          >
            {statusMark(resolved().status)}
            {resolved().text}
          </span>
        )
      }
    </Show>
  );
}

import { For, type JSX, Show } from "solid-js";

import type { PageMeta, PluginCommand } from "@outl/shared/api/types";
import type { BlockHit } from "@outl/shared/api/commands";
import type { EmojiHit } from "@outl/shared/api/commands";
import { PageGlyph } from "@outl/shared/icons";

/**
 * The floating suggestion lists the desktop shows while the caret sits
 * inside an open trigger — `[[…]]`, `((…))`, `:shortcode`, `/command`.
 *
 * All four are anchored just below the block's textarea and differ only
 * in how one row is drawn, so the shell lives here once and each popup
 * supplies its own row. They were four near-identical copies inside
 * `BlockRow.tsx` until the file-size ratchet forced the split; the
 * duplication was the reason a fix to one (the `onMouseDown` note
 * below) had to be re-applied to the other three by hand.
 *
 * Selection uses `onMouseDown` + `preventDefault` (not `onClick`): a
 * plain click would blur the textarea first, firing its `onBlur`
 * commit and tearing down edit mode before the pick registered.
 * Preventing the default on mousedown keeps focus in the textarea so
 * the accept handler can splice the value and re-park the caret.
 */
function SuggestPopup<T>(props: {
  items: T[];
  activeIndex: number;
  onHover: (i: number) => void;
  onPick: (item: T) => void;
  /** Tailwind width literal. Passed as a literal so the JIT sees it. */
  widthClass: string;
  /** Tailwind gap literal for the row button. */
  gapClass: string;
  row: (item: T) => JSX.Element;
}) {
  return (
    <Show when={props.items.length > 0}>
      <ul
        class={`absolute top-full left-0 z-30 mt-1 max-h-56 overflow-y-auto rounded-pop border border-(--color-outl-border)/60 bg-(--color-outl-bg-elev) p-1 text-chrome shadow-pop ${props.widthClass}`}
        role="listbox"
      >
        <For each={props.items}>
          {(item, i) => (
            <li role="option" aria-selected={i() === props.activeIndex}>
              <button
                type="button"
                onMouseDown={(e) => {
                  e.preventDefault();
                  props.onPick(item);
                }}
                onMouseEnter={() => props.onHover(i())}
                class={`flex w-full items-center rounded-md px-2 py-1.5 text-left ${props.gapClass} ${
                  i() === props.activeIndex
                    ? "bg-selected/20 text-(--color-outl-fg)"
                    : "hover:bg-(--color-outl-fg)/5"
                }`}
              >
                {props.row(item)}
              </button>
            </li>
          )}
        </For>
      </ul>
    </Show>
  );
}

/**
 * Page suggestions for an open `[[…]]`.
 */
export function RefSuggestPopup(props: {
  items: PageMeta[];
  activeIndex: number;
  onHover: (i: number) => void;
  onPick: (page: PageMeta) => void;
}) {
  return (
    <SuggestPopup
      items={props.items}
      activeIndex={props.activeIndex}
      onHover={props.onHover}
      onPick={props.onPick}
      widthClass="w-72"
      gapClass="gap-1.5"
      row={(page) => (
        <>
          <PageGlyph icon={page.icon} kind={page.kind} class="shrink-0 opacity-70" />
          <span class="truncate">
            {page.kind === "journal" ? page.slug : page.title}
          </span>
        </>
      )}
    />
  );
}

/**
 * Block suggestions for an open `((…))`. Each row shows the block's
 * text snippet with its hosting page slug dimmed on the right, so the
 * user picks by content — the `blk-XXXXXX` handle it inserts is never
 * shown, it's an internal id, not something the user reasons about.
 */
export function BlockSuggestPopup(props: {
  items: BlockHit[];
  activeIndex: number;
  onHover: (i: number) => void;
  onPick: (hit: BlockHit) => void;
}) {
  return (
    <SuggestPopup
      items={props.items}
      activeIndex={props.activeIndex}
      onHover={props.onHover}
      onPick={props.onPick}
      widthClass="w-96"
      gapClass="gap-2"
      row={(hit) => (
        <>
          <span class="min-w-0 flex-1 truncate">
            {hit.text || "(empty block)"}
          </span>
          <span class="shrink-0 truncate text-chrome-secondary opacity-60">
            {hit.source_slug}
          </span>
        </>
      )}
    />
  );
}

/**
 * Emoji-shortcode suggestions for an open `:shortcode` trigger. The row
 * shows the glyph on the left and the canonical `:shortcode:` form on
 * the right, so the user can scan by glyph but still see the literal
 * that will land on disk.
 */
export function EmojiSuggestPopup(props: {
  items: EmojiHit[];
  activeIndex: number;
  onHover: (i: number) => void;
  onPick: (hit: EmojiHit) => void;
}) {
  return (
    <SuggestPopup
      items={props.items}
      activeIndex={props.activeIndex}
      onHover={props.onHover}
      onPick={props.onPick}
      widthClass="w-72"
      gapClass="gap-2"
      row={(hit) => (
        <>
          <span aria-hidden="true" class="shrink-0 text-base">
            {hit.glyph}
          </span>
          <span class="truncate font-mono text-chrome-secondary opacity-80">
            :{hit.shortcode}:
          </span>
        </>
      )}
    />
  );
}

/**
 * The `/command` slash menu for a block-initial `/` trigger — the
 * desktop's inline equivalent of the TUI slash overlay. Each row shows
 * the command **id** monospaced (what the user types, mirrors `/stats`
 * in the CLI) with the human title dimmed beside it.
 */
export function SlashCommandPopup(props: {
  items: PluginCommand[];
  activeIndex: number;
  onHover: (i: number) => void;
  onPick: (cmd: PluginCommand) => void;
}) {
  return (
    <SuggestPopup
      items={props.items}
      activeIndex={props.activeIndex}
      onHover={props.onHover}
      onPick={props.onPick}
      widthClass="w-72"
      gapClass="gap-2"
      row={(cmd) => (
        <>
          <span class="shrink-0 font-mono text-chrome-secondary">/{cmd.command_id}</span>
          <span class="truncate opacity-70">{cmd.title}</span>
        </>
      )}
    />
  );
}

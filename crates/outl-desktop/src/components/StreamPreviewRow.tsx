import { For, Show } from "solid-js";

import type { BlockNode } from "@outl/shared/api/types";
import { isBlockQuoted, QuoteWrap } from "@outl/shared/markdown";

import type { BodyCallbacks } from "./block-callbacks";
import { BlockBody } from "./BlockBody";

/** What a gesture on a preview row asks the day to do once it has focus. */
export type StreamIntent = "edit" | "toggle-todo" | "focus";

const BULLET: Record<string, string> = {
  DONE: "▣",
  DOING: "▨",
  TODO: "▢",
};

/**
 * One block of a day that is shown but not focused in the journal stream,
 * with its subtree beneath it.
 *
 * A preview is a drawing, not a row of the page on screen. It carries
 * `data-stream-block-id` and **never** `data-block-id`, because the cursor
 * and find resolve that attribute against the focused page. It has no
 * context menu, writes nothing to the store, and every gesture is a request
 * to `onActivate`, which moves focus to that day before anything happens.
 * A fence's Run is such a request too: running code in a day the user has
 * not focused would execute on a page they are not on.
 */
export function StreamPreviewRow(props: {
  node: BlockNode;
  depth?: number;
  onActivate: (blockId: string, intent: StreamIntent) => void;
}) {
  const depth = () => props.depth ?? 0;
  // Fixed per row: `<BlockBody />` reads these once at mount.
  const cb: BodyCallbacks = {
    onRunCodeBlock: async (id) => props.onActivate(id, "focus"),
    onOpenPage: () => {},
    onRefClick: () => {},
    onTagClick: () => {},
  };
  const todo = () => props.node.todo;
  return (
    <div
      data-stream-block-id={props.node.id}
      style={depth() > 0 ? { "padding-left": "1.25rem" } : undefined}
    >
      <div class="flex items-start text-sm leading-snug">
        <button
          type="button"
          {...(todo() ? { "data-todo": "true" } : {})}
          class={`mt-[5px] mr-2 ml-[18px] w-3 shrink-0 text-center text-[13px] leading-none hover:opacity-70 ${
            todo() === "DONE"
              ? "text-(--color-outl-todo-done-fg)"
              : todo()
                ? "text-(--color-outl-todo-open-fg)"
                : "text-(--color-outl-fg-dimmer)"
          }`}
          aria-label={todo() ? "Toggle TODO" : "Open block"}
          onClick={(e) => {
            e.stopPropagation();
            props.onActivate(props.node.id, todo() ? "toggle-todo" : "focus");
          }}
        >
          {todo() ? (BULLET[todo()!] ?? "•") : "•"}
        </button>
        <QuoteWrap
          quoted={isBlockQuoted(props.node.text)}
          baseClass={`min-w-0 flex-1 ${todo() === "DONE" ? "line-through opacity-60" : ""}`}
          chromeClass="rounded-r-md border-l-2 border-(--color-outl-fg-dimmer)/50 bg-(--color-outl-fg-dimmer)/[0.06] pl-2"
        >
          {/* Keyed on text: the body decides its shape once, at mount. */}
          <Show when={`${props.node.id}\u0000${props.node.text}`} keyed>
            {(_shape) => (
              <BlockBody
                block={props.node}
                cb={cb}
                onStartEdit={() => props.onActivate(props.node.id, "edit")}
              />
            )}
          </Show>
        </QuoteWrap>
      </div>
      <Show when={!props.node.collapsed && props.node.children.length > 0}>
        <For each={props.node.children}>
          {(child) => (
            <StreamPreviewRow
              node={child}
              depth={depth() + 1}
              onActivate={props.onActivate}
            />
          )}
        </For>
      </Show>
    </div>
  );
}

import { For, Show, type JSX } from "solid-js";

import type { InlineToken } from "../api/types";
import { journalRefLabel } from "../journal/title-format";
import { REF_LINK_CLASS } from "./MarkdownInline";

/**
 * The tokens of `value` in a `property_tokens` map, only when they hold a
 * ref. The shape check matters: a value such as `constructor` would
 * otherwise read `Object.prototype`.
 */
export function propertyRefTokens(
  map: Record<string, InlineToken[]> | undefined,
  value: string,
): InlineToken[] | undefined {
  const tokens = map?.[value];
  return Array.isArray(tokens) && tokens.some((t) => t.kind === "ref")
    ? tokens
    : undefined;
}

export interface PropertyValueProps {
  value: string;
  /** The backend's tokens for `value` (`plain` and `ref` only). */
  tokens?: InlineToken[];
  /** Omit and a ref stays plain text. */
  onRefClick?: (target: string) => void;
}

/**
 * A property value with its `[[ref]]`s as links.
 *
 * A ref is a real `<button>`, so a host must not put this inside another
 * button.
 */
export function PropertyValue(props: PropertyValueProps): JSX.Element {
  return (
    <Show when={props.onRefClick && props.tokens} fallback={props.value}>
      {(tokens) => (
        <For each={tokens()}>
          {(tok) =>
            tok.kind === "ref" ? (
              <button
                type="button"
                data-outl-ref={tok.value}
                class={REF_LINK_CLASS}
                onClick={(e) => {
                  e.stopPropagation();
                  props.onRefClick?.(tok.value);
                }}
                onKeyDown={(e) => {
                  // The native activation still runs; only the outline's
                  // key dispatcher must not see it.
                  if (e.key === "Enter" || e.key === " ") e.stopPropagation();
                }}
              >
                {journalRefLabel(tok.value)}
              </button>
            ) : "value" in tok ? (
              tok.value
            ) : null
          }
        </For>
      )}
    </Show>
  );
}

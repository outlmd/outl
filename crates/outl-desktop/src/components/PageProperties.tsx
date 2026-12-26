import { Show } from "solid-js";

import type { PageMeta } from "@outl/shared/api/types";
import type { FocusView } from "@outl/shared/outline";

import { appState, setAppState } from "../lib/store";
import { PagePropertyBand } from "./PagePropertyBand";

/**
 * The page's own `key:: value` properties (`icon::`, `type::`, …): one
 * summary line, expandable to a stacked form over the same editor the
 * block chips use, because they are the same data (issue #13).
 *
 * It belongs to the page body, so it scrolls with it: `<PageHeader />`
 * mounts it below a stream day's pinned heading, `<OutlineView />` mounts
 * it inside the scroller of a single page. Hidden while zoomed: the
 * header is a *block* then, and page metadata under a block title reads
 * as the block's.
 */
export function PageProperties(props: {
  focus: () => FocusView | null;
  /** Journal stream: the day above. Omitted for `appState.page`. */
  page?: PageMeta;
  readOnly?: boolean;
  onRefClick: (target: string) => void;
  onSetPageProperty: (key: string, value: string) => void;
}) {
  return (
    <div class="pb-2">
      <Show when={!props.focus() && !props.readOnly && (props.page ?? appState.page)}>
        <PagePropertyBand
          properties={appState.pageProperties}
          pageTitle={appState.page?.title ?? ""}
          tokens={appState.pagePropertyTokens}
          onRefClick={props.onRefClick}
          onCommit={props.onSetPageProperty}
          onError={(msg) => setAppState("lastError", msg)}
          chipClass="rounded bg-(--color-outl-fg)/8 px-1.5 py-0.5 text-chrome-secondary opacity-70 hover:opacity-100"
          inputClass="rounded border border-(--color-outl-accent)/50 bg-(--color-outl-bg) px-1.5 py-0.5 text-chrome-secondary outline-none"
        />
      </Show>
    </div>
  );
}

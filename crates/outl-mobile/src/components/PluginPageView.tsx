import { type JSX, Show } from "solid-js";

import type { PageMeta } from "@outl/shared/api/types";
import { createPluginPageView } from "@outl/shared/plugins/page-view";

import { applyPluginReply, type PluginReplySink } from "../lib/plugin-reply";

/**
 * The phone's body of a page, which a plugin may draw for its `type::`.
 *
 * It wraps the outline `<section>` the Journal always rendered: the host is
 * asked once per page, and until a view comes back (or when none does) the
 * children, the ordinary outline, are what shows, still editable. With a
 * view, a sandboxed `<iframe>` (`kind: "rich"`) or a read-only block
 * (`"text"`) takes over, and a 44pt "Show outline" / "Show view" row flips
 * between the two.
 *
 * **Security — do not weaken.** `sandbox="allow-scripts"` with **no**
 * `allow-same-origin`: the plugin script runs in an opaque origin and
 * reaches the app only through `postMessage`, gated by
 * `acceptBridgeMessage` inside `createPluginPageView`. Unlike
 * `<PluginViewOverlay />` this frame takes touches: it is a page, not an
 * effect.
 */
export function PluginPageView(props: {
  page: PageMeta | undefined;
  /** Where a command's run outcome goes (toast, overlay, refreshed page). */
  sink: PluginReplySink;
  class?: string;
  /** The outline. */
  children: JSX.Element;
}) {
  const page = createPluginPageView({
    slug: () => props.page?.slug ?? "",
    pageType: () => (props.page?.slug ? props.page.page_type : null),
    onRun: (run) => applyPluginReply(run, props.sink),
  });

  return (
    <section class={props.class}>
      <Show when={page.view()}>
        <div class="flex justify-end px-4">
          <button
            type="button"
            class="min-h-11 px-2 text-chrome-secondary text-(--color-outl-fg-dim) active:text-(--color-outl-fg)"
            onClick={page.toggle}
          >
            {page.showingView() ? "Show outline" : "Show view"}
          </button>
        </div>
      </Show>
      <Show when={page.showingView() ? page.view() : null} fallback={props.children}>
        {(view) => (
          <Show
            when={view().kind === "rich"}
            fallback={
              <pre
                data-outl-plugin-page-text
                class="mx-4 whitespace-pre-wrap break-words rounded-md border border-(--color-outl-border) p-3 font-mono text-(--color-outl-fg)"
              >
                {view().content ?? ""}
              </pre>
            }
          >
            <iframe
              ref={page.setFrame}
              // SECURITY: allow-scripts WITHOUT allow-same-origin. Never add it.
              // The CSP meta inside `page.html()` is part of the isolation: no raw `view().html`.
              // `page.setFrame` also guards against the frame navigating itself away.
              sandbox="allow-scripts"
              srcdoc={page.html()}
              title={`${view().plugin_id} page view`}
              class="h-[70vh] w-full border-0"
            />
          </Show>
        )}
      </Show>
    </section>
  );
}

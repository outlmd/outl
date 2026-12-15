import { type JSX, Show } from "solid-js";

import type { PluginRunReply } from "@outl/shared/api/types";
import { createPluginPageView } from "@outl/shared/plugins/page-view";

/**
 * A page a plugin draws for its `type::`, in place of the outline.
 *
 * Asks the host once per page; until a view comes back (or when none does)
 * it renders `children`, the ordinary outline, so the page is never in a
 * loading state and never loses a keystroke. With a view, a persistent
 * sandboxed `<iframe>` (`kind: "rich"`) or a read-only block (`"text"`)
 * takes over, and "Show outline" / "Show view" flips between the two.
 *
 * **Security — do not weaken.** `sandbox="allow-scripts"` with **no**
 * `allow-same-origin`: the plugin script runs in an opaque origin and
 * reaches the app only through `postMessage`, which
 * `createPluginPageView` gates with `acceptBridgeMessage`. Unlike
 * `<PluginEffectLayer />` this frame takes pointer events: it is a surface
 * the user works in, not an effect painted over one.
 */
export function PluginPageView(props: {
  slug: string;
  pageType: string;
  onRun?: (run: PluginRunReply) => void;
  /** The outline: shown until a view arrives, and whenever it is toggled on. */
  children: JSX.Element;
}) {
  const page = createPluginPageView({
    slug: () => props.slug,
    pageType: () => props.pageType,
    onRun: (run) => props.onRun?.(run),
  });

  return (
    <>
      <Show when={page.view()}>
        <div class="mb-2 flex justify-end">
          <button
            type="button"
            class="rounded-md px-2 py-0.5 text-chrome-secondary text-(--color-outl-fg-dim) hover:text-(--color-outl-fg)"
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
                class="whitespace-pre-wrap break-words rounded-md border border-(--color-outl-border) p-3 font-mono text-(--color-outl-fg)"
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
              class="h-[70vh] w-full rounded-md border border-(--color-outl-border)"
            />
          </Show>
        )}
      </Show>
    </>
  );
}

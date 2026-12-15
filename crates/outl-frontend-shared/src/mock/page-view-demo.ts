import type { PluginPageViewDto } from "../api/plugins";

/**
 * What the page-view demo plugin (`examples/page-view-demo`) draws for a
 * `type:: demo-card` page, for the browser mock.
 *
 * A static copy, not the plugin: the mock has no plugin host, so this is
 * the markup `richView` in that plugin's `src/index.ts` produces, kept to
 * inline style and inline script so it runs under the page-view CSP
 * (`@outl/shared/plugins/page-view-csp`). When the plugin's markup
 * changes, this is the copy to refresh.
 */

export const DEMO_CARD_TYPE = "demo-card";
export const DEMO_PLUGIN_ID = "page-view-demo";

const escapeHtml = (s: string) =>
  s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

export interface DemoCard {
  slug: string;
  title: string;
  count: number;
  /** The properties listed under the count: everything but `type`, `count` and `view`. */
  props: Array<[string, string]>;
  blocks: number;
}

export function demoCardView(card: DemoCard): PluginPageViewDto {
  const rows = card.props
    .filter(([k]) => !["type", "count", "view"].includes(k.toLowerCase()))
    .sort(([a], [b]) => a.localeCompare(b))
    .map(([k, v]) => `<tr><th>${escapeHtml(k)}</th><td>${escapeHtml(v)}</td></tr>`)
    .join("");
  const html = `<!doctype html>
<meta charset="utf-8">
<style>
  :root { color-scheme: light dark; font-family: system-ui, sans-serif; }
  body { margin: 1.5rem; }
  h1 { margin: 0 0 .5rem; font-size: 1.25rem; }
  .count { font-size: 2.5rem; margin: .5rem 0; }
  th { text-align: left; padding-right: 1rem; font-weight: 600; }
  button { font: inherit; padding: .4rem .9rem; }
  small { opacity: .7; }
</style>
<h1>${escapeHtml(card.title)}</h1>
<div class="count">${card.count}</div>
<button id="bump" data-page="${escapeHtml(card.slug)}">Bump</button>
<table>${rows}</table>
<p><small>${card.blocks} blocks, 0 with properties</small></p>
<script>
  document.getElementById("bump").addEventListener("click", function (e) {
    parent.postMessage(
      { type: "outl:command", command: "bump", args: { page: e.currentTarget.dataset.page } },
      "*"
    );
  });
</script>`;
  return {
    plugin_id: DEMO_PLUGIN_ID,
    page_type: DEMO_CARD_TYPE,
    kind: "rich",
    html,
    commands: ["bump"],
  };
}

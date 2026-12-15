"use strict";
(() => {
  // ../../plugin-sdk/src/index.ts
  function definePlugin(def) {
    if (def === null || typeof def !== "object") {
      throw new TypeError("definePlugin: expected a plugin definition object");
    }
    if (typeof def.activate !== "function") {
      throw new TypeError("definePlugin: `activate` must be a function");
    }
    if (def.deactivate !== void 0 && typeof def.deactivate !== "function") {
      throw new TypeError(
        "definePlugin: `deactivate` must be a function when provided"
      );
    }
    const host = globalThis;
    host.__outl_register?.(def);
    return def;
  }

  // src/index.ts
  var PAGE_TYPE = "demo-card";
  function prop(props, key) {
    if (!props) return void 0;
    const wanted = key.toLowerCase();
    for (const k of Object.keys(props)) {
      if (k.toLowerCase() === wanted) return props[k];
    }
    return void 0;
  }
  function isDemoCard(p) {
    return prop(p.props, "type")?.trim().toLowerCase() === PAGE_TYPE;
  }
  function countOf(props) {
    const n = Number.parseInt(prop(props, "count") ?? "", 10);
    return Number.isFinite(n) && n > 0 ? n : 0;
  }
  function escapeHtml(s) {
    return s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
  }
  function oneLine(s) {
    return s.replace(/\s+/g, " ").trim();
  }
  function slugify(s) {
    return s.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "").slice(0, 40).replace(/-+$/g, "");
  }
  function hostOf(url) {
    return /^https?:\/\/([^/?#:]+)/i.exec(url)?.[1] ?? "";
  }
  function listedProps(page) {
    return Object.entries(page.props ?? {}).filter(([k]) => !["type", "count", "view"].includes(k.toLowerCase())).sort(([a], [b]) => a.localeCompare(b));
  }
  function textView(page) {
    const lines = [`# ${page.title}`, "", `count: ${countOf(page.props)}`];
    for (const [k, v] of listedProps(page)) lines.push(`${k}: ${v}`);
    lines.push("", `${page.blocks.length} blocks`);
    return { kind: "text", content: lines.join("\n") };
  }
  function richView(page) {
    const rows = listedProps(page).map(([k, v]) => `<tr><th>${escapeHtml(k)}</th><td>${escapeHtml(v)}</td></tr>`).join("");
    const withProps = page.blocks.filter((b) => b.props !== void 0).length;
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
<h1>${escapeHtml(page.title)}</h1>
<div class="count">${countOf(page.props)}</div>
<button id="bump" data-page="${escapeHtml(page.slug)}">Bump</button>
<table>${rows}</table>
<p><small>${page.blocks.length} blocks, ${withProps} with properties</small></p>
<script>
  document.getElementById("bump").addEventListener("click", function (e) {
    parent.postMessage(
      { type: "outl:command", command: "bump", args: { page: e.currentTarget.dataset.page } },
      "*"
    );
  });
</script>`;
    return { kind: "rich", html };
  }
  function readLaterPage(ctx, ev) {
    const label = oneLine(ev.title ?? "") || hostOf(ev.url) || ev.url;
    const base = slugify(ev.title ?? "") || slugify(hostOf(ev.url)) || "article";
    const slug = `${base}-${ev.captureId.slice(-6).toLowerCase()}`;
    ctx.page.create(slug);
    ctx.page.setProp(slug, "type", PAGE_TYPE);
    ctx.page.setProp(slug, "title", label);
    ctx.page.setProp(slug, "url", oneLine(ev.url));
    ctx.page.setProp(slug, "capture-id", ev.captureId);
    if (ev.assetPath) ctx.page.setProp(slug, "asset", ev.assetPath);
    if (ev.error) ctx.page.setProp(slug, "error", oneLine(ev.error));
    const body = [{ text: `[${label}](${ev.url})` }];
    if (ev.assetPath) body.push({ text: `[Saved article](${ev.assetPath})` });
    if (ev.excerpt) body.push({ text: oneLine(ev.excerpt) });
    ctx.page.appendTree(slug, body);
  }
  var index_default = definePlugin({
    activate(ctx) {
      ctx.commands.register("bump", async (args) => {
        const cards = (await ctx.page.list()).filter(isDemoCard);
        const wanted = typeof args?.page === "string" ? args.page : void 0;
        const target = wanted ? cards.find((p) => p.slug === wanted) : cards[0];
        if (!target) {
          ctx.ui.notify("No demo-card page. Give a page the property `type:: demo-card`.");
          return;
        }
        const next = countOf(target.props) + 1;
        ctx.page.setProp(target.slug, "count", String(next));
        ctx.ui.notify(`${target.title}: ${next}`);
      });
      ctx.commands.register("log-today", async () => {
        const cards = (await ctx.page.list()).filter(isDemoCard);
        const total = cards.reduce((n, p) => n + countOf(p.props), 0);
        ctx.page.appendTree(ctx.page.today(), [
          { text: `Demo cards: ${cards.length}, bumped ${total} times` }
        ]);
      });
      ctx.views.register(
        PAGE_TYPE,
        (page) => prop(page.props, "view")?.trim().toLowerCase() === "text" ? textView(page) : richView(page)
      );
      ctx.capture.onReadLater(async (ev) => {
        const seen = (await ctx.page.list()).some((p) => prop(p.props, "capture-id") === ev.captureId);
        if (seen) return;
        readLaterPage(ctx, ev);
      });
    }
  });
})();

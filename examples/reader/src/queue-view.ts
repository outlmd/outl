/**
 * The rich reading-queue document: three tabs, one list each, a thin progress
 * bar for what is being read, large touch targets and keyboard navigation.
 *
 * Everything user-controlled (titles, sites, slugs) is HTML-escaped and
 * reaches the script only through `data-*` attributes. The script itself is a
 * constant: no text is ever interpolated into it.
 */

import type { Groups, QueueItem } from "./queue";
import type { Prefs } from "./prefs";
import { escapeHtml, minutesFor } from "./props";
import type { ReadingState } from "./props";
import { themeCss } from "./style";

const TABS: readonly ReadingState[] = ["unread", "reading", "done"];
const LABEL: Record<ReadingState, string> = {
  unread: "Unread",
  reading: "Reading",
  done: "Done",
};

interface Action {
  label: string;
  command: string;
  state?: ReadingState;
}

const ACTIONS: Record<ReadingState, Action[]> = {
  unread: [
    { label: "Start", command: "set-reading", state: "reading" },
    { label: "Done", command: "done" },
  ],
  reading: [
    { label: "Done", command: "done" },
    { label: "Unread", command: "set-reading", state: "unread" },
  ],
  done: [
    { label: "Read again", command: "set-reading", state: "reading" },
    { label: "Unread", command: "set-reading", state: "unread" },
  ],
};

/** `site · 12 min · 40% · 3 highlights`: only the parts that are known. */
export function metaOf(it: QueueItem): string {
  const parts: string[] = [];
  if (it.site) parts.push(it.site);
  if (it.words > 0) parts.push(`${minutesFor(it.words)} min`);
  if (it.state === "reading" && it.progress > 0) parts.push(`${it.progress}%`);
  if (it.state === "done" && it.highlights !== undefined) {
    parts.push(
      it.highlights === 1 ? "1 highlight" : `${it.highlights} highlights`,
    );
  }
  return parts.join(" · ");
}

function button(a: Action): string {
  const state = a.state ? ` data-state="${a.state}"` : "";
  return `<button type="button" data-command="${a.command}"${state}>${escapeHtml(a.label)}</button>`;
}

function itemHtml(it: QueueItem): string {
  const meta = metaOf(it);
  const bar =
    it.state === "reading"
      ? `<progress max="100" value="${it.progress}" aria-label="Progress"></progress>`
      : "";
  return `<li class="item" tabindex="-1" data-slug="${escapeHtml(it.slug)}" data-state="${it.state}">
<div class="title">${escapeHtml(it.title)}</div>
${meta ? `<div class="meta">${escapeHtml(meta)}</div>` : ""}${bar}
<code class="ref">[[${escapeHtml(it.slug)}]]</code>
<div class="actions">${ACTIONS[it.state].map(button).join("")}</div>
</li>`;
}

const EMPTY: Record<ReadingState, string> = {
  unread:
    "Nothing waiting. Save an article with <code>outl capture --read &lt;url&gt;</code> or the share sheet.",
  reading: "Nothing in progress. Start one from Unread.",
  done: "Nothing finished yet.",
};

function panelHtml(
  tab: ReadingState,
  items: QueueItem[],
  selected: ReadingState,
): string {
  const body =
    items.length > 0
      ? `<ul>${items.map(itemHtml).join("")}</ul>`
      : `<p class="empty">${EMPTY[tab]}</p>`;
  return `<section data-panel="${tab}" role="tabpanel"${tab === selected ? "" : " hidden"}>${body}</section>`;
}

const CSS = `
[hidden] { display: none !important; }
body { margin: 0; padding: 1rem 1rem 3rem; font-family: system-ui, sans-serif; background: var(--bg, Canvas); color: var(--fg, CanvasText); }
main { max-width: 44rem; margin: 0 auto; }
h1 { font-size: 1.25rem; margin: 0 0 .75rem; }
nav { display: flex; gap: .5rem; margin-bottom: 1rem; }
nav button { flex: 1; }
button { font: inherit; min-height: 44px; min-width: 44px; padding: .4rem .9rem; border: 1px solid var(--rule, GrayText); border-radius: .5rem; background: transparent; color: inherit; cursor: pointer; }
button[aria-selected="true"] { border-color: var(--accent, Highlight); font-weight: 600; }
.n { opacity: .7; margin-left: .35rem; }
ul { list-style: none; margin: 0; padding: 0; }
.item { padding: .75rem .25rem; border-bottom: 1px solid var(--rule, GrayText); outline: none; }
.item.focused { box-shadow: -3px 0 0 var(--accent, Highlight); padding-left: .6rem; }
.title { font-weight: 600; overflow-wrap: anywhere; }
.meta, .ref, .note, .empty { color: var(--muted, GrayText); font-size: .875rem; }
.ref { display: block; margin-top: .15rem; overflow-wrap: anywhere; }
progress { display: block; width: 100%; height: 4px; margin: .4rem 0; accent-color: var(--accent, Highlight); }
.actions { display: flex; flex-wrap: wrap; gap: .5rem; margin-top: .5rem; }
.note { margin-top: 1.5rem; }
`;

/** Constant on purpose: data reaches it through `data-*` attributes only. */
const SCRIPT = `
(function () {
  var TABS = ["unread", "reading", "done"];
  var body = document.body;
  var cur = TABS.indexOf(body.dataset.tab) >= 0 ? body.dataset.tab : "reading";
  var at = 0;
  function each(sel, fn) { Array.prototype.forEach.call(document.querySelectorAll(sel), fn); }
  function items() { return Array.prototype.slice.call(document.querySelectorAll("[data-panel]:not([hidden]) .item")); }
  function mark(move) {
    var xs = items();
    if (at >= xs.length) at = Math.max(0, xs.length - 1);
    xs.forEach(function (x, i) { x.classList.toggle("focused", i === at); });
    if (move && xs[at]) xs[at].focus();
  }
  function show(tab) {
    cur = tab; at = 0; body.dataset.tab = tab;
    each("[data-tabbtn]", function (b) { b.setAttribute("aria-selected", b.dataset.tabbtn === tab ? "true" : "false"); });
    each("[data-panel]", function (p) { p.hidden = p.dataset.panel !== tab; });
    mark(false);
  }
  function send(item, command, state) {
    var args = { page: item.dataset.slug, tab: cur };
    if (state) args.state = state;
    parent.postMessage({ type: "outl:command", command: command, args: args }, "*");
  }
  document.addEventListener("click", function (e) {
    var b = e.target && e.target.closest ? e.target.closest("button") : null;
    if (!b) return;
    if (b.dataset.tabbtn) { show(b.dataset.tabbtn); return; }
    var item = b.closest(".item");
    if (item && b.dataset.command) send(item, b.dataset.command, b.dataset.state);
  });
  var KEYS = { r: ["set-reading", "reading"], u: ["set-reading", "unread"], d: ["done", ""] };
  document.addEventListener("keydown", function (e) {
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    var k = e.key, xs = items();
    if (k === "j" || k === "ArrowDown") { at = Math.min(at + 1, xs.length - 1); mark(true); }
    else if (k === "k" || k === "ArrowUp") { at = Math.max(at - 1, 0); mark(true); }
    else if (k === "ArrowLeft" || k === "ArrowRight") { show(TABS[(TABS.indexOf(cur) + (k === "ArrowRight" ? 1 : 2)) % 3]); }
    else if (KEYS[k] && xs[at]) {
      var target = KEYS[k][1] || "done";
      if (xs[at].dataset.state !== target) send(xs[at], KEYS[k][0], KEYS[k][1]);
    } else return;
    e.preventDefault();
  });
  show(cur);
})();
`;

export function richQueue(
  groups: Groups,
  prefs: Prefs,
  selected: ReadingState,
): string {
  const tabs = TABS.map(
    (t) =>
      `<button type="button" role="tab" data-tabbtn="${t}" aria-selected="${t === selected}">${LABEL[t]}<span class="n">${groups[t].length}</span></button>`,
  ).join("");
  const panels = TABS.map((t) => panelHtml(t, groups[t], selected)).join("");
  return `<!doctype html>
<html>
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<style>${themeCss(prefs)}${CSS}</style>
</head>
<body data-tab="${selected}">
<main>
<h1>Reading queue</h1>
<nav role="tablist">${tabs}</nav>
${panels}
<p class="note">To open an article, find it in the sidebar or search for the name in brackets.</p>
</main>
<script>${SCRIPT}</script>
</body>
</html>`;
}

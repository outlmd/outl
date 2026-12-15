/**
 * Reader styles. Inside a sandboxed frame the app's tokens do not exist, so
 * the views carry their own small palette: a warm neutral light, a soft dark
 * and a sepia, as CSS variables. Nothing here is a brand colour, and the
 * accent is only used for focus and for the progress line.
 *
 * `themeCss` is generic (variables and `html, body`) and is shared by every
 * Reader view. A view puts `data-theme="<theme>"` on `<html>`; without it the
 * pref the page was rendered with applies. `articleCss` is the article view's
 * own chrome.
 */

import type { Prefs, Theme } from "./prefs";

type Palette = Record<
  "bg" | "fg" | "muted" | "rule" | "accent" | "mark" | "surface",
  string
>;

const PALETTES: Record<Exclude<Theme, "auto">, Palette> = {
  light: {
    bg: "#fcfbf8",
    fg: "#26231e",
    muted: "#7b766b",
    rule: "#e7e3d9",
    accent: "#496a96",
    mark: "rgba(238,196,60,.38)",
    surface: "#ffffff",
  },
  dark: {
    bg: "#151416",
    fg: "#dedad2",
    muted: "#8f8a80",
    rule: "#2b2927",
    accent: "#8fb0d9",
    mark: "rgba(240,200,80,.26)",
    surface: "#1e1c1f",
  },
  sepia: {
    bg: "#f4ecd8",
    fg: "#41331f",
    muted: "#8a7a60",
    rule: "#dfd2b4",
    accent: "#7a5a2b",
    mark: "rgba(206,150,40,.34)",
    surface: "#faf4e4",
  },
};

function vars(name: Exclude<Theme, "auto">): string {
  const p = PALETTES[name];
  const scheme = name === "dark" ? "dark" : "light";
  const body = (Object.keys(p) as (keyof Palette)[])
    .map((k) => `--${k}:${p[k]}`)
    .join(";");
  return `${body};color-scheme:${scheme}`;
}

/** CSS variables for the three themes plus the page base. Size and width come from `prefs`. */
export function themeCss(prefs: Prefs): string {
  const first = prefs.theme === "auto" ? "light" : prefs.theme;
  const auto =
    prefs.theme === "auto"
      ? ':root:not([data-theme]),:root[data-theme="auto"]'
      : ':root[data-theme="auto"]';
  return [
    `:root{--size:${prefs.size}px;--width:${prefs.width}ch;${vars(first)}}`,
    `:root[data-theme="light"],:root[data-theme="auto"]{${vars("light")}}`,
    `:root[data-theme="dark"]{${vars("dark")}}`,
    `:root[data-theme="sepia"]{${vars("sepia")}}`,
    `@media (prefers-color-scheme:dark){${auto}{${vars("dark")}}}`,
    "*{box-sizing:border-box}",
    "html,body{margin:0;background:var(--bg);color:var(--fg)}",
    'body{font:var(--size)/1.65 Charter,"Iowan Old Style","Palatino Linotype",Georgia,serif;-webkit-text-size-adjust:100%;text-rendering:optimizeLegibility}',
    "@media (prefers-reduced-motion:reduce){*{transition:none!important;animation:none!important;scroll-behavior:auto!important}}",
  ].join("\n");
}

const UI = 'system-ui,-apple-system,"Segoe UI",Roboto,sans-serif';

/** The article document: column, header, chrome, highlights, toolbar and sheets. */
export function articleCss(): string {
  return `
button{font:500 14px/1 ${UI};color:var(--fg);background:transparent;border:1px solid var(--rule);border-radius:8px;min-height:44px;min-width:44px;padding:0 14px;cursor:pointer}
button:hover{background:var(--rule)}
button:focus-visible,input:focus-visible{outline:2px solid var(--accent);outline-offset:1px}
button[aria-pressed="true"]{border-color:var(--accent);color:var(--accent)}
[hidden]{display:none!important}
/* Bar 3px + top row 44px = 47px; the padding keeps scrolled-to blocks below it. */
html{scroll-padding-top:56px}
#bar{position:fixed;inset:0 0 auto 0;height:3px;background:var(--rule);z-index:5}
#fill{display:block;height:100%;width:0;background:var(--accent);transition:width .2s}
#top{position:fixed;inset:3px 0 auto 0;height:44px;display:flex;align-items:center;gap:8px;padding:0 max(8px,env(safe-area-inset-left));font:13px/1 ${UI};color:var(--muted);background:var(--bg);box-shadow:0 1px 0 var(--rule);z-index:4}
#top .sp{flex:1}
#top button{border-color:transparent;color:var(--muted)}
.chip{padding:4px 9px;border:1px solid var(--rule);border-radius:99px;font-size:12px}
#col{max-width:var(--width);margin:0 auto;padding:76px 20px 30vh}
header{margin-bottom:2.2em}
h1.title{font-size:1.7em;line-height:1.2;margin:0 0 .4em;letter-spacing:-.01em}
.meta{font:14px/1.5 ${UI};color:var(--muted);margin:0 0 1em}
.note{font:15px/1.6 ${UI};color:var(--muted);border:1px solid var(--rule);border-radius:10px;padding:14px 16px}
#art [data-i]{margin:0 0 1em}
#art h1,#art h2,#art h3,#art h4,#art h5,#art h6{line-height:1.25;margin:1.6em 0 .5em}
#art h1{font-size:1.5em}#art h2{font-size:1.3em}#art h3,#art h4,#art h5,#art h6{font-size:1.12em}
#art ul,#art ol{padding:0;margin:0 0 1em;list-style-position:outside}
#art li{margin:0 0 .35em;margin-left:calc(1.4em + var(--d,0)*1.4em)}
#art li.u{list-style:disc}#art li.o{list-style:decimal}
#art blockquote{margin:0 0 1em;padding-left:1em;border-left:3px solid var(--rule);color:var(--muted)}
#art pre{font:.82em/1.5 ui-monospace,Menlo,Consolas,monospace;overflow-x:auto;padding:12px 14px;background:var(--surface);border:1px solid var(--rule);border-radius:8px;white-space:pre}
#art code{font:.88em ui-monospace,Menlo,Consolas,monospace;background:var(--surface);padding:.1em .3em;border-radius:4px}
#art pre code{background:none;padding:0;font-size:1em}
#art hr{border:0;border-top:1px solid var(--rule);margin:2em 0}
#art p.row{font:.9em/1.5 ${UI};margin-bottom:.3em}
#art .link{border-bottom:1px solid var(--rule)}
#art figure.img{border:1px dashed var(--rule);border-radius:8px;padding:14px;color:var(--muted);font:14px/1.5 ${UI}}
#art .img::before{content:"\\25A3  "}
#art [data-i].cur{box-shadow:-3px 0 0 -1px var(--accent)}
mark{background:var(--mark);color:inherit;border-radius:3px;padding:.05em 0;cursor:pointer;-webkit-box-decoration-break:clone;box-decoration-break:clone}
.end{margin-top:3em;text-align:center}
#tools{position:fixed;z-index:6;display:flex;flex-direction:column;gap:6px;max-width:min(92vw,420px);padding:6px;background:var(--surface);border:1px solid var(--rule);border-radius:12px;box-shadow:0 6px 24px rgba(0,0,0,.18);font-family:${UI}}
#tools .btns,#tools .nf{display:flex;gap:6px}
#notes p{margin:0;padding:6px 8px;font:14px/1.5 ${UI};border-bottom:1px solid var(--rule)}
#ni{flex:1;min-width:0;min-height:44px;font:16px ${UI};color:var(--fg);background:var(--bg);border:1px solid var(--rule);border-radius:8px;padding:0 10px}
#sheet,#keys{position:fixed;z-index:7;top:52px;right:8px;width:min(92vw,320px);padding:14px;background:var(--surface);border:1px solid var(--rule);border-radius:12px;box-shadow:0 6px 24px rgba(0,0,0,.18);font:14px/1.5 ${UI}}
#sheet .grp{display:flex;align-items:center;gap:6px;margin:0 0 10px}
#sheet .grp span{flex:1;color:var(--muted)}
#keys dl{display:grid;grid-template-columns:auto 1fr;gap:4px 14px;margin:0}
#keys dt{font-family:ui-monospace,Menlo,monospace;color:var(--muted)}#keys dd{margin:0}
#msg{position:fixed;z-index:8;left:50%;bottom:24px;transform:translateX(-50%);padding:10px 16px;font:14px/1.4 ${UI};background:var(--fg);color:var(--bg);border-radius:99px;max-width:90vw}
@media (max-width:640px){#tools{left:8px!important;right:8px;top:auto!important;bottom:8px;max-width:none}#tools .btns button{flex:1}#col{padding-top:70px}}
@media print{#bar,#top,#tools,#sheet,#keys,#msg{display:none!important}}
`;
}

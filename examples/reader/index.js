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

  // src/at.ts
  var MAX = 1e6;
  function parseAt(raw) {
    if (typeof raw !== "string") return null;
    const m = /^(\d{1,7})(?::(\d{1,7})-(\d{1,7}))?$/.exec(raw.trim());
    if (!m) return null;
    const para = Number(m[1]);
    if (para > MAX) return null;
    if (m[2] === void 0) return { para };
    const start = Number(m[2]);
    const end = Number(m[3]);
    if (start >= end || end > MAX) return null;
    return { para, start, end };
  }
  function formatAt(at) {
    return at.start === void 0 || at.end === void 0 ? String(at.para) : `${at.para}:${at.start}-${at.end}`;
  }

  // src/article-frame.ts
  var FRAME_JS = String.raw`(() => {
  const $ = (id) => document.getElementById(id);
  const root = document.documentElement;
  let data = {};
  try { data = JSON.parse($("d").textContent || "{}"); } catch (e) { data = {}; }
  const page = String(data.page || "");
  const art = $("art");
  const paras = art ? Array.prototype.slice.call(art.querySelectorAll("[data-i]")) : [];
  const hls = Array.isArray(data.hl) ? data.hl : [];
  const prefs = Object.assign({ theme: "auto", size: 19, width: 66 }, data.prefs || {});
  const lim = data.limits || { size: [14, 30], width: [44, 90] };
  const state = String(data.state || "unread");
  const words = Number(data.words) || 0;
  let posted = Number(data.progress) || 0;
  let lastStep = Math.floor(posted / 10);
  let lastPost = 0, timer = 0, prefTimer = 0, selTimer = 0, toastTimer = 0, raf = 0;
  let cur = -1, tgt = null, noting = false, pn = null, sent = [];
  // The longest quote the host keeps (MAX_TEXT in args.ts); a longer one is refused.
  const QUOTE_MAX = 2000;

  // ---- bridge ------------------------------------------------------------
  function saveView() {
    try { window.name = JSON.stringify({ s: page, y: Math.round(window.scrollY), c: cur, t: Date.now(), pn: pn }); } catch (e) {}
  }
  // At most 10 messages a second: the host drops anything past 20.
  function send(command, args) {
    const now = Date.now();
    sent = sent.filter((t) => now - t < 1000);
    if (sent.length >= 10) return false;
    let size = 0;
    try { size = new TextEncoder().encode(JSON.stringify(args)).length; } catch (e) { size = JSON.stringify(args).length * 3; }
    if (size > 15000) { toast("That is too long to send."); return false; }
    sent.push(now);
    saveView();
    try { parent.postMessage({ type: "outl:command", command: command, args: args }, "*"); } catch (e) { return false; }
    return true;
  }
  function toast(text) {
    const m = $("msg");
    m.textContent = text;
    m.hidden = false;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => { m.hidden = true; }, 2600);
  }

  // ---- progress ----------------------------------------------------------
  function maxScroll() { return Math.max(0, root.scrollHeight - window.innerHeight); }
  function progressNow() {
    const m = maxScroll();
    return m < 8 ? posted : Math.max(0, Math.min(100, Math.round(window.scrollY / m * 100)));
  }
  function leftLabel(p) {
    if (p >= 100 || state === "done") return "Finished";
    const m = Math.round(words * (100 - p) / 100 / 230);
    return m < 1 ? "Under 1 min left" : m + " min left";
  }
  function paintProgress(p) {
    $("fill").style.width = p + "%";
    $("bar").setAttribute("aria-valuenow", String(p));
    if (words > 0) $("left").textContent = leftLabel(p);
  }
  function busy() {
    const s = window.getSelection();
    return noting || prefTimer !== 0 || (s !== null && !s.isCollapsed);
  }
  function postProgress(p, final) {
    lastStep = Math.floor(p / 10);
    lastPost = Date.now();
    posted = p;
    const a = { page: page, value: p };
    if (final) a.final = true;
    send("progress", a);
  }
  function retry(ms) {
    if (timer) return;
    timer = setTimeout(() => { timer = 0; maybePost(progressNow()); }, ms);
  }
  // Only on a new 10-point step, at most once a second, never while the
  // reader is selecting, typing a note or changing a preference: the reply
  // reloads the frame.
  function maybePost(p) {
    if (state === "done" || p === posted || Math.floor(p / 10) === lastStep) return;
    const wait = 1000 - (Date.now() - lastPost);
    if (busy()) retry(1500);
    else if (wait > 0) retry(wait);
    else postProgress(p, false);
  }
  function flush() {
    saveView();
    if (prefTimer) { clearTimeout(prefTimer); sendPrefs(); }
    if (state === "done") return;
    const p = progressNow();
    if (p !== posted) postProgress(p, true);
  }

  // ---- paragraphs and selection ------------------------------------------
  function paraOf(node) {
    const n = node && node.nodeType === 3 ? node.parentNode : node;
    return n && n.closest ? n.closest("[data-i]") : null;
  }
  function offsetIn(p, node, off) {
    const r = document.createRange();
    r.selectNodeContents(p);
    r.setEnd(node, off);
    return r.toString().length;
  }
  function rectOf(r) { return { top: r.top, bottom: r.bottom, left: r.left, width: r.width, y0: window.scrollY }; }
  function atOf(t) { return t.start === undefined ? String(t.para) : t.para + ":" + t.start + "-" + t.end; }
  function hlByAt(at) { return hls.find((h) => h.at === at) || null; }
  function hlById(id) { return hls.find((h) => h.id === id) || null; }
  function paraTarget(p) {
    const text = (p.textContent || "").replace(/\s+/g, " ").trim().slice(0, QUOTE_MAX);
    return { para: Number(p.getAttribute("data-i")), quote: text, el: p, rect: rectOf(p.getBoundingClientRect()) };
  }
  function selTarget() {
    const s = window.getSelection();
    if (!s || s.isCollapsed || !s.rangeCount) return null;
    const r = s.getRangeAt(0);
    const a = paraOf(r.startContainer), b = paraOf(r.endContainer);
    if (!a || !art.contains(a)) return null;
    const text = a.textContent || "";
    let start = offsetIn(a, r.startContainer, r.startOffset);
    let end = b === a ? offsetIn(a, r.endContainer, r.endOffset) : text.length;
    while (start < end && /\s/.test(text[start])) start++;
    while (end > start && /\s/.test(text[end - 1])) end--;
    end = Math.min(end, start + 4000);
    if (end <= start) return null;
    return { para: Number(a.getAttribute("data-i")), start: start, end: end, el: a,
      quote: text.slice(start, end).replace(/\s+/g, " ").slice(0, QUOTE_MAX), rect: rectOf(r.getBoundingClientRect()) };
  }
  function setCur(i) {
    if (cur >= 0 && paras[cur]) paras[cur].classList.remove("cur");
    cur = i;
    if (i >= 0 && paras[i]) paras[i].classList.add("cur");
  }
  function firstVisible() {
    for (let i = 0; i < paras.length; i++) if (paras[i].getBoundingClientRect().bottom > 70) return i;
    return Math.max(0, paras.length - 1);
  }
  function move(d) {
    if (paras.length === 0) return;
    setCur(cur < 0 ? firstVisible() : Math.max(0, Math.min(paras.length - 1, cur + d)));
    hide();
    const r = paras[cur].getBoundingClientRect();
    if (r.top < 70 || r.bottom > window.innerHeight - 40) paras[cur].scrollIntoView({ block: "center" });
  }

  // ---- toolbar -----------------------------------------------------------
  function place() {
    if (!tgt) return;
    const el = $("tools"), r = tgt.rect, dy = r.y0 - window.scrollY;
    const w = el.offsetWidth, h = el.offsetHeight;
    let top = r.top + dy - h - 8;
    if (top < 54) top = Math.min(r.bottom + dy + 8, window.innerHeight - h - 8);
    el.style.top = Math.max(54, top) + "px";
    el.style.left = Math.min(Math.max(8, r.left + r.width / 2 - w / 2), Math.max(8, window.innerWidth - w - 8)) + "px";
  }
  function show(t, m) {
    tgt = t;
    noting = false;
    const h = m === "hl" ? hlById(t.hl) : null;
    const box = $("notes");
    box.textContent = "";
    ((h && h.notes) || []).forEach((n) => {
      const d = document.createElement("p");
      d.textContent = String(n);
      box.appendChild(d);
    });
    box.hidden = box.childNodes.length === 0;
    $("hl").hidden = m === "hl";
    $("rm").hidden = m !== "hl";
    $("nf").hidden = true;
    $("tools").hidden = false;
    place();
  }
  function hide() {
    $("tools").hidden = true;
    $("ni").blur();
    tgt = null;
    noting = false;
  }
  function closeSheets() { $("sheet").hidden = true; $("keys").hidden = true; }
  function doHighlight() {
    const t = tgt;
    if (!t) return;
    hide();
    if (hlByAt(atOf(t))) toast("Already highlighted.");
    else send("highlight", { page: page, quote: t.quote, at: atOf(t) });
  }
  function startNote() {
    if (!tgt) return;
    noting = true;
    $("nf").hidden = false;
    $("ni").value = "";
    $("ni").focus();
    place();
  }
  // A note belongs to a highlight block, which only exists after the host
  // applies the first command. So a note on a new passage posts the highlight
  // and keeps the text in pn; the reloaded frame finds the highlight by its
  // "at" and posts the note.
  function submitNote() {
    const text = $("ni").value.replace(/\s+/g, " ").trim().slice(0, 1000);
    const t = tgt;
    if (!text || !t) return;
    const ex = t.hl ? hlById(t.hl) : hlByAt(atOf(t));
    hide();
    if (ex) { send("note", { page: page, highlight: ex.id, text: text }); return; }
    pn = { at: atOf(t), text: text, t: Date.now() };
    if (!send("highlight", { page: page, quote: t.quote, at: atOf(t) })) pn = null;
  }
  function currentTarget() { return selTarget() || (cur >= 0 ? paraTarget(paras[cur]) : null); }
  function withTarget(fn) {
    const t = currentTarget();
    if (!t) { toast("Select a passage, or press j to pick a paragraph."); return; }
    const ex = hlByAt(atOf(t));
    if (ex) t.hl = ex.id;
    show(t, "new");
    fn();
  }

  // ---- preferences -------------------------------------------------------
  function applyPrefs() {
    root.setAttribute("data-theme", prefs.theme);
    root.className = "theme-" + prefs.theme;
    root.style.setProperty("--size", prefs.size + "px");
    root.style.setProperty("--width", prefs.width + "ch");
    document.querySelectorAll("[data-pref^='theme:']").forEach((b) => {
      b.setAttribute("aria-pressed", String(b.getAttribute("data-pref") === "theme:" + prefs.theme));
    });
  }
  function sendPrefs() {
    prefTimer = 0;
    send("prefs", { theme: prefs.theme, size: prefs.size, width: prefs.width });
  }
  function change(key, value) {
    const m = maxScroll(), f = m > 0 ? window.scrollY / m : 0;
    if (key === "theme") prefs.theme = value;
    else prefs[key] = Math.max(lim[key][0], Math.min(lim[key][1], prefs[key] + value));
    applyPrefs();
    const m2 = maxScroll();
    if (m2 > 0) window.scrollTo(0, f * m2);
    clearTimeout(prefTimer);
    prefTimer = setTimeout(sendPrefs, 400);
  }

  // ---- events ------------------------------------------------------------
  function act(name, b) {
    if (name === "highlight") doHighlight();
    else if (name === "note") startNote();
    else if (name === "add") submitNote();
    else if (name === "remove" && tgt && tgt.hl) { const id = tgt.hl; hide(); send("remove-highlight", { page: page, highlight: id }); }
    else if (name === "done") { if (state === "done") toast("Already marked done."); else send("done", { page: page }); }
    else if (name === "unread") { if (state === "unread") toast("Already unread."); else send("set-reading", { page: page, state: "unread" }); }
    else if (name === "aa") { const s = $("sheet"); $("keys").hidden = true; s.hidden = !s.hidden; }
    else if (name === "help") { const k = $("keys"); $("sheet").hidden = true; k.hidden = !k.hidden; }
    else if (name === "pref") {
      const parts = String(b.getAttribute("data-pref")).split(":");
      change(parts[0], parts[0] === "theme" ? parts[1] : Number(parts[1]));
    }
  }
  document.addEventListener("click", (e) => {
    const el = e.target && e.target.closest ? e.target : null;
    if (!el) return;
    const b = el.closest("button");
    if (b) { act(b.getAttribute("data-act") || "pref", b); return; }
    if (el.closest("#tools,#sheet,#keys,#top")) return;
    closeSheets();
    const s = window.getSelection();
    if (s && !s.isCollapsed) return;
    const m = el.closest("mark[data-h]");
    const p = el.closest("#art [data-i]");
    if (m && p) {
      setCur(paras.indexOf(p));
      const t = paraTarget(p);
      t.hl = m.getAttribute("data-h");
      t.rect = rectOf(m.getBoundingClientRect());
      show(t, "hl");
    } else if (p) {
      if (tgt && tgt.el === p && tgt.start === undefined) { hide(); return; }
      setCur(paras.indexOf(p));
      show(paraTarget(p), "new");
    } else hide();
  });
  // Keep the selection alive while a toolbar button is pressed.
  document.addEventListener("mousedown", (e) => {
    if (e.target && e.target.closest && e.target.closest("#tools button")) e.preventDefault();
  });
  document.addEventListener("selectionchange", () => {
    if (noting) return;
    clearTimeout(selTimer);
    selTimer = setTimeout(() => {
      const t = selTarget();
      if (t) {
        const ex = hlByAt(atOf(t));
        if (ex) t.hl = ex.id;
        show(t, ex ? "hl" : "new");
      } else if (tgt && tgt.start !== undefined) hide();
    }, 250);
  });
  document.addEventListener("keydown", (e) => {
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    const k = e.key;
    if (k === "Escape") { hide(); closeSheets(); return; }
    const tag = e.target && e.target.tagName;
    if (tag === "INPUT" || tag === "TEXTAREA") {
      if (k === "Enter") { e.preventDefault(); submitNote(); }
      return;
    }
    const keys = { j: () => move(1), ArrowDown: () => move(1), k: () => move(-1), ArrowUp: () => move(-1),
      h: () => withTarget(doHighlight), n: () => withTarget(startNote),
      d: () => act("done"), u: () => act("unread"),
      "+": () => change("size", 1), "=": () => change("size", 1), "-": () => change("size", -1),
      "?": () => act("help") };
    if (Object.prototype.hasOwnProperty.call(keys, k)) { e.preventDefault(); keys[k](); }
  });
  window.addEventListener("scroll", () => {
    if (raf) return;
    raf = requestAnimationFrame(() => {
      raf = 0;
      const p = progressNow();
      paintProgress(p);
      maybePost(p);
      if (!$("tools").hidden && !noting) place();
    });
  }, { passive: true });
  window.addEventListener("pagehide", flush);
  document.addEventListener("visibilitychange", () => { if (document.visibilityState === "hidden") flush(); });

  // ---- start -------------------------------------------------------------
  applyPrefs();
  let saved = null;
  try { saved = JSON.parse(window.name); } catch (e) { saved = null; }
  if (saved && saved.s === page && Date.now() - Number(saved.t) < 30000) {
    window.scrollTo(0, Number(saved.y) || 0);
    if (Number.isInteger(saved.c) && saved.c >= 0 && saved.c < paras.length) setCur(saved.c);
    if (saved.pn && Date.now() - Number(saved.pn.t) < 30000) pn = saved.pn;
  } else if (state !== "done" && posted > 0 && posted < 100) {
    window.scrollTo(0, posted / 100 * maxScroll());
  }
  paintProgress(progressNow());
  if (pn) {
    const h = hlByAt(String(pn.at));
    if (h) { const text = String(pn.text); pn = null; send("note", { page: page, highlight: h.id, text: text }); }
  }
})();`;

  // src/literal.ts
  var TAG = /^#[\p{L}\p{N}_/-]+/u;
  var HANDLE_TAIL_LEN = 6;
  var HANDLE = new RegExp(`^blk-[a-z0-9]{${HANDLE_TAIL_LEN},}$`);
  var URL_OPENERS = `(["'`;
  function schemeLen(s) {
    const m = /^[A-Za-z][A-Za-z0-9+.-]*:\/\//.exec(s);
    return m ? m[0].length : 0;
  }
  function refAt(s) {
    if (s.startsWith("[[")) {
      const close = s.indexOf("]]", 2);
      const name = close < 0 ? "" : s.slice(2, close);
      return name !== "" && !name.includes("\n") ? s.slice(0, close + 2) : null;
    }
    if (s.startsWith("((")) {
      const close = s.indexOf("))", 2);
      return close >= 0 && HANDLE.test(s.slice(2, close)) ? s.slice(0, close + 2) : null;
    }
    return null;
  }
  function urlEnd(text2, i) {
    let j = i + schemeLen(text2.slice(i));
    while (j < text2.length && !/[\s<>`]/.test(text2[j])) j++;
    return j;
  }
  function literal(text2) {
    const out = [];
    let unpaired = [];
    const wrap2 = (token) => {
      for (const k of unpaired) out[k] = "'";
      unpaired = [];
      out.push(`\`${token.replace(/`/g, "'")}\``);
    };
    let i = 0;
    while (i < text2.length) {
      const c = text2[i];
      const rest = text2.slice(i);
      const prev = i === 0 ? "" : text2[i - 1];
      if (c === "`") {
        const j = text2.indexOf("`", i + 1);
        if (j > i + 1 && !text2.slice(i, j).includes("\n")) {
          out.push(text2.slice(i, j + 1));
          i = j + 1;
        } else {
          unpaired.push(out.length);
          out.push(c);
          i++;
        }
        continue;
      }
      const startsUrl = schemeLen(rest) > 0 && (prev === "" || /\s/.test(prev) || URL_OPENERS.includes(prev));
      if (startsUrl) {
        const j = urlEnd(text2, i);
        out.push(text2.slice(i, j));
        i = j;
        continue;
      }
      if (c === "<" && schemeLen(rest.slice(1)) > 0) {
        const m = /^<([^>\s<]+)>/.exec(rest);
        if (m) {
          out.push(m[0]);
          i += m[0].length;
          continue;
        }
      }
      const bang = c === "!" ? 1 : 0;
      const token = refAt(text2.slice(i + bang));
      if (token !== null) {
        wrap2(text2.slice(i, i + bang + token.length));
        i += bang + token.length;
        continue;
      }
      if (c === "#") {
        const m = TAG.exec(rest);
        if (m) {
          wrap2(m[0]);
          i += m[0].length;
          continue;
        }
      }
      out.push(c);
      i++;
    }
    return out.join("");
  }
  var WRAPPED = new RegExp(
    "`(!?\\[\\[[^`\\n]+?\\]\\]|!?\\(\\(blk-[a-z0-9]+\\)\\)|#[\\p{L}\\p{N}_/-]+)`",
    "gu"
  );
  function readable(text2) {
    return text2.replace(WRAPPED, "$1");
  }

  // src/props.ts
  var ARTICLE = "article";
  var QUEUE_TYPE = "reading-queue";
  var QUEUE_SLUG = "reading-queue";
  var K = {
    type: "type",
    reading: "reading",
    url: "url",
    title: "title",
    author: "author",
    site: "site",
    saved: "saved",
    asset: "asset",
    captureId: "capture-id",
    progress: "progress",
    error: "error",
    at: "at"
  };
  var STATES = ["unread", "reading", "done"];
  function isReadingState(v) {
    return typeof v === "string" && STATES.includes(v);
  }
  function prop(props, key) {
    if (!props) return void 0;
    const wanted = key.toLowerCase();
    for (const k of Object.keys(props)) {
      if (k.toLowerCase() === wanted) return props[k];
    }
    return void 0;
  }
  function typeOf(props) {
    return (prop(props, K.type) ?? "").trim().toLowerCase();
  }
  function isArticle(p) {
    return typeOf(p.props) === ARTICLE;
  }
  function stateOf(props) {
    const v = (prop(props, K.reading) ?? "").trim().toLowerCase();
    return isReadingState(v) ? v : "unread";
  }
  function progressOf(props) {
    const n = Number.parseInt(prop(props, K.progress) ?? "", 10);
    return Number.isFinite(n) ? Math.min(100, Math.max(0, n)) : 0;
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
  function escapeHtml(s) {
    return s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }
  function titleOf(p) {
    return oneLine(prop(p.props, K.title) ?? "") || p.title;
  }
  var WORDS_PER_MINUTE = 230;
  function minutesFor(words) {
    return Math.max(1, Math.round(words / WORDS_PER_MINUTE));
  }
  function isHighlight(b) {
    return b.text.startsWith("> ") && parseAt(prop(b.props, K.at)) !== null;
  }
  function quoteOf(b) {
    return b.text.replace(/^>\s?/, "").trim();
  }

  // src/paint.ts
  var OPEN = {
    em: "<em>",
    strong: "<strong>",
    del: "<del>",
    code: "<code>",
    link: '<span class="link">',
    img: '<span class="img">'
  };
  var CLOSE = {
    em: "</em>",
    strong: "</strong>",
    del: "</del>",
    code: "</code>",
    link: "</span>",
    img: "</span>"
  };
  function segsText(segs) {
    let s = "";
    for (const g of segs) s += g.text;
    return s;
  }
  function clampInt(v, fallback, max) {
    const n = typeof v === "number" && Number.isFinite(v) ? Math.trunc(v) : fallback;
    return Math.min(max, Math.max(0, n));
  }
  function spansFor(marks, total) {
    const ranges = [];
    for (const m of marks) {
      const s = clampInt(m.start, 0, total);
      const e = clampInt(m.end, total, total);
      if (s < e) ranges.push({ id: m.id, s, e });
    }
    const cuts = /* @__PURE__ */ new Set([0, total]);
    for (const r of ranges) {
      cuts.add(r.s);
      cuts.add(r.e);
    }
    const points = [...cuts].sort((x, y) => x - y);
    const spans = [];
    for (let i = 0; i + 1 < points.length; i++) {
      const a = points[i];
      const b = points[i + 1];
      const owner = ranges.find((r) => r.s <= a && r.e >= b);
      const id = owner ? owner.id : null;
      const prev = spans[spans.length - 1];
      if (prev && prev.id === id) prev.b = b;
      else spans.push({ a, b, id });
    }
    return spans;
  }
  function wrap(tags, inner) {
    let html = inner;
    for (let i = tags.length - 1; i >= 0; i--)
      html = OPEN[tags[i]] + html + CLOSE[tags[i]];
    return html;
  }
  function paintSegments(segs, marks = []) {
    const total = segsText(segs).length;
    const spans = marks.length > 0 ? spansFor(marks, total) : [];
    let html = "";
    let offset = 0;
    let si = 0;
    for (const seg of segs) {
      const end = offset + seg.text.length;
      if (seg.text === "") continue;
      if (spans.length === 0) {
        html += wrap(seg.tags, escapeHtml(seg.text));
      } else {
        let piece = "";
        while (si < spans.length && spans[si].b <= offset) si++;
        for (let k = si; k < spans.length && spans[k].a < end; k++) {
          const a = Math.max(spans[k].a, offset);
          const b = Math.min(spans[k].b, end);
          const text2 = escapeHtml(seg.text.slice(a - offset, b - offset));
          const id = spans[k].id;
          piece += id === null ? text2 : `<mark data-h="${escapeHtml(id)}">${text2}</mark>`;
        }
        html += wrap(seg.tags, piece);
      }
      offset = end;
    }
    return html;
  }

  // src/markdown.ts
  var MAX_INLINE = 5e3;
  var MAX_DEPTH = 4;
  var MAX_QUOTE_DEPTH = 3;
  var PUNCT = /[!-/:-@[-`{-~]/;
  var isSpace = (c) => c === void 0 || /\s/.test(c);
  var isWord = (c) => c !== void 0 && /[\p{L}\p{N}]/u.test(c);
  function closeBracket(s, open) {
    let depth = 0;
    for (let i = open; i < s.length; i++) {
      const c = s[i];
      if (c === "\\") i++;
      else if (c === "[") depth++;
      else if (c === "]" && --depth === 0) return i;
    }
    return -1;
  }
  function closeParen(s, open) {
    let depth = 0;
    for (let i = open; i < s.length; i++) {
      const c = s[i];
      if (c === "\\") i++;
      else if (c === "(") depth++;
      else if (c === ")" && --depth === 0) return i + 1;
      else if (c === "\n") return -1;
    }
    return -1;
  }
  function pushText(out, text2, tags) {
    if (text2 === "") return;
    const last = out[out.length - 1];
    if (last && last.tags.length === tags.length && last.tags.every((t, i) => t === tags[i])) {
      last.text += text2;
    } else {
      out.push({ text: text2, tags });
    }
  }
  function findCloser(s, from, d) {
    for (let i = s.indexOf(d, from); i !== -1; i = s.indexOf(d, i + 1)) {
      if (isSpace(s[i - 1])) continue;
      if (d[0] === "_" && isWord(s[i + d.length])) continue;
      if (d.length === 1 && (s[i + 1] === d || s[i - 1] === d)) continue;
      return i;
    }
    return -1;
  }
  function parseInline(s, tags, out, depth) {
    let buf = "";
    const flush = () => {
      pushText(out, buf, tags);
      buf = "";
    };
    let i = 0;
    while (i < s.length) {
      const c = s[i];
      if (c === "\\" && i + 1 < s.length && PUNCT.test(s[i + 1])) {
        buf += s[i + 1];
        i += 2;
        continue;
      }
      if (c === "`") {
        let n = 1;
        while (s[i + n] === "`") n++;
        const fence = "`".repeat(n);
        const end = s.indexOf(fence, i + n);
        if (end !== -1 && s[end + n] !== "`") {
          flush();
          pushText(out, s.slice(i + n, end).trim(), [...tags, "code"]);
          i = end + n;
          continue;
        }
        buf += fence;
        i += n;
        continue;
      }
      const isImg = c === "!" && s[i + 1] === "[";
      if ((c === "[" || isImg) && depth < MAX_DEPTH) {
        const open = isImg ? i + 1 : i;
        const close = closeBracket(s, open);
        if (close !== -1 && s[close + 1] === "(") {
          const after = closeParen(s, close + 1);
          if (after !== -1) {
            flush();
            const label = s.slice(open + 1, close);
            if (isImg) pushText(out, label.trim() || "image", [...tags, "img"]);
            else parseInline(label, [...tags, "link"], out, depth + 1);
            i = after;
            continue;
          }
        }
      }
      if ((c === "*" || c === "_" || c === "~") && depth < MAX_DEPTH) {
        const d = s.startsWith(c + c, i) ? c + c : c;
        const okOpen = !isSpace(s[i + d.length]) && (c !== "_" || !isWord(s[i - 1])) && (c !== "~" || d.length === 2);
        let close = okOpen ? findCloser(s, i + d.length + 1, d) : -1;
        if (close !== -1 && d.length === 2) while (s[close + 2] === c) close++;
        if (close !== -1) {
          flush();
          const tag = c === "~" ? "del" : d.length === 2 ? "strong" : "em";
          parseInline(
            s.slice(i + d.length, close),
            [...tags, tag],
            out,
            depth + 1
          );
          i = close + d.length;
          continue;
        }
        buf += d;
        i += d.length;
        continue;
      }
      buf += c;
      i++;
    }
    flush();
  }
  function inlineSegs(src) {
    const out = [];
    if (src.length > MAX_INLINE) pushText(out, src, []);
    else parseInline(src, [], out, 0);
    return out;
  }
  var FENCE = /^ {0,3}(`{3,}|~{3,})/;
  var HEADING = /^ {0,3}(#{1,6})[ \t]+(.*?)(?:[ \t]+#+)?[ \t]*$/;
  var HR = /^ {0,3}([-*_])(?:[ \t]*\1){2,}[ \t]*$/;
  var LIST = /^([ \t]*)([-*+]|\d{1,9}[.)])[ \t]+(.*)$/;
  var QUOTE = /^ {0,3}>[ \t]?(.*)$/;
  var ROW = /^\s*\|.*\|\s*$/;
  var indentOf = (line) => line.replace(/\t/g, "    ").search(/\S|$/);
  var blank = (line) => line.trim() === "";
  function startsBlock(line) {
    return FENCE.test(line) || HEADING.test(line) || HR.test(line) || QUOTE.test(line) || LIST.test(line) || ROW.test(line);
  }
  function textItem(tag, src, attr = "") {
    return { t: "text", tag, attr, segs: inlineSegs(src) };
  }
  function parseBlocks(lines, items, quoteDepth) {
    let i = 0;
    while (i < lines.length) {
      const line = lines[i];
      if (blank(line)) {
        i++;
        continue;
      }
      const fence = FENCE.exec(line);
      if (fence) {
        const body2 = [];
        for (i++; i < lines.length && !(lines[i].trim().startsWith(fence[1]) && /^[`~]+\s*$/.test(lines[i].trim())); i++) {
          body2.push(lines[i]);
        }
        i++;
        items.push({
          t: "text",
          tag: "pre",
          attr: "",
          segs: [{ text: body2.join("\n"), tags: [] }]
        });
        continue;
      }
      if (indentOf(line) >= 4) {
        const body2 = [];
        while (i < lines.length && (indentOf(lines[i]) >= 4 || blank(lines[i]) && indentOf(lines[i + 1] ?? "") >= 4)) {
          body2.push(lines[i].replace(/\t/g, "    ").slice(4));
          i++;
        }
        items.push({
          t: "text",
          tag: "pre",
          attr: "",
          segs: [{ text: body2.join("\n"), tags: [] }]
        });
        continue;
      }
      const heading = HEADING.exec(line);
      if (heading) {
        items.push(textItem(`h${heading[1].length}`, heading[2]));
        i++;
        continue;
      }
      if (HR.test(line)) {
        items.push({ t: "raw", html: "<hr>" });
        i++;
        continue;
      }
      if (QUOTE.test(line)) {
        const inner = [];
        for (; i < lines.length && QUOTE.test(lines[i]); i++)
          inner.push(QUOTE.exec(lines[i])?.[1] ?? "");
        items.push({ t: "raw", html: "<blockquote>" });
        if (quoteDepth < MAX_QUOTE_DEPTH)
          parseBlocks(inner, items, quoteDepth + 1);
        else items.push(textItem("p", inner.join(" ")));
        items.push({ t: "raw", html: "</blockquote>" });
        continue;
      }
      if (LIST.test(line)) {
        i = parseList(lines, i, items);
        continue;
      }
      if (ROW.test(line)) {
        for (; i < lines.length && ROW.test(lines[i]); i++) {
          const cells = lines[i].trim().replace(/^\||\|$/g, "").split("|").map((c) => c.trim());
          if (cells.every((c) => /^:?-{2,}:?$/.test(c))) continue;
          items.push(
            textItem(
              "p",
              cells.filter((c) => c !== "").join(" | "),
              ' class="row"'
            )
          );
        }
        continue;
      }
      const para = [];
      for (; i < lines.length && !blank(lines[i]) && (para.length === 0 || !startsBlock(lines[i])); i++) {
        para.push(lines[i].trim());
      }
      items.push(textItem("p", para.join(" ")));
    }
  }
  function parseList(lines, start, items) {
    const first = LIST.exec(lines[start]);
    const ordered = /\d/.test(first?.[2] ?? "");
    const stack = [];
    items.push({ t: "raw", html: ordered ? "<ol>" : "<ul>" });
    let i = start;
    while (i < lines.length) {
      const m = LIST.exec(lines[i]);
      if (!m) break;
      const indent = indentOf(m[1] + "x");
      while (stack.length > 0 && stack[stack.length - 1] > indent) stack.pop();
      if (stack.length === 0 || stack[stack.length - 1] < indent)
        stack.push(indent);
      const depth = Math.min(stack.length - 1, 6);
      const num = /^\d+/.exec(m[2]);
      const kind = num ? "o" : "u";
      const text2 = [m[3].trim()];
      for (i++; i < lines.length && !blank(lines[i]) && !LIST.test(lines[i]) && !startsBlock(lines[i]); i++) {
        text2.push(lines[i].trim());
      }
      const value = num ? ` value="${Number(num[0].slice(0, 9))}"` : "";
      items.push(
        textItem(
          "li",
          text2.join(" "),
          ` class="${kind}" style="--d:${depth}"${value}`
        )
      );
      if (i + 1 < lines.length && blank(lines[i]) && LIST.test(lines[i + 1])) i++;
    }
    items.push({ t: "raw", html: ordered ? "</ol>" : "</ul>" });
    return i;
  }
  function liftImages(items) {
    for (const it of items) {
      if (it.t === "text" && it.tag === "p" && it.segs.length === 1 && it.segs[0].tags.length === 1 && it.segs[0].tags[0] === "img") {
        it.tag = "figure";
        it.attr = ' class="img"';
        it.segs = [{ text: it.segs[0].text, tags: [] }];
      }
    }
  }
  function normTitle(s) {
    return s.replace(/\s+/g, " ").toLowerCase().replace(/[\p{P}\s]+$/u, "").trim();
  }
  function sameTitle(a, b) {
    const n = normTitle(a);
    return n !== "" && n === normTitle(b);
  }
  function renderMarkdown(md, marks, opts) {
    const items = [];
    try {
      parseBlocks(String(md).replace(/\r\n?/g, "\n").split("\n"), items, 0);
    } catch {
      items.length = 0;
    }
    liftImages(items);
    const first = items[0];
    const titleDropped = opts?.title !== void 0 && first?.t === "text" && /^h[1-6]$/.test(first.tag) && sameTitle(segsText(first.segs), opts.title);
    const paragraphs = [];
    let html = "";
    for (const it of items) {
      if (it.t === "raw") {
        html += it.html;
        continue;
      }
      const n = paragraphs.length;
      if (titleDropped && n === 0) {
        paragraphs.push("");
        continue;
      }
      paragraphs.push(segsText(it.segs));
      const inner = paintSegments(it.segs, marks?.get(n) ?? []);
      const body2 = it.tag === "pre" ? `<code>${inner}</code>` : inner;
      html += `<${it.tag} data-i="${n}"${it.attr}>${body2}</${it.tag}>`;
    }
    return { html, paragraphs, titleDropped };
  }

  // src/article-text.ts
  var MISSING_NOTE = "This article is not on this device yet. It will show up here once sync brings it over.";
  var UNREADABLE_NOTE = "This article could not be opened. The saved copy is too large or not readable text; saving the link again may help.";
  var UNSUPPORTED_NOTE = "This version of outl cannot show saved articles. Update outl to read it here.";
  var UNREADABLE = /-byte limit|not valid UTF-8/;
  function loadArticle(page, ctx) {
    const error = (prop(page.props, K.error) ?? "").trim();
    if (error !== "")
      return {
        kind: "failed",
        error,
        url: (prop(page.props, K.url) ?? "").trim()
      };
    const path = (prop(page.props, K.asset) ?? "").trim();
    if (path === "") return { kind: "missing" };
    if (typeof ctx.assets?.readText !== "function")
      return { kind: "unsupported" };
    try {
      const md = ctx.assets.readText(path);
      return typeof md === "string" ? { kind: "ok", md } : { kind: "missing" };
    } catch (e) {
      const why = String(e?.message ?? e);
      return UNREADABLE.test(why) ? { kind: "unreadable" } : { kind: "missing" };
    }
  }
  function noteFor(article) {
    if (article.kind === "unreadable") return UNREADABLE_NOTE;
    if (article.kind === "unsupported") return UNSUPPORTED_NOTE;
    return MISSING_NOTE;
  }
  function failedHint(url) {
    const cmd = url === "" ? "outl capture --read <url>" : `outl capture --read '${url.replace(/'/g, "'\\''")}'`;
    return `This article could not be saved. Save the link again with: ${cmd}`;
  }
  function readHighlights(blocks) {
    const notes = /* @__PURE__ */ new Map();
    for (const b of blocks) {
      if (b.parent === null) continue;
      const text2 = b.text.trim();
      if (text2 !== "")
        notes.set(b.parent, [...notes.get(b.parent) ?? [], text2]);
    }
    const out = [];
    for (const b of blocks) {
      if (!isHighlight(b)) continue;
      const at = parseAt(prop(b.props, K.at));
      if (at)
        out.push({
          id: b.id,
          quote: readable(quoteOf(b)),
          at,
          notes: notes.get(b.id) ?? []
        });
    }
    return out;
  }
  function inReadingOrder(hs) {
    return [...hs].sort((a, b) => a.at.para - b.at.para || (a.at.start ?? -1) - (b.at.start ?? -1));
  }
  function wordCount(paragraphs) {
    let n = 0;
    for (const p of paragraphs) n += p.split(/\s+/).filter(Boolean).length;
    return n;
  }
  function leftLabel(words, progress2) {
    if (progress2 >= 100) return "Finished";
    const m = Math.round(words * (100 - progress2) / 100 / 230);
    return m < 1 ? "Under 1 min left" : `${m} min left`;
  }
  function metaLines(page, words) {
    const rows = [
      ["Site", prop(page.props, K.site)],
      ["Author", prop(page.props, K.author)],
      ["Saved", prop(page.props, K.saved)],
      ["URL", prop(page.props, K.url)]
    ];
    const lines = rows.filter(([, v]) => (v ?? "").trim() !== "").map(([k, v]) => `${k}: ${(v ?? "").trim()}`);
    lines.push(
      `State: ${stateOf(page.props)}`,
      `Progress: ${progressOf(page.props)}%`
    );
    if (words > 0) lines.push(`Reading time: ${minutesFor(words)} min`);
    return lines;
  }
  function articleText(page, ctx) {
    const title = titleOf(page);
    const article = loadArticle(page, ctx);
    const rendered = article.kind === "ok" ? renderMarkdown(article.md, void 0, { title }) : null;
    const paragraphs = rendered ? rendered.paragraphs.slice(rendered.titleDropped ? 1 : 0) : [];
    const out = [
      title,
      "=".repeat(Math.min(Math.max(title.length, 3), 72)),
      "",
      ...metaLines(page, wordCount(paragraphs)),
      ""
    ];
    if (article.kind === "ok") out.push(paragraphs.join("\n\n"));
    else
      out.push(
        article.kind === "failed" ? failedHint(article.url) : noteFor(article),
        article.kind === "failed" ? `(${article.error})` : ""
      );
    const highlights = inReadingOrder(readHighlights(page.blocks));
    if (highlights.length > 0) {
      out.push("", `Highlights (${highlights.length})`);
      for (const h of highlights) {
        out.push(`- ${h.at.para}: ${h.quote}`);
        for (const n of h.notes) out.push(`    ${n.replace(/\s+/g, " ")}`);
      }
    }
    return { kind: "text", content: out.join("\n").replace(/\n+$/, "") + "\n" };
  }

  // src/prefs.ts
  var THEMES = ["auto", "light", "dark", "sepia"];
  var DEFAULT_PREFS = { theme: "auto", size: 19, width: 66 };
  var SIZE_RANGE = { min: 14, max: 30 };
  var WIDTH_RANGE = { min: 44, max: 90 };
  var KEY = "prefs";
  function clampInt2(v, min, max, fallback) {
    const n = typeof v === "number" ? v : Number.NaN;
    return Number.isInteger(n) ? Math.min(max, Math.max(min, n)) : fallback;
  }
  function normalizePrefs(raw, base = DEFAULT_PREFS) {
    const o = raw !== null && typeof raw === "object" ? raw : {};
    return {
      theme: THEMES.includes(o.theme) ? o.theme : base.theme,
      size: clampInt2(o.size, SIZE_RANGE.min, SIZE_RANGE.max, base.size),
      width: clampInt2(o.width, WIDTH_RANGE.min, WIDTH_RANGE.max, base.width)
    };
  }
  function readPrefs(ctx) {
    try {
      const v = ctx.storage.get(KEY);
      if (v !== null && typeof v === "object" && typeof v.then === "function") {
        return DEFAULT_PREFS;
      }
      return normalizePrefs(v);
    } catch {
      return DEFAULT_PREFS;
    }
  }
  function writePrefs(ctx, p) {
    void ctx.storage.set(KEY, p);
  }

  // src/style.ts
  var PALETTES = {
    light: {
      bg: "#fcfbf8",
      fg: "#26231e",
      muted: "#7b766b",
      rule: "#e7e3d9",
      accent: "#496a96",
      mark: "rgba(238,196,60,.38)",
      surface: "#ffffff"
    },
    dark: {
      bg: "#151416",
      fg: "#dedad2",
      muted: "#8f8a80",
      rule: "#2b2927",
      accent: "#8fb0d9",
      mark: "rgba(240,200,80,.26)",
      surface: "#1e1c1f"
    },
    sepia: {
      bg: "#f4ecd8",
      fg: "#41331f",
      muted: "#8a7a60",
      rule: "#dfd2b4",
      accent: "#7a5a2b",
      mark: "rgba(206,150,40,.34)",
      surface: "#faf4e4"
    }
  };
  function vars(name) {
    const p = PALETTES[name];
    const scheme = name === "dark" ? "dark" : "light";
    const body2 = Object.keys(p).map((k) => `--${k}:${p[k]}`).join(";");
    return `${body2};color-scheme:${scheme}`;
  }
  function themeCss(prefs2) {
    const first = prefs2.theme === "auto" ? "light" : prefs2.theme;
    const auto = prefs2.theme === "auto" ? ':root:not([data-theme]),:root[data-theme="auto"]' : ':root[data-theme="auto"]';
    return [
      `:root{--size:${prefs2.size}px;--width:${prefs2.width}ch;${vars(first)}}`,
      `:root[data-theme="light"],:root[data-theme="auto"]{${vars("light")}}`,
      `:root[data-theme="dark"]{${vars("dark")}}`,
      `:root[data-theme="sepia"]{${vars("sepia")}}`,
      `@media (prefers-color-scheme:dark){${auto}{${vars("dark")}}}`,
      "*{box-sizing:border-box}",
      "html,body{margin:0;background:var(--bg);color:var(--fg)}",
      'body{font:var(--size)/1.65 Charter,"Iowan Old Style","Palatino Linotype",Georgia,serif;-webkit-text-size-adjust:100%;text-rendering:optimizeLegibility}',
      "@media (prefers-reduced-motion:reduce){*{transition:none!important;animation:none!important;scroll-behavior:auto!important}}"
    ].join("\n");
  }
  var UI = 'system-ui,-apple-system,"Segoe UI",Roboto,sans-serif';
  function articleCss() {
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

  // src/article-view.ts
  var STATE_LABEL = { unread: "Unread", reading: "Reading", done: "Done" };
  var THEME_LABEL = { auto: "Auto", light: "Light", dark: "Dark", sepia: "Sepia" };
  var KEYS = [
    ["j / k", "next / previous paragraph"],
    ["h", "highlight the paragraph or selection"],
    ["n", "add a note"],
    ["d / u", "mark done / unread"],
    ["+ / -", "text size"],
    ["?", "this list"],
    ["Esc", "close"]
  ];
  function jsonForScript(v) {
    return JSON.stringify(v).replace(/</g, "\\u003c").replace(/>/g, "\\u003e").replace(/&/g, "\\u0026").replace(/\u2028/g, "\\u2028").replace(/\u2029/g, "\\u2029");
  }
  function body(article, marks, title) {
    if (article.kind === "ok") return renderMarkdown(article.md, marks, { title });
    if (article.kind !== "failed") return { html: `<div class="note">${escapeHtml(noteFor(article))}</div>`, paragraphs: [] };
    return {
      html: `<div class="note">${escapeHtml(failedHint(article.url))}<br><small>${escapeHtml(article.error)}</small></div>`,
      paragraphs: []
    };
  }
  function marksByParagraph(blocks) {
    const map = /* @__PURE__ */ new Map();
    for (const h of readHighlights(blocks)) {
      const list = map.get(h.at.para) ?? [];
      list.push({ id: h.id, start: h.at.start, end: h.at.end });
      map.set(h.at.para, list);
    }
    return map;
  }
  function buttons(group) {
    return group.map(([pref, label, aria]) => `<button data-pref="${pref}"${aria ? ` aria-label="${aria}"` : ""}>${label}</button>`).join("");
  }
  function sheets() {
    const themes = Object.keys(THEME_LABEL).map((t) => [`theme:${t}`, THEME_LABEL[t]]);
    const keys = KEYS.map(([k, v]) => `<dt>${escapeHtml(k)}</dt><dd>${escapeHtml(v)}</dd>`).join("");
    return `<div id="tools" hidden role="toolbar" aria-label="Highlight tools">
<div id="notes" hidden></div>
<div class="btns"><button id="hl" data-act="highlight">Highlight</button><button data-act="note">Note</button><button id="rm" data-act="remove" hidden>Remove</button></div>
<div id="nf" class="nf" hidden><input id="ni" maxlength="1000" placeholder="Add a note" aria-label="Note" enterkeyhint="done" autocomplete="off"><button data-act="add">Add</button></div>
</div>
<div id="sheet" hidden role="dialog" aria-label="Text and theme">
<div class="grp">${buttons(themes)}</div>
<div class="grp"><span>Text size</span>${buttons([["size:-1", "A-", "Smaller text"], ["size:1", "A+", "Larger text"]])}</div>
<div class="grp"><span>Width</span>${buttons([["width:-4", "-", "Narrower"], ["width:4", "+", "Wider"]])}</div>
</div>
<div id="keys" hidden role="dialog" aria-label="Keyboard shortcuts"><dl>${keys}</dl></div>
<div id="msg" hidden role="status"></div>`;
  }
  function richView(page, ctx) {
    const prefs2 = readPrefs(ctx);
    const state = stateOf(page.props);
    const progress2 = progressOf(page.props);
    const article = loadArticle(page, ctx);
    const highlights = inReadingOrder(readHighlights(page.blocks));
    const title = titleOf(page);
    const { html, paragraphs } = body(article, marksByParagraph(page.blocks), title);
    const words = wordCount(paragraphs);
    const site = (prop(page.props, K.site) ?? "").trim() || hostOf(prop(page.props, K.url) ?? "");
    const meta = [site, prop(page.props, K.author), prop(page.props, K.saved), words > 0 ? `${minutesFor(words)} min read` : ""].map((s) => (s ?? "").trim()).filter((s) => s !== "");
    const doneBtn = state === "done" ? '<button data-act="unread">Mark unread</button>' : '<button data-act="done">Mark done</button>';
    const data = {
      page: page.slug,
      state,
      progress: progress2,
      words,
      prefs: prefs2,
      limits: { size: [SIZE_RANGE.min, SIZE_RANGE.max], width: [WIDTH_RANGE.min, WIDTH_RANGE.max] },
      hl: highlights.map((h) => ({ id: h.id, at: formatAt(h.at), quote: h.quote, notes: h.notes }))
    };
    const doc = `<!doctype html>
<html>
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover">
<title>${escapeHtml(title)}</title>
<style>${themeCss(prefs2)}
${articleCss()}</style>
</head>
<body class="theme-${prefs2.theme}" data-theme="${prefs2.theme}" data-state="${state}" data-progress="${progress2}">
<div id="bar" role="progressbar" aria-label="Reading progress" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${progress2}"><i id="fill" style="width:${progress2}%"></i></div>
<div id="top"><span class="chip">${STATE_LABEL[state]}</span><span id="left">${words > 0 ? escapeHtml(state === "done" ? "Finished" : leftLabel(words, progress2)) : ""}</span><span class="sp"></span><button data-act="aa" aria-label="Text size and theme">Aa</button><button data-act="help" aria-label="Keyboard shortcuts">?</button></div>
<main id="col">
<header>
<h1 class="title">${escapeHtml(title)}</h1>
<p class="meta">${meta.map(escapeHtml).join(" &middot; ")}</p>
${doneBtn}
</header>
<article id="art">${html}</article>
${article.kind === "ok" && state !== "done" ? '<p class="end"><button data-act="done">Mark done</button></p>' : ""}
</main>
${sheets()}
<script type="application/json" id="d">${jsonForScript(data)}</script>
<script>${FRAME_JS}</script>
</body>
</html>`;
    return { kind: "rich", html: doc };
  }
  function articleView(page, ctx) {
    if (page.form === "text") return articleText(page, ctx);
    return richView(page, ctx);
  }

  // src/journal.ts
  function isThenable(v) {
    return v !== null && typeof v === "object" && typeof v.then === "function";
  }
  function listPages(ctx) {
    const v = ctx.page.list();
    return !isThenable(v) && Array.isArray(v) ? v : [];
  }
  function pageBlocks(ctx, slug) {
    const v = ctx.blocks.query({ page: slug });
    return !isThenable(v) && Array.isArray(v) ? v : [];
  }
  function highlightsOf(blocks) {
    return blocks.filter(isHighlight);
  }
  var LINE_START = "Finished reading ";
  function doneLine(slug, highlights) {
    const n = highlights === 0 ? "no highlights" : highlights === 1 ? "1 highlight" : `${highlights} highlights`;
    return `${LINE_START}[[${slug}]] (${n})`;
  }
  function logDone(ctx, slug) {
    const today = ctx.page.today();
    const link = `[[${slug}]]`;
    const there = pageBlocks(ctx, today).some(
      (b) => b.text.startsWith(LINE_START) && b.text.includes(link)
    );
    if (there) return false;
    const count = highlightsOf(pageBlocks(ctx, slug)).length;
    void ctx.page.appendTree(today, [{ text: doneLine(slug, count) }]);
    return true;
  }

  // src/capture.ts
  var WORDS_KEY = "words";
  var MAX_TITLE = 300;
  var MAX_PERSON = 200;
  var MAX_ERROR = 300;
  function clip(s, max) {
    return oneLine(s).slice(0, max).trim();
  }
  function text(v, max) {
    return typeof v === "string" ? clip(v, max) : "";
  }
  function articleSlug(ev) {
    const base = slugify(text(ev.title, MAX_TITLE)) || slugify(hostOf(ev.url)) || "article";
    const tail = ev.captureId.slice(-6).toLowerCase().replace(/[^a-z0-9]/g, "");
    return `${base}-${tail || "x"}`;
  }
  function articleTitle(ev) {
    return text(ev.title, MAX_TITLE) || hostOf(ev.url) || clip(ev.url, MAX_TITLE);
  }
  function articleProps(ev, saved) {
    const words = typeof ev.wordCount === "number" && Number.isFinite(ev.wordCount) ? Math.round(ev.wordCount) : 0;
    const all = [
      [K.type, ARTICLE],
      [K.reading, "unread"],
      [K.title, articleTitle(ev)],
      [K.url, clip(ev.url, 2e3)],
      [K.author, text(ev.byline, MAX_PERSON)],
      [K.site, text(ev.siteName, MAX_PERSON)],
      [K.saved, saved],
      [K.asset, text(ev.assetPath, 200)],
      [K.captureId, ev.captureId],
      [K.progress, "0"],
      [WORDS_KEY, words > 0 ? String(words) : ""],
      [K.error, text(ev.error, MAX_ERROR)]
    ];
    return all.filter(([, v]) => v !== "");
  }
  function bodyLink(label, url) {
    const clean = label.replace(/[[\]]/g, "");
    if (!/^https?:\/\/[^\s]/i.test(oneLine(url))) return literal(clean);
    const href = oneLine(url).replace(/ /g, "%20").replace(/\(/g, "%28").replace(/\)/g, "%29");
    return `[${clean}](${href})`;
  }
  function onReadLater(ctx, ev) {
    if (typeof ev.captureId !== "string" || ev.captureId === "" || typeof ev.url !== "string" || ev.url.trim() === "") {
      return;
    }
    if (listPages(ctx).some((p) => prop(p.props, K.captureId) === ev.captureId))
      return;
    const slug = articleSlug(ev);
    void ctx.page.create(slug);
    for (const [key, value] of articleProps(ev, ctx.page.today())) {
      void ctx.page.setProp(slug, key, value);
    }
    void ctx.page.appendTree(slug, [
      { text: bodyLink(articleTitle(ev), ev.url) }
    ]);
  }

  // src/args.ts
  var MAX_TEXT = 2e3;
  var MAX_HIGHLIGHTS = 500;
  var PROGRESS_STEP = 10;
  function isPlainObject(v) {
    return v !== null && typeof v === "object" && !Array.isArray(v);
  }
  function parseSlug(v) {
    return typeof v === "string" && v.length > 0 && v.length <= 200 ? v : null;
  }
  function parseBlockId(v) {
    return typeof v === "string" && /^\S{1,64}$/.test(v) ? v : null;
  }
  function parseLine(v) {
    if (typeof v !== "string" || v.length > MAX_TEXT * 4) return null;
    const s = oneLine(v.replace(/[\u0000-\u001f\u007f]/g, " "));
    return s.length >= 1 && s.length <= MAX_TEXT ? s : null;
  }
  function parseProgress(v) {
    return typeof v === "number" && Number.isFinite(v) ? Math.min(100, Math.max(0, Math.round(v))) : null;
  }
  function shouldWriteProgress(current, value, final) {
    if (value === current) return false;
    return final || value === 100 || Math.abs(value - current) >= PROGRESS_STEP;
  }

  // src/queue-view.ts
  var TABS = ["unread", "reading", "done"];
  var LABEL = {
    unread: "Unread",
    reading: "Reading",
    done: "Done"
  };
  var ACTIONS = {
    unread: [
      { label: "Start", command: "set-reading", state: "reading" },
      { label: "Done", command: "done" }
    ],
    reading: [
      { label: "Done", command: "done" },
      { label: "Unread", command: "set-reading", state: "unread" }
    ],
    done: [
      { label: "Read again", command: "set-reading", state: "reading" },
      { label: "Unread", command: "set-reading", state: "unread" }
    ]
  };
  function metaOf(it) {
    const parts = [];
    if (it.site) parts.push(it.site);
    if (it.words > 0) parts.push(`${minutesFor(it.words)} min`);
    if (it.state === "reading" && it.progress > 0) parts.push(`${it.progress}%`);
    if (it.state === "done" && it.highlights !== void 0) {
      parts.push(
        it.highlights === 1 ? "1 highlight" : `${it.highlights} highlights`
      );
    }
    return parts.join(" \xB7 ");
  }
  function button(a) {
    const state = a.state ? ` data-state="${a.state}"` : "";
    return `<button type="button" data-command="${a.command}"${state}>${escapeHtml(a.label)}</button>`;
  }
  function itemHtml(it) {
    const meta = metaOf(it);
    const bar = it.state === "reading" ? `<progress max="100" value="${it.progress}" aria-label="Progress"></progress>` : "";
    return `<li class="item" tabindex="-1" data-slug="${escapeHtml(it.slug)}" data-state="${it.state}">
<div class="title">${escapeHtml(it.title)}</div>
${meta ? `<div class="meta">${escapeHtml(meta)}</div>` : ""}${bar}
<code class="ref">[[${escapeHtml(it.slug)}]]</code>
<div class="actions">${ACTIONS[it.state].map(button).join("")}</div>
</li>`;
  }
  var EMPTY = {
    unread: "Nothing waiting. Save an article with <code>outl capture --read &lt;url&gt;</code> or the share sheet.",
    reading: "Nothing in progress. Start one from Unread.",
    done: "Nothing finished yet."
  };
  function panelHtml(tab, items, selected) {
    const body2 = items.length > 0 ? `<ul>${items.map(itemHtml).join("")}</ul>` : `<p class="empty">${EMPTY[tab]}</p>`;
    return `<section data-panel="${tab}" role="tabpanel"${tab === selected ? "" : " hidden"}>${body2}</section>`;
  }
  var CSS = `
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
  var SCRIPT = `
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
  function richQueue(groups, prefs2, selected) {
    const tabs = TABS.map(
      (t) => `<button type="button" role="tab" data-tabbtn="${t}" aria-selected="${t === selected}">${LABEL[t]}<span class="n">${groups[t].length}</span></button>`
    ).join("");
    const panels = TABS.map((t) => panelHtml(t, groups[t], selected)).join("");
    return `<!doctype html>
<html>
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<style>${themeCss(prefs2)}${CSS}</style>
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

  // src/queue.ts
  var COUNTED_DONE = 50;
  function toItem(p) {
    const words = Number.parseInt(prop(p.props, WORDS_KEY) ?? "", 10);
    return {
      slug: p.slug,
      title: titleOf(p),
      site: oneLine(prop(p.props, K.site) ?? ""),
      state: stateOf(p.props),
      progress: progressOf(p.props),
      saved: oneLine(prop(p.props, K.saved) ?? ""),
      words: Number.isFinite(words) && words > 0 ? words : 0
    };
  }
  function newestFirst(a, b) {
    return b.saved.localeCompare(a.saved) || a.title.localeCompare(b.title) || a.slug.localeCompare(b.slug);
  }
  function groupQueue(items) {
    const g = { unread: [], reading: [], done: [] };
    for (const it of items) g[it.state].push(it);
    g.reading.sort((a, b) => b.progress - a.progress || newestFirst(a, b));
    g.unread.sort(newestFirst);
    g.done.sort(newestFirst);
    return g;
  }
  function queueItems(ctx, counts = true) {
    const items = listPages(ctx).filter(isArticle).map(toItem);
    if (counts) {
      for (const it of groupQueue(items).done.slice(0, COUNTED_DONE)) {
        it.highlights = highlightsOf(pageBlocks(ctx, it.slug)).length;
      }
    }
    return items;
  }
  var TEXT_ORDER = ["reading", "unread", "done"];
  var HEADING2 = {
    unread: "Unread",
    reading: "Reading",
    done: "Done"
  };
  function itemLine(it) {
    const meta = metaOf(it);
    return `- ${it.title} [[${it.slug}]]${meta ? ` \xB7 ${meta}` : ""}`;
  }
  function textQueue(groups, states = TEXT_ORDER, heading = true) {
    const out = [];
    for (const s of TEXT_ORDER.filter((x) => states.includes(x))) {
      const list = groups[s];
      if (heading) out.push(`${HEADING2[s]} (${list.length})`);
      out.push(
        ...list.length > 0 ? list.map(itemLine) : heading ? ["(nothing here)"] : []
      );
      if (heading) out.push("");
    }
    return out.join("\n").trim();
  }
  var TAB_KEY = "queue-tab";
  function readTab(ctx) {
    try {
      const v = ctx.storage.get(TAB_KEY);
      return isReadingState(v) ? v : null;
    } catch {
      return null;
    }
  }
  function writeTab(ctx, tab) {
    if (readTab(ctx) !== tab) void ctx.storage.set(TAB_KEY, tab);
  }
  function queueView(page, ctx) {
    const groups = groupQueue(queueItems(ctx, true));
    if (page.form === "text") {
      return { kind: "text", content: `Reading queue

${textQueue(groups)}` };
    }
    const stored = readTab(ctx);
    const tab = stored ?? (groups.reading.length > 0 ? "reading" : "unread");
    return { kind: "rich", html: richQueue(groups, readPrefs(ctx), tab) };
  }

  // src/commands.ts
  function notify(ctx, msg) {
    ctx.ui.notify(msg);
  }
  function resolveArticle(ctx, args) {
    const pages = listPages(ctx);
    if (args === void 0) {
      const reading = pages.filter(
        (p) => isArticle(p) && stateOf(p.props) === "reading"
      );
      if (reading.length === 1) return reading[0] ?? null;
      notify(
        ctx,
        reading.length === 0 ? "No article is being read. Start one from the reading queue, then run this again." : "More than one article is being read. Use the buttons in the reader to pick which one."
      );
      return null;
    }
    const slug = isPlainObject(args) ? parseSlug(args.page) : null;
    const page = slug === null ? void 0 : pages.find((p) => p.slug === slug);
    if (page === void 0 || !isArticle(page)) {
      notify(ctx, "That page is not a saved article, so Reader left it alone.");
      return null;
    }
    return page;
  }
  function fromReader(ctx, args) {
    if (args === void 0) {
      notify(
        ctx,
        "Select a passage in the reader to highlight it, then add a note or remove it there."
      );
      return null;
    }
    return resolveArticle(ctx, args);
  }
  function findHighlight(ctx, slug, id) {
    const key = parseBlockId(id);
    if (key === null) return null;
    return highlightsOf(pageBlocks(ctx, slug)).find(
      (b) => b.id === key && b.page === slug
    ) ?? null;
  }
  function rememberTab(ctx, args) {
    if (isPlainObject(args) && isReadingState(args.tab)) writeTab(ctx, args.tab);
  }
  function markDone(ctx, page) {
    if (stateOf(page.props) === "done") {
      notify(ctx, `${titleOf(page)} is already done.`);
      return;
    }
    void ctx.page.setProp(page.slug, K.reading, "done");
    logDone(ctx, page.slug);
  }
  function setReading(ctx, args) {
    const page = resolveArticle(ctx, args);
    if (page === null) return;
    const state = isPlainObject(args) ? args.state : void 0;
    if (!isReadingState(state)) {
      notify(ctx, "Say which state to set: unread, reading or done.");
      return;
    }
    rememberTab(ctx, args);
    if (state === "done") return markDone(ctx, page);
    if (stateOf(page.props) !== state)
      void ctx.page.setProp(page.slug, K.reading, state);
  }
  function progress(ctx, args) {
    const page = resolveArticle(ctx, args);
    if (page === null) return;
    const value = parseProgress(isPlainObject(args) ? args.value : void 0);
    if (value === null) {
      notify(
        ctx,
        "Progress is recorded by the reader as you scroll; there is nothing to set from here."
      );
      return;
    }
    const final = isPlainObject(args) && args.final === true;
    if (!shouldWriteProgress(progressOf(page.props), value, final)) return;
    void ctx.page.setProp(page.slug, K.progress, String(value));
    if (stateOf(page.props) === "unread" && value > 0)
      void ctx.page.setProp(page.slug, K.reading, "reading");
  }
  function done(ctx, args) {
    const page = resolveArticle(ctx, args);
    if (page === null) return;
    rememberTab(ctx, args);
    markDone(ctx, page);
  }
  function highlight(ctx, args) {
    const page = fromReader(ctx, args);
    if (page === null || !isPlainObject(args)) return;
    const quote = parseLine(args.quote);
    const at = parseAt(typeof args.at === "string" ? args.at : void 0);
    if (quote === null || at === null) {
      notify(
        ctx,
        "That selection could not be saved as a highlight. Try selecting the passage again."
      );
      return;
    }
    const where = formatAt(at);
    const line = `> ${literal(quote)}`;
    const existing = highlightsOf(pageBlocks(ctx, page.slug));
    if (existing.some(
      (b) => prop(b.props, K.at) === where && b.text === line
    ))
      return;
    if (existing.length >= MAX_HIGHLIGHTS) {
      notify(
        ctx,
        "This article already holds as many highlights as Reader keeps. Remove one to add another."
      );
      return;
    }
    void ctx.page.appendTree(page.slug, [
      { text: line, props: { [K.at]: where } }
    ]);
  }
  function note(ctx, args) {
    const page = fromReader(ctx, args);
    if (page === null || !isPlainObject(args)) return;
    const target = findHighlight(ctx, page.slug, args.highlight);
    const text2 = parseLine(args.text);
    if (target === null || text2 === null) {
      notify(
        ctx,
        "That note could not be added. Pick the highlight again and write a short line."
      );
      return;
    }
    if (pageBlocks(ctx, page.slug).some(
      (b) => b.parent === target.id && b.text === text2
    ))
      return;
    void ctx.blocks.appendTree(target.id, [{ text: text2 }]);
  }
  function removeHighlight(ctx, args) {
    const page = fromReader(ctx, args);
    if (page === null || !isPlainObject(args)) return;
    const target = findHighlight(ctx, page.slug, args.highlight);
    if (target === null) {
      notify(
        ctx,
        "That highlight is no longer on the page, so nothing was removed."
      );
      return;
    }
    void ctx.blocks.delete(target.id);
  }
  function prefs(ctx, args) {
    const current = readPrefs(ctx);
    if (!isPlainObject(args)) {
      notify(
        ctx,
        `Reader uses the ${current.theme} theme, ${current.size}px text and a ${current.width}ch column. Change them from the reader's settings.`
      );
      return;
    }
    const next = normalizePrefs(args, current);
    if (next.theme !== current.theme || next.size !== current.size || next.width !== current.width) {
      writePrefs(ctx, next);
    }
  }
  function queue(ctx) {
    const existing = listPages(ctx).find((p) => p.slug === QUEUE_SLUG);
    const hint = "Open the page reading-queue from the sidebar or search.";
    if (existing !== void 0 && typeOf(existing.props) === QUEUE_TYPE) {
      notify(ctx, hint);
      return;
    }
    if (existing !== void 0 && typeOf(existing.props) !== "") {
      notify(
        ctx,
        "A page named reading-queue already exists and is not a queue, so Reader left it as it is."
      );
      return;
    }
    void ctx.page.create(QUEUE_SLUG);
    void ctx.page.setProp(QUEUE_SLUG, K.type, QUEUE_TYPE);
    notify(ctx, `The reading queue is ready. ${hint}`);
  }
  function readLater(ctx) {
    notify(
      ctx,
      "Reader never fetches pages itself. Save one with `outl capture --read <url>`, or use the share sheet on your phone."
    );
  }
  var HANDLERS = {
    queue,
    "read-later": readLater,
    "set-reading": setReading,
    progress,
    done,
    highlight,
    note,
    "remove-highlight": removeHighlight,
    prefs
  };
  function registerCommands(ctx) {
    for (const [id, fn] of Object.entries(HANDLERS)) {
      ctx.commands.register(id, (args) => fn(ctx, args));
    }
  }

  // src/index.ts
  var index_default = definePlugin({
    activate(ctx) {
      registerCommands(ctx);
      ctx.views.register(ARTICLE, (page) => articleView(page, ctx));
      ctx.views.register(QUEUE_TYPE, (page) => queueView(page, ctx));
      ctx.capture.onReadLater((ev) => onReadLater(ctx, ev));
    }
  });
})();

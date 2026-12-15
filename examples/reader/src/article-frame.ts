/**
 * The script that runs inside the article's sandboxed frame.
 *
 * It is a string, not a function turned into one, so what ships is exactly
 * what is written here whatever bundler or engine builds the plugin. It reads
 * its data from `<script type="application/json" id="d">`, never from
 * interpolated text, and talks to the host only through
 * `parent.postMessage({ type: "outl:command", ... })`.
 *
 * What it computes for `at::`: a highlight is the paragraph index N (the
 * `data-i` of the element) plus, for a selection, the range inside it,
 * `N:start-end`, in UTF-16 code units of that paragraph's `textContent`. The
 * offsets come from a DOM Range from the start of the paragraph to the
 * selection edge, and their text is trimmed of surrounding whitespace. A
 * selection that crosses paragraphs is cut at the end of its first paragraph;
 * a tap on a paragraph highlights the whole of it (`N`, no range).
 *
 * Every bridge reply re-renders the document (the frame reloads), so before
 * each post the script keeps scroll position, the focused paragraph and an
 * unfinished "note on a new highlight" in `window.name`, which survives a
 * reload of the same frame, and restores them on load. The stored `progress`
 * is only the fallback.
 */

export const FRAME_JS = String.raw`(() => {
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

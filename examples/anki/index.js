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

  // src/markup.ts
  var FENCE = /(?<![^\n])(?<fence>```|~~~)[^\n]*\n(?<code>[\s\S]*?)(?:(?<=\n)\k<fence>[`~]*(?![^\n])|$)/;
  var OPAQUE = new RegExp(
    [
      FENCE.source,
      /`[^`\n]+`/.source,
      /!?\[\[[^[\]\n]+\]\]/.source,
      /!?\[[^[\]\n]*\]\([^()\n]*(?:\([^()\n]*\)[^()\n]*)*\)/.source,
      /(?<![a-zA-Z0-9+.-])[a-zA-Z][a-zA-Z0-9+.-]*:\/\/[^\s<>`]+/.source
    ].join("|")
  );
  var TAG = /(?<![ \t])[ \t]*#(?<tag>[\p{Alphabetic}\p{N}_/-]+)/u;
  var HIGHLIGHT = /==(?!\s)(?<marked>(?:(?!==)[\s\S])+)(?<!\s)==/;
  var CLOZE = /\{\{c(?<numbers>[\d,]+)::[\s\S]*?\}\}/;
  var CLOZE_NUMBERS = /\{\{c([\d,]+)::/g;
  var FENCES = new RegExp(FENCE.source, "g");
  var TAGS = new RegExp(`${OPAQUE.source}|${TAG.source}`, "gu");
  var HIGHLIGHTS = new RegExp(HIGHLIGHT.source, "g");
  var FRONT_SPANS = new RegExp(`${CLOZE.source}|${OPAQUE.source}|${HIGHLIGHT.source}`, "g");
  function cardTags(text) {
    const names = [];
    for (const { groups } of text.matchAll(TAGS)) {
      const name = cardName(groups?.tag);
      if (name !== null) names.push(name);
    }
    return names;
  }
  function stripCardTags(text) {
    return text.replace(TAGS, (span, ...rest) => {
      const groups = rest.at(-1);
      return cardName(groups.tag) === null ? span : "";
    }).trim();
  }
  function cardName(tag) {
    const [head, ...rest] = (tag ?? "").split("/");
    return head?.toLowerCase() === "card" ? rest.join("/") : null;
  }
  function escapeHtml(text) {
    return text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
  }
  function toHtml(text) {
    return replaceSpans(text, FENCES, inline, ({ groups }) => {
      const code = (groups?.code ?? "").replace(/\n$/, "");
      return `<pre><code>${escapeHtml(code)}</code></pre>`;
    });
  }
  function frontHtml(text) {
    let cloze = CLOZE.test(text);
    let last = 0;
    for (const [, numbers = ""] of text.matchAll(CLOZE_NUMBERS)) {
      last = Math.max(last, ...numbers.split(",").map(Number));
    }
    const html = replaceSpans(text, FRONT_SPANS, inline, (span) => {
      const { numbers, marked } = span.groups ?? {};
      if (numbers !== void 0) {
        return toHtml(span[0].replace(HIGHLIGHTS, "$<marked>"));
      }
      if (marked === void 0) return toHtml(span[0]);
      if (CLOZE.test(marked)) return toHtml(marked);
      cloze = true;
      last += 1;
      return `{{c${last}::${hideMarkers(toHtml(marked))}}}`;
    });
    return { html, cloze };
  }
  function hideMarkers(html) {
    return html.replace(/::/g, ":&#58;").replace(/\}/g, "&#125;");
  }
  function inline(text) {
    return escapeHtml(text).replace(/\n/g, "<br>");
  }
  function replaceSpans(text, spans, gap, span) {
    let out = "";
    let at = 0;
    for (const match of text.matchAll(spans)) {
      out += gap(text.slice(at, match.index)) + span(match);
      at = match.index + match[0].length;
    }
    return (out + gap(text.slice(at))).replace(/<br>(?=<pre>)|(?<=<\/pre>)<br>/g, "");
  }
  function storedForm(html) {
    return html.replace(/[\u0000-\u0008\u000b-\u001f\u007f]/g, "").normalize("NFC");
  }

  // src/props.ts
  var K = {
    /** On a block: the Anki **note** id, never a card id. */
    ankiId: "anki-id",
    /** On a page: the deck of every card on it. */
    deck: "anki-deck",
    /** On a page: marks a template, whose blocks are not notes yet. */
    template: "template"
  };
  function prop(props, key) {
    for (const [k, value] of Object.entries(props ?? {})) {
      if (k.toLowerCase() === key) return value.trim();
    }
    return "";
  }
  var DEFAULT_CONFIG = {
    defaultDeck: "outl",
    basicNoteType: "Basic",
    clozeNoteType: "Cloze"
  };
  function readConfig(ctx) {
    const raw = ctx.config.get();
    const text = (key) => {
      const value = raw?.[key];
      return typeof value === "string" && value.trim() !== "" ? value.trim() : DEFAULT_CONFIG[key];
    };
    return {
      defaultDeck: text("defaultDeck"),
      basicNoteType: text("basicNoteType"),
      clozeNoteType: text("clozeNoteType")
    };
  }

  // src/cards.ts
  async function collectCards(ctx, config) {
    const pages = /* @__PURE__ */ new Map();
    for (const page of await ctx.page.list()) {
      if (prop(page.props, K.template) === "") pages.set(page.slug, page);
    }
    const found = inOrder(await ctx.blocks.query({ textContains: "#card" }));
    const tagged = found.flatMap((block) => {
      const page = pages.get(block.page);
      const title = stripCardTags(block.text);
      return page && title !== "" && cardTags(block.text).length > 0 ? [{ block, page, title }] : [];
    });
    const children = /* @__PURE__ */ new Map();
    for (const slug of new Set(tagged.map(({ page }) => page.slug))) {
      for (const b of inOrder(await ctx.blocks.query({ page: slug }))) {
        if (b.parent === null) continue;
        const siblings = children.get(b.parent);
        if (siblings) siblings.push(b);
        else children.set(b.parent, [b]);
      }
    }
    return tagged.map(({ block, page, title }) => {
      const { html, cloze } = frontHtml(title);
      return {
        block: block.id,
        page: page.slug,
        ankiId: prop(block.props, K.ankiId),
        title,
        deck: deckOf(block, page, config),
        cloze,
        front: storedForm(html),
        back: storedForm(backHtml(block, page, children))
      };
    });
  }
  function inOrder(blocks) {
    return [...blocks].sort((a, b) => a.id < b.id ? -1 : a.id > b.id ? 1 : 0);
  }
  function deckOf(block, page, config) {
    const fromTag = cardTags(block.text).map((name) => deckName(name.split("/")));
    return [deckName(prop(page.props, K.deck).split("::")), ...fromTag].find(
      (deck) => deck !== ""
    ) ?? config.defaultDeck;
  }
  function deckName(levels) {
    return levels.map((level) => level.trim()).filter((level) => level !== "").join("::");
  }
  function backHtml(block, page, children) {
    const lines = (children.get(block.id) ?? []).map((child) => blockHtml(child, children)).filter((html) => html !== "").map((html) => `<div>${html}</div>`);
    return lines.join("") + sourceLink(block, page);
  }
  function blockHtml(block, children) {
    const items = (children.get(block.id) ?? []).map((child) => blockHtml(child, children)).filter((html) => html !== "").map((html) => `<li>${html}</li>`);
    const list2 = items.length > 0 ? `<ul>${items.join("")}</ul>` : "";
    return toHtml(stripCardTags(block.text)) + list2;
  }
  var BLOCK_ATTRIBUTE = "data-outl-block";
  function sourceLink(block, page) {
    const href = escapeHtml(`outl://page/${page.slug}`);
    return `<div><a href="${href}" ${BLOCK_ATTRIBUTE}="${block.id}">${escapeHtml(page.title)}</a></div>`;
  }
  function sourceBlock(fields) {
    for (const html of fields) {
      const found = new RegExp(`${BLOCK_ATTRIBUTE}="([^"]+)"`).exec(html);
      if (found) return found[1];
    }
    return void 0;
  }

  // src/anki.ts
  var URL = "http://127.0.0.1:8765";
  var VERSION = 6;
  var TIMEOUT_MS = 1e4;
  var CHUNK = 100;
  var AnkiDown = class extends Error {
  };
  var AnkiRefused = class extends Error {
  };
  async function call(ctx, action, params) {
    const response = await ctx.net.fetch(URL, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ action, version: VERSION, params }),
      timeoutMs: TIMEOUT_MS
    });
    if (!response.ok) {
      const { error } = response;
      throw new AnkiDown(`${action}: ${error ?? `HTTP ${response.status}`}`);
    }
    let reply;
    try {
      reply = JSON.parse(await response.text());
    } catch {
      throw new AnkiDown(`${action}: the reply is not JSON`);
    }
    if (!isObject(reply) || !("result" in reply) || !("error" in reply)) {
      throw new AnkiDown(`${action}: the reply is not from AnkiConnect`);
    }
    if (reply.error !== null) {
      throw new AnkiRefused(`${action}: ${String(reply.error)}`);
    }
    return reply.result;
  }
  async function notesInfo(ctx, ids) {
    const notes = /* @__PURE__ */ new Map();
    for (let at = 0; at < ids.length; at += CHUNK) {
      const chunk = ids.slice(at, at + CHUNK);
      for (const raw of list(await call(ctx, "notesInfo", { notes: chunk }))) {
        const note = toNote(raw);
        if (note) notes.set(note.id, note);
      }
    }
    return notes;
  }
  async function linkedNotes(ctx) {
    const query = `"${BLOCK_ATTRIBUTE}"`;
    return list(await call(ctx, "findNotes", { query })).filter(isId);
  }
  async function fieldNames(ctx, noteType) {
    const names = await call(ctx, "modelFieldNames", { modelName: noteType });
    return list(names).map(String);
  }
  async function createDeck(ctx, deck) {
    await call(ctx, "createDeck", { deck });
  }
  async function addNote(ctx, deck, noteType, fields) {
    const id = await call(ctx, "addNote", {
      note: {
        deckName: deck,
        modelName: noteType,
        fields,
        options: { allowDuplicate: false }
      }
    });
    if (!isId(id)) throw new AnkiRefused("addNote: no note id in the reply");
    return id;
  }
  async function updateNoteFields(ctx, id, fields) {
    await call(ctx, "updateNoteFields", { note: { id, fields } });
  }
  function toNote(raw) {
    if (!isObject(raw) || !isId(raw.noteId) || !isObject(raw.fields)) return null;
    const fields = Object.entries(raw.fields).flatMap(
      ([name, field]) => isObject(field) ? [{ name, value: String(field.value), order: Number(field.order) }] : []
    ).sort((a, b) => a.order - b.order);
    return {
      id: raw.noteId,
      noteType: String(raw.modelName),
      fields: new Map(fields.map((f) => [f.name, f.value]))
    };
  }
  function list(result) {
    return Array.isArray(result) ? result : [];
  }
  function isId(value) {
    return Number.isSafeInteger(value) && value > 0;
  }
  function isObject(value) {
    return value !== null && typeof value === "object" && !Array.isArray(value);
  }

  // src/sync.ts
  var RUN_BUDGET_MS = 3e4;
  var NeedsAttention = class extends Error {
  };
  async function syncCards(ctx) {
    const config = readConfig(ctx);
    const cards = await collectCards(ctx, config);
    if (cards.length === 0) {
      ctx.log.info("Anki: no #card blocks to sync");
      return;
    }
    let notes;
    try {
      notes = await readNotes(ctx, cards);
    } catch (e) {
      if (e instanceof AnkiDown) {
        ctx.log.info(`Anki is not reachable, sync skipped (${e.message})`);
        return;
      }
      if (!(e instanceof AnkiRefused)) throw e;
      ctx.log.error(`Anki refused the sync (${e.message})`);
      ctx.ui.notify(`Anki refused the sync: ${e.message}`);
      return;
    }
    const count = { added: 0, updated: 0, relinked: 0, unchanged: 0 };
    const attention = [];
    const target = newTarget(ctx);
    let left = cards.length;
    const started = Date.now();
    for (const card of cards) {
      if (Date.now() - started > RUN_BUDGET_MS) break;
      try {
        count[await syncCard(ctx, card, notes, target, config)] += 1;
      } catch (e) {
        if (e instanceof AnkiDown) {
          ctx.log.warn(`Anki stopped answering (${e.message})`);
          break;
        }
        if (!(e instanceof NeedsAttention || e instanceof AnkiRefused)) throw e;
        attention.push(`"${shorten(card.title)}" on ${card.page}: ${e.message}`);
      }
      left -= 1;
    }
    report(ctx, count, attention, left);
  }
  async function readNotes(ctx, cards) {
    const named = /* @__PURE__ */ new Set();
    const shared = /* @__PURE__ */ new Set();
    for (const card of cards) {
      const id = noteId(card);
      if (id !== null) (named.has(id) ? shared : named).add(id);
    }
    const byId = await notesInfo(ctx, [...named]);
    const byBlock = /* @__PURE__ */ new Map();
    if (cards.some((card) => !byId.has(noteId(card) ?? 0))) {
      const others = (await linkedNotes(ctx)).filter((id) => !byId.has(id));
      for (const note of (await notesInfo(ctx, others)).values()) {
        const block = sourceBlock(note.fields.values());
        if (block === void 0) continue;
        byBlock.set(block, [...byBlock.get(block) ?? [], note]);
      }
    }
    return { byId, shared, byBlock };
  }
  async function syncCard(ctx, card, notes, target, config) {
    const noteType = card.cloze ? config.clozeNoteType : config.basicNoteType;
    const note = await findNote(ctx, card, notes);
    if (note === null) {
      const fields = cardFields(card, await target.fieldNames(noteType), noteType);
      await target.createDeck(card.deck);
      const id = await addNote(ctx, card.deck, noteType, Object.fromEntries(fields));
      void ctx.blocks.setProp(card.block, K.ankiId, String(id));
      return "added";
    }
    if (note.noteType.toLowerCase() !== noteType.toLowerCase()) {
      throw new NeedsAttention(
        `note ${note.id} is a "${note.noteType}" note and this card needs "${noteType}". Change the note type in Anki`
      );
    }
    const changed = cardFields(card, [...note.fields.keys()], noteType).filter(
      ([name, html]) => note.fields.get(name) !== html
    );
    if (changed.length > 0) {
      await updateNoteFields(ctx, note.id, Object.fromEntries(changed));
    }
    if (card.ankiId !== String(note.id)) {
      void ctx.blocks.setProp(card.block, K.ankiId, String(note.id));
      return "relinked";
    }
    return changed.length > 0 ? "updated" : "unchanged";
  }
  async function findNote(ctx, card, notes) {
    const id = noteId(card);
    const named = id === null ? void 0 : notes.byId.get(id);
    if (named !== void 0) {
      const source = sourceBlock(named.fields.values());
      if (source !== card.block && (notes.shared.has(named.id) || await holdsId(ctx, source, card.ankiId))) {
        throw new NeedsAttention(
          `another block has the same ${K.ankiId}. Remove the property from the copy`
        );
      }
      return named;
    }
    const [found, ...more] = notes.byBlock.get(card.block) ?? [];
    if (more.length > 0) {
      throw new NeedsAttention(
        `${more.length + 1} notes in Anki come from this block. Delete the ones you do not want`
      );
    }
    if (found === void 0 && card.ankiId !== "") {
      throw new NeedsAttention(
        `note ${card.ankiId} is not in the open Anki profile. Remove ${K.ankiId} to create it again`
      );
    }
    return found ?? null;
  }
  async function holdsId(ctx, source, ankiId) {
    const block = source === void 0 ? null : await ctx.blocks.get(source);
    if (block === null || prop(block.props, K.ankiId) !== ankiId) return false;
    return (await ctx.page.list()).some((page) => page.slug === block.page);
  }
  function noteId(card) {
    return /^[1-9]\d{0,15}$/.test(card.ankiId) ? Number(card.ankiId) : null;
  }
  function cardFields(card, names, noteType) {
    const [front, back] = names;
    if (front === void 0 || back === void 0) {
      throw new NeedsAttention(`note type "${noteType}" needs two fields`);
    }
    return [
      [front, card.front],
      [back, card.back]
    ];
  }
  function newTarget(ctx) {
    const once = (ask) => {
      const asked = /* @__PURE__ */ new Map();
      return (key) => {
        const answer = asked.get(key) ?? ask(key);
        asked.set(key, answer);
        return answer;
      };
    };
    return {
      fieldNames: once((noteType) => fieldNames(ctx, noteType)),
      createDeck: once((deck) => createDeck(ctx, deck))
    };
  }
  function report(ctx, count, attention, left) {
    for (const line of attention) ctx.log.warn(`Anki: ${line}`);
    const parts = [
      `${count.added} added`,
      `${count.updated} updated`,
      `${count.relinked} relinked`,
      `${count.unchanged} unchanged`
    ];
    if (attention.length > 0) parts.push(`${attention.length} to check`);
    if (left > 0) parts.push(`${left} left for the next sync`);
    const summary = `Anki: ${parts.filter((p) => !p.startsWith("0 ")).join(", ")}`;
    ctx.log.info(summary);
    if (count.added + count.updated + count.relinked + attention.length > 0) {
      ctx.ui.notify(attention.length > 0 ? `${summary}. ${attention[0]}` : summary);
    }
  }
  function shorten(text) {
    return text.replace(/\s+/g, " ").replace(/^(.{40}).+$/u, "$1\u2026");
  }

  // src/index.ts
  var LOCK_MS = 12e4;
  var index_default = definePlugin({
    activate(ctx) {
      let runningSince = null;
      ctx.commands.register("anki-sync", async () => {
        const now = Date.now();
        if (runningSince !== null && now - runningSince < LOCK_MS) {
          ctx.log.info("Anki: a sync is already running, skipped");
          return;
        }
        runningSince = now;
        try {
          await syncCards(ctx);
        } catch (e) {
          ctx.log.error(`Anki sync failed: ${String(e)}`);
          ctx.ui.notify(`Anki sync failed: ${String(e)}`);
        } finally {
          runningSince = null;
        }
      });
    }
  });
})();

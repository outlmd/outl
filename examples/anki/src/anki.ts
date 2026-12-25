/**
 * The AnkiConnect client: one JSON POST per action.
 *
 * A call can fail in four places, and each one is checked: the host refuses or
 * cannot connect, the HTTP status is not a success, the body is not an
 * AnkiConnect reply, or the reply carries an `error`. The first three mean
 * nobody useful is listening, so they end the run (`AnkiDown`). The last is
 * Anki's answer about one request (`AnkiRefused`).
 */

import type { PluginContext } from "@outl/plugin-sdk";
import { BLOCK_ATTRIBUTE } from "./cards";

type Net = Pick<PluginContext, "net">;

/** Hardcoded because it is also the `network:127.0.0.1` permission the user approved. */
const URL = "http://127.0.0.1:8765";
/** AnkiConnect's protocol version, the one that wraps every reply in `{ result, error }`. */
const VERSION = 6;
const TIMEOUT_MS = 10_000;
/** Notes per `notesInfo`: the host refuses a response over 8 MiB. */
const CHUNK = 100;

export class AnkiDown extends Error {}
export class AnkiRefused extends Error {}

export interface Note {
  /** The note id. A note's cards have ids of their own, which this plugin never uses. */
  id: number;
  noteType: string;
  /** Field name to HTML, in the note type's order. */
  fields: Map<string, string>;
}

async function call(
  ctx: Net,
  action: string,
  params: Record<string, unknown>,
): Promise<unknown> {
  const response = await ctx.net.fetch(URL, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ action, version: VERSION, params }),
    timeoutMs: TIMEOUT_MS,
  });
  if (!response.ok) {
    // `error` is set when there was no response at all; the SDK type leaves it out.
    const { error } = response as { error?: string };
    throw new AnkiDown(`${action}: ${error ?? `HTTP ${response.status}`}`);
  }
  let reply: unknown;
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

/** The notes that exist among `ids`, by id. AnkiConnect answers `{}` for one that does not. */
export async function notesInfo(
  ctx: Net,
  ids: readonly number[],
): Promise<Map<number, Note>> {
  const notes = new Map<number, Note>();
  for (let at = 0; at < ids.length; at += CHUNK) {
    const chunk = ids.slice(at, at + CHUNK);
    for (const raw of list(await call(ctx, "notesInfo", { notes: chunk }))) {
      const note = toNote(raw);
      if (note) notes.set(note.id, note);
    }
  }
  return notes;
}

/** The ids of every note that carries this plugin's link to a block. */
export async function linkedNotes(ctx: Net): Promise<number[]> {
  const query = `"${BLOCK_ATTRIBUTE}"`;
  return list(await call(ctx, "findNotes", { query })).filter(isId);
}

export async function fieldNames(ctx: Net, noteType: string): Promise<string[]> {
  const names = await call(ctx, "modelFieldNames", { modelName: noteType });
  return list(names).map(String);
}

/** Create a deck. A deck with that name already is left as it is. */
export async function createDeck(ctx: Net, deck: string): Promise<void> {
  await call(ctx, "createDeck", { deck });
}

/** Create a note and return its id. Anki refuses a second note with the same first field. */
export async function addNote(
  ctx: Net,
  deck: string,
  noteType: string,
  fields: Record<string, string>,
): Promise<number> {
  const id = await call(ctx, "addNote", {
    note: {
      deckName: deck,
      modelName: noteType,
      fields,
      options: { allowDuplicate: false },
    },
  });
  if (!isId(id)) throw new AnkiRefused("addNote: no note id in the reply");
  return id;
}

/** Replace the given fields. The note, its cards and their schedule stay. */
export async function updateNoteFields(
  ctx: Net,
  id: number,
  fields: Record<string, string>,
): Promise<void> {
  await call(ctx, "updateNoteFields", { note: { id, fields } });
}

function toNote(raw: unknown): Note | null {
  if (!isObject(raw) || !isId(raw.noteId) || !isObject(raw.fields)) return null;
  const fields = Object.entries(raw.fields)
    .flatMap(([name, field]) =>
      isObject(field)
        ? [{ name, value: String(field.value), order: Number(field.order) }]
        : [],
    )
    .sort((a, b) => a.order - b.order);
  return {
    id: raw.noteId,
    noteType: String(raw.modelName),
    fields: new Map(fields.map((f) => [f.name, f.value])),
  };
}

function list(result: unknown): unknown[] {
  return Array.isArray(result) ? result : [];
}

function isId(value: unknown): value is number {
  return Number.isSafeInteger(value) && (value as number) > 0;
}

function isObject(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

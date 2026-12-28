/**
 * One sync: read the cards, read the notes, write the difference.
 *
 * Nothing is remembered between runs. The block's `anki-id::` names its note,
 * and the note's source link names its block, so either side finds the other
 * when one of the two writes was lost. What cannot be matched for sure is left
 * alone on both sides and reported.
 */

import type { BlockId, PluginContext } from "@outl/plugin-sdk";
import {
  addNote,
  AnkiDown,
  AnkiRefused,
  createDeck,
  fieldNames,
  linkedNotes,
  notesInfo,
  updateNoteFields,
  type Note,
} from "./anki";
import { collectCards, sourceBlock, type Card } from "./cards";
import { K, prop, readConfig, type Config } from "./props";

/** A run that has written for this long leaves the rest to the next one: every other plugin waits on the same thread. */
export const RUN_BUDGET_MS = 30_000;

/** A card the plugin will not touch until somebody looks at it. */
class NeedsAttention extends Error {}

type Change = "added" | "updated" | "relinked" | "unchanged";

interface Notes {
  /** The notes an `anki-id::` names. */
  byId: Map<number, Note>;
  /** The ids more than one block names: a block was copied with its property. */
  shared: Set<number>;
  /** The other notes this plugin wrote, by the block they came from. */
  byBlock: Map<BlockId, Note[]>;
}

export async function syncCards(ctx: PluginContext): Promise<void> {
  const config = readConfig(ctx);
  const cards = await collectCards(ctx, config);
  if (cards.length === 0) {
    ctx.log.info("Anki: no #card blocks to sync");
    return;
  }

  let notes: Notes;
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
  const attention: string[] = [];
  const target = newTarget(ctx);
  let left = cards.length;
  // Counted from here: a workspace that is slow to read would never get to write.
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

/** The notes the cards name and, only when a card has no note yet, the ones it may have lost. */
async function readNotes(ctx: PluginContext, cards: readonly Card[]): Promise<Notes> {
  const named = new Set<number>();
  const shared = new Set<number>();
  for (const card of cards) {
    const id = noteId(card);
    if (id !== null) (named.has(id) ? shared : named).add(id);
  }
  const byId = await notesInfo(ctx, [...named]);
  const byBlock: Notes["byBlock"] = new Map();
  if (cards.some((card) => !byId.has(noteId(card) ?? 0))) {
    const others = (await linkedNotes(ctx)).filter((id) => !byId.has(id));
    for (const note of (await notesInfo(ctx, others)).values()) {
      const block = sourceBlock(note.fields.values());
      if (block === undefined) continue;
      byBlock.set(block, [...(byBlock.get(block) ?? []), note]);
    }
  }
  return { byId, shared, byBlock };
}

async function syncCard(
  ctx: PluginContext,
  card: Card,
  notes: Notes,
  target: Target,
  config: Config,
): Promise<Change> {
  const noteType = card.cloze ? config.clozeNoteType : config.basicNoteType;
  const note = await findNote(ctx, card, notes);

  if (note === null) {
    const fields = cardFields(card, await target.fieldNames(noteType), noteType);
    await target.createDeck(card.deck);
    const id = await addNote(ctx, card.deck, noteType, Object.fromEntries(fields));
    void ctx.blocks.setProp(card.block, K.ankiId, String(id));
    return "added";
  }

  // Anki finds a note type in any case, so the setting may be spelled another way.
  if (note.noteType.toLowerCase() !== noteType.toLowerCase()) {
    throw new NeedsAttention(
      `note ${note.id} is a "${note.noteType}" note and this card needs "${noteType}". Change the note type in Anki`,
    );
  }
  const changed = cardFields(card, [...note.fields.keys()], noteType).filter(
    ([name, html]) => note.fields.get(name) !== html,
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

/** The note a card already has, or `null` when it is safe to create one. */
async function findNote(
  ctx: PluginContext,
  card: Card,
  notes: Notes,
): Promise<Note | null> {
  const id = noteId(card);
  const named = id === null ? undefined : notes.byId.get(id);
  if (named !== undefined) {
    const source = sourceBlock(named.fields.values());
    if (
      source !== card.block &&
      (notes.shared.has(named.id) || (await holdsId(ctx, source, card.ankiId)))
    ) {
      throw new NeedsAttention(
        `another block has the same ${K.ankiId}. Remove the property from the copy`,
      );
    }
    return named;
  }
  const [found, ...more] = notes.byBlock.get(card.block) ?? [];
  if (more.length > 0) {
    throw new NeedsAttention(
      `${more.length + 1} notes in Anki come from this block. Delete the ones you do not want`,
    );
  }
  if (found === undefined && card.ankiId !== "") {
    throw new NeedsAttention(
      `note ${card.ankiId} is not in the open Anki profile. Remove ${K.ankiId} to create it again`,
    );
  }
  return found ?? null;
}

/**
 * Whether the block a note came from is still there with the note's id.
 *
 * It may not be a card any more, but the reviews are about its question, so a
 * copy must not take the note. A block that was moved by copy and paste leaves
 * no such block behind.
 */
async function holdsId(
  ctx: PluginContext,
  source: BlockId | undefined,
  ankiId: string,
): Promise<boolean> {
  const block = source === undefined ? null : await ctx.blocks.get(source);
  if (block === null || prop(block.props, K.ankiId) !== ankiId) return false;
  // A block in the trash has no page, and one on a deleted page names a page that is not listed.
  return (await ctx.page.list()).some((page) => page.slug === block.page);
}

/** `anki-id::` as a number, `null` when it is missing or is not a note id. */
function noteId(card: Card): number | null {
  return /^[1-9]\d{0,15}$/.test(card.ankiId) ? Number(card.ankiId) : null;
}

/** The two fields a card fills, by position: Anki translates their names, and Cloze calls its second one Back Extra. */
function cardFields(
  card: Card,
  names: readonly string[],
  noteType: string,
): Array<[string, string]> {
  const [front, back] = names;
  if (front === undefined || back === undefined) {
    throw new NeedsAttention(`note type "${noteType}" needs two fields`);
  }
  return [
    [front, card.front],
    [back, card.back],
  ];
}

interface Target {
  fieldNames(noteType: string): Promise<string[]>;
  createDeck(deck: string): Promise<void>;
}

/** What a new note needs in place, asked once per run however many cards share it. A refusal is remembered too. */
function newTarget(ctx: PluginContext): Target {
  const once = <T>(ask: (key: string) => Promise<T>) => {
    const asked = new Map<string, Promise<T>>();
    return (key: string): Promise<T> => {
      const answer = asked.get(key) ?? ask(key);
      asked.set(key, answer);
      return answer;
    };
  };
  return {
    fieldNames: once((noteType) => fieldNames(ctx, noteType)),
    createDeck: once((deck) => createDeck(ctx, deck)),
  };
}

/** Every line goes to the log. The toast is only for a run that changed something or needs the user. */
function report(
  ctx: PluginContext,
  count: Record<Change, number>,
  attention: readonly string[],
  left: number,
): void {
  for (const line of attention) ctx.log.warn(`Anki: ${line}`);
  const parts = [
    `${count.added} added`,
    `${count.updated} updated`,
    `${count.relinked} relinked`,
    `${count.unchanged} unchanged`,
  ];
  if (attention.length > 0) parts.push(`${attention.length} to check`);
  if (left > 0) parts.push(`${left} left for the next sync`);
  const summary = `Anki: ${parts.filter((p) => !p.startsWith("0 ")).join(", ")}`;
  ctx.log.info(summary);
  if (count.added + count.updated + count.relinked + attention.length > 0) {
    ctx.ui.notify(attention.length > 0 ? `${summary}. ${attention[0]}` : summary);
  }
}

function shorten(text: string): string {
  return text.replace(/\s+/g, " ").replace(/^(.{40}).+$/u, "$1…");
}

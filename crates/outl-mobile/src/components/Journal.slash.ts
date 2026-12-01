/**
 * `createSlashBranch(deps)` — the inline `/` menu on the phone, as the
 * first branch of the chip strip (`Journal.suggester.ts`).
 *
 * What it lists is not decided here: `@outl/shared/slash` owns the
 * universe and its order (`buildSlashUniverse`) and the ranking
 * (`rankSlashCommands`), the same functions the desktop's popup calls,
 * so `/date` is the first row for `date` on both. This file says how
 * the phone shows a row (a `kind: "command"` chip) and what a tap on
 * one does.
 *
 * It goes before emoji and ref, like the desktop's detection order.
 * `detectSlashContext` stands down inside an open `[[` / `((` (even for
 * `[[Read /`, after a space), so the ref branch still answers there.
 *
 * A pick runs in one of three ways:
 *
 * - **Text at the caret** (`@outl/insert`): `resolveInsertCommand`, then
 *   the reply is spliced over the `/token`. No commit, so the keyboard
 *   stays up and the user keeps typing.
 * - **The date picker** (an insert row with `picks_date`): handed to
 *   `deps.pickDate` with the token's context (`Journal.date-pick.ts`).
 * - **Everything else** (`/quote`, `/template`, `/upload`, a plugin, the
 *   phone's own actions): the token is removed, the block committed,
 *   and the command runs against the persisted text — the block id is
 *   captured first, because the commit leaves Insert.
 *
 * The universe is fetched once per edit session, not per keystroke
 * (invariant 15): `reset` drops it when Insert ends, so coming back
 * into the same block sees a template made in between. Each source
 * degrades to empty on failure so a plugin host that is down does not
 * take the inserts with it, and a universe with a failed source is
 * not kept, so the next `/` asks again.
 */
import {
  listActionSupport,
  listInsertCommands,
  listTemplates,
  pluginList,
  pluginRun,
  resolveInsertCommand,
} from "@outl/shared/api/commands";
import type { InsertCommandDto } from "@outl/shared/api/commands";
import type { PageView, PluginCommand, PluginRunReply } from "@outl/shared/api/types";
import {
  type SlashContext,
  applySlashContext,
  detectSlashContext,
} from "@outl/shared/autocomplete";
import {
  NATIVE_ACTION_PLUGIN_ID,
  NATIVE_INSERT_PLUGIN_ID,
  buildSlashUniverse,
  createNativeSlashOps,
  isDatePickRow,
  rankSlashCommands,
} from "@outl/shared/slash";

import {
  HIDE_MESSAGE,
  buildCommandShowMessage,
  parseCommandChip,
} from "../lib/native-suggester";
import { type SuggesterBranch, applyCompletion } from "./Journal.suggester";
import { type SlashActionHandlers, slashActionRows } from "./Journal.slash-actions";

/** Chips shown at once. The strip scrolls sideways, and past this the
 *  user is better served typing one more letter. */
const CHIP_LIMIT = 20;

export interface JournalSlashDeps {
  /** The block in Insert, or `null`. */
  editingId: () => string | null;
  setDraft: (value: string) => void;
  /** Flush the draft and leave Insert; `false` when the save failed. */
  commitEdit: () => Promise<boolean>;
  pageId: () => string | null;
  applyView: (view: PageView) => void;
  setError: (message: string) => void;
  withError: <T>(fn: () => Promise<T>) => Promise<T | undefined>;
  /** The OS file picker, attaching to block `id`. */
  attachFile: (id: string) => Promise<void>;
  /** Tell the user what a plugin run answered (`lib/plugin-reply.ts`). */
  pluginReply: (reply: PluginRunReply) => void;
  /** The phone's own commands (`Journal.slash-actions.ts`). */
  actions: SlashActionHandlers;
  /** Open the date picker for `command` over the token at `ctx`. */
  pickDate: (id: string, el: HTMLTextAreaElement, ctx: SlashContext, command: string) => void;
}

interface Universe {
  rows: PluginCommand[];
  inserts: InsertCommandDto[];
  actionKinds: Map<string, string>;
  /** A source failed and listed nothing, so this one is not kept. */
  partial: boolean;
}

/**
 * Replace the whole `/token` at `ctx` with `text`, caret after it. The
 * token runs to the end of the command name even past the caret, which
 * is `applySlashContext`'s rule; the splice span is derived from its
 * result so the two cannot disagree about what was removed.
 */
export function spliceSlash(
  el: HTMLTextAreaElement,
  setDraft: (value: string) => void,
  ctx: SlashContext,
  text: string,
): void {
  const result = applySlashContext(el.value, ctx, text);
  const end = ctx.openIndex + text.length + el.value.length - result.value.length;
  applyCompletion(el, setDraft, ctx.openIndex, end, result);
}

/**
 * Commit with the textarea read-only. `commitEdit` sends the draft it
 * read before its await and then unmounts the field, so a character
 * typed during a slow save would vanish with no word; read-only refuses
 * it instead. Released when the save fails and the field stays.
 */
export async function commitLocked(
  el: HTMLTextAreaElement,
  commitEdit: () => Promise<boolean>,
): Promise<boolean> {
  el.readOnly = true;
  try {
    return await commitEdit();
  } finally {
    el.readOnly = false;
  }
}

export function createSlashBranch(deps: JournalSlashDeps): SuggesterBranch {
  let cached: { id: string; universe: Promise<Universe> } | null = null;

  async function fetchUniverse(): Promise<Universe> {
    let failed = false;
    /** A source that failed lists nothing, rather than hiding the menu. */
    const orEmpty = <T>(p: Promise<T[]>, what: string): Promise<T[]> =>
      p.catch((e: unknown) => {
        console.warn(`slash menu: ${what} failed`, e);
        failed = true;
        return [];
      });
    const [inserts, templates, plugins, support] = await Promise.all([
      orEmpty(listInsertCommands(), "inserts"),
      orEmpty(listTemplates(), "templates"),
      orEmpty(pluginList(), "plugins"),
      orEmpty(listActionSupport(), "action support"),
    ]);
    const actions = slashActionRows(support, deps.actions);
    return {
      rows: buildSlashUniverse({
        inserts,
        templates,
        plugins,
        actions: actions.commands,
        datePicker: true,
      }),
      inserts,
      actionKinds: actions.kinds,
      partial: failed,
    };
  }

  function universeFor(id: string): Promise<Universe> {
    if (cached?.id !== id) {
      const entry = { id, universe: fetchUniverse() };
      cached = entry;
      void entry.universe.then((u) => {
        if (u.partial && cached === entry) cached = null;
      });
    }
    return cached.universe;
  }

  async function accept(el: HTMLTextAreaElement, pluginId: string, commandId: string) {
    const id = deps.editingId();
    if (!id) return;
    const universe = await universeFor(id);
    // Read the token off the live textarea, after the await: that is
    // the text the splice writes over.
    const ctx = detectSlashContext(el.value, el.selectionStart ?? 0);
    if (!ctx || deps.editingId() !== id) return;
    const cmd = { plugin_id: pluginId, command_id: commandId, title: "" };

    if (pluginId === NATIVE_INSERT_PLUGIN_ID) {
      if (isDatePickRow(cmd, universe.inserts)) {
        deps.pickDate(id, el, ctx, commandId);
        return;
      }
      const text = await deps.withError(() => resolveInsertCommand(commandId));
      if (text === undefined || deps.editingId() !== id) return;
      const live = detectSlashContext(el.value, el.selectionStart ?? 0);
      if (live) spliceSlash(el, deps.setDraft, live, text);
      return;
    }

    spliceSlash(el, deps.setDraft, ctx, "");
    if (!(await commitLocked(el, deps.commitEdit))) return;

    if (pluginId === NATIVE_ACTION_PLUGIN_ID) {
      const kind = universe.actionKinds.get(commandId) as keyof SlashActionHandlers;
      deps.actions[kind]?.(id);
      return;
    }
    const native = createNativeSlashOps({
      pageId: () => deps.pageId() ?? undefined,
      selectedBlockId: () => id,
      applyView: deps.applyView,
      handleError: <T>(p: Promise<T>) => deps.withError(() => p),
      setLastError: deps.setError,
      attachFile: () => deps.attachFile(id),
    });
    if (await native.run(pluginId, commandId)) return;
    const reply = await deps.withError(() => pluginRun(pluginId, commandId, deps.pageId()));
    if (reply) deps.pluginReply(reply);
  }

  return {
    detect(value, cursor) {
      const ctx = detectSlashContext(value, cursor);
      const id = deps.editingId();
      if (!ctx || !id) return null;
      return {
        key: `slash:${ctx.query}`,
        load: async () => {
          const ranked = rankSlashCommands((await universeFor(id)).rows, ctx.query);
          return ranked.length === 0
            ? HIDE_MESSAGE
            : buildCommandShowMessage(ranked.slice(0, CHIP_LIMIT));
        },
      };
    },
    pick(el, slug, kind) {
      if (kind !== "command") return false;
      const ids = parseCommandChip(slug);
      if (ids) void accept(el, ids[0], ids[1]);
      return true;
    },
    reset() {
      cached = null;
    },
  };
}

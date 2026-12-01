/**
 * `createDatePick(deps)` — the `/date` row of the `/` menu on the
 * phone: leave the block, pick a day on the calendar sheet, come back
 * into the block with `[[YYYY-MM-DD]]` at the caret.
 *
 * The sheet is the `<Calendar>` already mounted for day navigation,
 * routed by {@link calendarRoute}; a second calendar would be a second
 * grid to keep in step with `[calendar] week_start`. The link's text is
 * the catalog's (`resolveInsertCommand`), never formatted here.
 *
 * The block is **committed before the sheet opens**, explicitly: on iOS
 * a sheet over the page does not blur the textarea, so nothing else
 * would flush the draft, and the pick splices into the persisted text.
 * Coming back is `caretNav.openAt`, which enters Insert at a codepoint
 * offset; the link is written by the ordinary commit when the user
 * leaves the block again.
 *
 * The keyboard: a tap on a day arms it **before the first await**
 * (`lib/keyboard-keeper.ts`), since the textarea it returns to mounts
 * after a round-trip. Anything typed meanwhile goes in after the link,
 * and every path that does not reach `openAt` releases it, or the user
 * is left typing into an invisible field.
 *
 * Deps are accessors, never values: a destructured prop freezes at
 * first render in Solid, and the same rule governs a dependency object.
 */
import { createSignal } from "solid-js";

import { resolveInsertCommand } from "@outl/shared/api/commands";
import { DATE_PICK_NEEDS_TODAY } from "@outl/shared/date-picker";
import type { PageView } from "@outl/shared/api/types";
import { type SlashContext, insertText } from "@outl/shared/autocomplete";
import { findBlock, rawTextWithTodo } from "@outl/shared/outline";
import { charOffsetToUtf16Offset, utf16OffsetToCharOffset } from "@outl/shared/paste";

import { armKeyboard, releaseKeyboard, takeArmedText } from "../lib/keyboard-keeper";
import { commitLocked, spliceSlash } from "./Journal.slash";

export interface DatePickDeps {
  view: () => PageView | null;
  setDraft: (value: string) => void;
  /** Flush the draft and leave Insert; `false` when the save failed. */
  commitEdit: () => Promise<boolean>;
  /** Enter Insert on `id` seeded with `text`, caret at a codepoint. */
  openAt: (id: string, text: string, caretChars: number) => void;
  setError: (message: string) => void;
  /** The block in Insert, or `null`. A pick whose resolve comes back
   *  after the user entered another block is dropped, because `openAt`
   *  would replace that block's unsaved draft. */
  editingId: () => string | null;
  /** Close the navigation calendar, so only one sheet is up. */
  closeCalendar: () => void;
  /** The backend's journal day, `null` until it has answered. The
   *  sheet opens on it, so the picker refuses without it. */
  todaySlug: () => string | null;
}

interface Target {
  id: string;
  /** Where the token was, in codepoints of the committed text. */
  caret: number;
  command: string;
}

const codepoints = (s: string) => [...s].length;

export function createDatePick(deps: DatePickDeps) {
  const [target, setTarget] = createSignal<Target | null>(null);
  /** Bumped by every `begin`, so a resolve from an earlier pick that
   *  lands after a new one started is recognised as stale. */
  let generation = 0;

  /** The block's persisted text and the caret clamped into it. */
  function persisted(t: Target): { text: string; caret: number } | null {
    const node = findBlock(deps.view()?.outline ?? [], t.id);
    if (!node) return null;
    const text = rawTextWithTodo(node);
    return { text, caret: Math.min(t.caret, codepoints(text)) };
  }

  /** Remove the `/token`, commit, and open the sheet on today. The
   *  commit is locked, so nothing typed while it saves is dropped. */
  async function begin(id: string, el: HTMLTextAreaElement, ctx: SlashContext, command: string) {
    spliceSlash(el, deps.setDraft, ctx, "");
    // Same refusal as the desktop: a sheet with no today opens on 1970.
    if (!deps.todaySlug()) return deps.setError(DATE_PICK_NEEDS_TODAY);
    const caret = utf16OffsetToCharOffset(el.value, ctx.openIndex);
    if (!(await commitLocked(el, deps.commitEdit))) return;
    deps.closeCalendar();
    generation += 1;
    setTarget({ id, caret, command });
  }

  /** A day was tapped: insert its link and go back into the block. */
  async function pick(slug: string) {
    const t = target();
    if (!t) return;
    armKeyboard();
    setTarget(null);
    const mine = generation;
    let link: string;
    try {
      link = await resolveInsertCommand(t.command, slug);
    } catch (e) {
      releaseKeyboard();
      deps.setError(e instanceof Error ? e.message : String(e));
      return;
    }
    // The user moved on during the round-trip: into another block, or
    // into a second `/date`. Reopening this block now would replace
    // whatever they are typing, so the pick is dropped.
    if (mine !== generation || deps.editingId() !== null) {
      releaseKeyboard();
      return;
    }
    const base = persisted(t);
    if (!base) {
      releaseKeyboard();
      deps.setError("That block is gone, so the date was not inserted");
      return;
    }
    const snippet = link + takeArmedText();
    const next = insertText(base.text, charOffsetToUtf16Offset(base.text, base.caret), snippet);
    deps.openAt(t.id, next.value, base.caret + codepoints(snippet));
  }

  /** The sheet was dismissed: back into the block where the token was. */
  function cancel() {
    const t = target();
    if (!t) return;
    setTarget(null);
    const base = persisted(t);
    if (!base) return;
    armKeyboard();
    deps.openAt(t.id, base.text, base.caret);
  }

  return { open: () => target() !== null, begin, pick, cancel };
}

export type DatePick = ReturnType<typeof createDatePick>;

/** The navigation calendar's own state, as `Journal` holds it. */
export interface CalendarNav {
  open: () => boolean;
  close: () => void;
  pick: (slug: string) => void;
  /** The journal day on screen, highlighted while navigating. */
  selected: () => string | null;
}

/**
 * Props for the one mounted `<Calendar>`, routed between opening a day
 * and inserting one. Getters, so Solid keeps them reactive through the
 * JSX spread. Inserting highlights nothing but today, so the sheet
 * opens on today's month rather than the day being viewed.
 */
export function calendarRoute(pick: DatePick, nav: CalendarNav) {
  return {
    get open() {
      return nav.open() || pick.open();
    },
    get title() {
      return pick.open() ? "Insert a date" : undefined;
    },
    get selectedSlug() {
      return pick.open() ? null : nav.selected();
    },
    onClose: () => (pick.open() ? pick.cancel() : nav.close()),
    onPick: (slug: string) => (pick.open() ? void pick.pick(slug) : nav.pick(slug)),
  };
}

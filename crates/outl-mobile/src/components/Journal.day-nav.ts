/**
 * Moving between journal days, and knowing which one is today.
 *
 * Every way of changing day lands here: the title's ‹ › chevrons, the week
 * strip (tap and swipe), the calendar, the bottom bar's Journal tab,
 * and coming back to the app after a while. "Today" is the backend's
 * `today_slug`, re-read on every return to the foreground so a phone
 * left open past midnight agrees with the desktop about the date.
 *
 * Must be created from inside the `Journal` component body: it arms a
 * `visibilitychange` listener and its `onCleanup` needs that owner.
 */

import { createMemo, createSignal, onCleanup } from "solid-js";
import type { PageView } from "@outl/shared/api/types";
import { nextDay, openJournalFor, openTodayJournal, previousDay, todaySlug } from "@outl/shared/api/commands";
import { shouldWakeToToday } from "@outl/shared/journal";

import { haptic } from "../lib/haptics";
import { bringBackOpenDay, revealStreamDay, streamAnchor, streamReading } from "../lib/stream-anchor";

export interface DayNavDeps {
  view: () => PageView | null;
  editingId: () => string | null;
  /**
   * `Journal`'s **navigation** opener, never its plain `applyView`.
   *
   * Every path in this module is the user asking for a day, so each one
   * drops the view state that belonged to where they were — above all
   * the zoom. `jumpToday` is the case that makes the distinction
   * load-bearing: today's journal is often *already* the open page, so
   * an opener keyed on "did the slug change" leaves a zoom standing and
   * the Today button does nothing at all.
   */
  openView: (v: PageView) => void;
  withError: <T>(fn: () => Promise<T>) => Promise<T | undefined>;
}

export function createDayNav(deps: DayNavDeps) {
  const [today, setToday] = createSignal<string | null>(null);
  let disposed = false;
  let hiddenAt: number | null = null;
  let todayWhenHidden: string | null = null;

  async function refreshToday(): Promise<string | null> {
    try {
      const t = await todaySlug();
      if (!disposed) setToday(t);
      return t;
    } catch (e) {
      // The affordances that need it stay hidden until it resolves.
      console.warn("failed to resolve today's slug", e);
      return null;
    }
  }

  /** Show `next`, and scroll the stream back to it when it was already open. */
  function land(next: PageView) {
    deps.openView(next);
    revealStreamDay(next.page.slug);
  }

  async function open(slug: string) {
    haptic("light");
    const next = await deps.withError(() => openJournalFor(slug));
    if (next) land(next);
  }

  async function step(by: -1 | 1) {
    const cur = deps.view();
    if (!cur) return;
    // Off a journal there is no day to step from: anchor on today, as the
    // TUI and desktop do.
    if (cur.page.kind !== "journal") return dayFromToday(by);
    // From the day the header names, which in the stream is the one being
    // read: ‹ under "Thursday" has to mean Wednesday, not the open page's eve.
    const from = shownDay() ?? cur.page.slug;
    const slug = await deps.withError(() => (by < 0 ? previousDay(from) : nextDay(from)));
    if (slug) await open(slug);
  }

  /** One day either side of **today**, whatever page is open.
   *  `step` walks from the open journal, which on a 2020 page means
   *  2020 — `/yesterday` has to mean yesterday there too. */
  async function dayFromToday(by: -1 | 1) {
    const anchor = today() ?? (await refreshToday());
    if (!anchor) return;
    const slug = await deps.withError(() =>
      by < 0 ? previousDay(anchor) : nextDay(anchor),
    );
    if (slug) await open(slug);
  }

  async function jumpToday() {
    haptic("light");
    const next = await deps.withError(openTodayJournal);
    if (next) land(next);
  }

  /**
   * The day the chrome names: the journal header's title and the day the
   * week strip highlights. `null` off a journal, which hides the strip.
   *
   * With the journal stream mounted it is the day being read
   * (`streamReading`), not the open page: scrolling into Thursday has to
   * say Thursday, because the stream draws no heading of its own.
   *
   * Before the first reply lands this is today's slug, because that is
   * knowable without the workspace: `today_slug` is pure date math, it
   * takes no lock, and a cold start always opens today. Holding the strip
   * back until the outline arrived only bought a layout shift under the
   * user's thumb (`UX.md` → Never block a keystroke: a load state belongs
   * to the section whose own content is missing).
   */
  const shownDay = createMemo(() => {
    const v = deps.view();
    if (!v) return today();
    return v.page.kind === "journal" ? (streamReading() ?? v.page.slug) : null;
  });

  void refreshToday();
  if (typeof document !== "undefined") {
    const onVisibility = () => {
      if (document.visibilityState !== "visible") {
        hiddenAt = Date.now();
        todayWhenHidden = today();
        return;
      }
      const away = hiddenAt === null ? 0 : Date.now() - hiddenAt;
      hiddenAt = null;
      void refreshToday().then((t) => {
        if (!t || disposed) return;
        const wake = shouldWakeToToday({
          lastSeenToday: todayWhenHidden,
          today: t,
          // With the stream mounted, the anchor is the day "being on": a
          // preview the reader tapped into does not make today "elsewhere".
          currentSlug: streamAnchor() ?? deps.view()?.page.slug ?? null,
          hiddenForMs: away,
          editing: deps.editingId() !== null,
        });
        if (wake) void jumpToday();
      });
    };
    document.addEventListener("visibilitychange", onVisibility);
    onCleanup(() => document.removeEventListener("visibilitychange", onVisibility));
  }
  onCleanup(() => {
    disposed = true;
  });

  return {
    /** Today's slug, or `null` until the backend answers. */
    today,
    shownDay,
    prevDay: () => step(-1),
    nextDay: () => step(1),
    yesterday: () => dayFromToday(-1),
    tomorrow: () => dayFromToday(1),
    jumpToday,
    /** Open a day; `open_journal_for` creates it, so any date lands. */
    pickDay: open,
    /** Before an action on the open page: scroll the stream back to it (`bringBackOpenDay`). */
    showOpenDay: () => {
      const v = deps.view();
      if (v) bringBackOpenDay(v.page.slug);
    },
  };
}

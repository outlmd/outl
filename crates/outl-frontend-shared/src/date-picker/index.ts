/**
 * The arithmetic behind the `/date` picker: where the cursor goes on a
 * key, and which days a month's grid shows.
 *
 * Declared mirror of `outl_actions::date_picker`. Both run
 * `crates/outl-actions/tests/fixtures/date_picker_cases.json`, because
 * the month step is where the two languages disagree by default:
 * chrono clamps January 31st + 1 month to February's last day, while a
 * `Date` rolls over into March.
 *
 * What a picked day *inserts* is not here: the client hands the slug to
 * `resolveInsertCommand`, and `outl_actions::insert` owns the
 * `[[YYYY-MM-DD]]` text. "Today" is a parameter, never read here: a
 * client passes the backend's `todaySlug`, so the picker opens on the
 * user's journal day rather than the machine's.
 *
 * No key map lives here. Which key means which move is chrome, and each
 * client keeps its own (keybindings do not enter this library).
 */
import {
  daysInMonth,
  formatJournalSlug,
  parseJournalSlug,
  weekStartIndex,
  type WeekStart,
} from "../journal";

/** One move of the picker's cursor. Mirrors `outl_actions::date_picker::PickMove`. */
export type PickMove =
  /** This many days, either way: ±1 for a day, ±7 for a week. */
  | { kind: "days"; by: number }
  /** This many calendar months, the day clamped to the target month's last day. */
  | { kind: "months"; by: number }
  /** Jump to the day the caller says is today. */
  | { kind: "today" };

/**
 * A UTC `Date` for a calendar day. `setUTCFullYear` instead of
 * `Date.UTC`, which maps years 0-99 onto the 1900s; UTC instead of
 * local time, so a daylight-saving change never adds or drops a day.
 */
function utcDay(year: number, monthIndex: number, day: number): Date {
  const d = new Date(0);
  d.setUTCFullYear(year, monthIndex, day);
  return d;
}

function slugOf(d: Date): string {
  return formatJournalSlug(d.getUTCFullYear(), d.getUTCMonth(), d.getUTCDate());
}

/**
 * The cursor after `move`, as a journal slug.
 *
 * A `slug` that is not a day answers itself unchanged, the same "stay
 * put" the Rust side gives a move past chrono's range.
 */
export function stepSlug(slug: string, move: PickMove, todaySlug: string): string {
  if (move.kind === "today") return todaySlug;
  const p = parseJournalSlug(slug);
  if (!p) return slug;
  if (move.kind === "days") return slugOf(utcDay(p.year, p.monthIndex, p.day + move.by));
  const target = utcDay(p.year, p.monthIndex + move.by, 1);
  const year = target.getUTCFullYear();
  const monthIndex = target.getUTCMonth();
  return formatJournalSlug(year, monthIndex, Math.min(p.day, daysInMonth(year, monthIndex)));
}

/**
 * The weeks of `(year, monthIndex)` (0-based), each row starting on
 * `weekStart`. Days outside the month are `null`, and the grid is whole
 * weeks: as many rows as the month needs (four to six), never padded
 * to six. A month that does not exist is an empty grid.
 */
export function monthGrid(
  year: number,
  monthIndex: number,
  weekStart: WeekStart,
): (string | null)[][] {
  if (!Number.isInteger(monthIndex) || monthIndex < 0 || monthIndex > 11) return [];
  const lead = weekStartIndex(utcDay(year, monthIndex, 1).getUTCDay(), weekStart);
  const cells: (string | null)[] = Array(lead).fill(null);
  const days = daysInMonth(year, monthIndex);
  for (let d = 1; d <= days; d++) cells.push(formatJournalSlug(year, monthIndex, d));
  while (cells.length % 7 !== 0) cells.push(null);
  const rows: (string | null)[][] = [];
  for (let i = 0; i < cells.length; i += 7) rows.push(cells.slice(i, i + 7));
  return rows;
}

/**
 * What a client says when `/date` is accepted before the backend has
 * answered which day is today. The picker opens on today and never on
 * the machine clock, so it refuses rather than open on a guess. One
 * sentence for both GUI clients.
 */
export const DATE_PICK_NEEDS_TODAY =
  "The date picker needs today's date, which has not loaded yet";

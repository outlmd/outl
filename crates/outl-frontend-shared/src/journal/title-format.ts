/**
 * How a journal's date is **shown**, from `[calendar] journal_title_format`.
 *
 * A declared mirror of `outl_actions::journal_title_format` (the formatter
 * half), pinned by `crates/outl-actions/tests/fixtures/journal_title_cases.json`.
 * Display only: the slug, the file name and the stored `[[YYYY-MM-DD]]` ref
 * never change, only the label drawn for them.
 *
 * The backend validates the pattern and sends `null` for an unset or invalid
 * one, so nothing here validates: an unknown letter is drawn as written
 * instead of failing a render.
 *
 * `./index` imports this module and this module imports its name tables from
 * `./index`. That is safe because every use is inside a function body, never
 * at module load.
 */
import { createSignal } from "solid-js";

import { formatJournalSlug, journalSlugToDate, MONTH_NAMES, WEEKDAY_NAMES } from "./index";

type Token =
  | { kind: "year" | "monthLong" | "monthShort" | "monthPadded" | "monthPlain" }
  | { kind: "dayPadded" | "dayPlain" | "dayOrdinal" }
  | { kind: "weekdayLong" | "weekdayShort" }
  | { kind: "literal"; text: string };

/** Longest first, so `MMMM` is never read as `MMM` + `M`. Same order as Rust. */
const TOKENS: ReadonlyArray<readonly [string, Token]> = [
  ["yyyy", { kind: "year" }],
  ["YYYY", { kind: "year" }],
  ["MMMM", { kind: "monthLong" }],
  ["EEEE", { kind: "weekdayLong" }],
  ["MMM", { kind: "monthShort" }],
  ["EEE", { kind: "weekdayShort" }],
  ["MM", { kind: "monthPadded" }],
  ["dd", { kind: "dayPadded" }],
  ["DD", { kind: "dayPadded" }],
  ["do", { kind: "dayOrdinal" }],
  ["Do", { kind: "dayOrdinal" }],
  ["M", { kind: "monthPlain" }],
  ["d", { kind: "dayPlain" }],
  ["D", { kind: "dayPlain" }],
  ["E", { kind: "weekdayShort" }],
];

const ASCII_LETTER = /[A-Za-z]/;

function tokenize(pattern: string): Token[] {
  const tokens: Token[] = [];
  let lit = "";
  const flush = () => {
    if (lit) tokens.push({ kind: "literal", text: lit });
    lit = "";
  };
  let i = 0;
  while (i < pattern.length) {
    const c = pattern[i];
    if (c === "'") {
      if (pattern[i + 1] === "'") {
        lit += "'";
        i += 2;
        continue;
      }
      // Quoted run: `''` inside it is one quote; an unclosed one runs to the end.
      i += 1;
      while (i < pattern.length) {
        if (pattern[i] === "'") {
          if (pattern[i + 1] === "'") {
            lit += "'";
            i += 2;
            continue;
          }
          i += 1;
          break;
        }
        lit += pattern[i];
        i += 1;
      }
    } else if (ASCII_LETTER.test(c)) {
      const hit = TOKENS.find(([name]) => pattern.startsWith(name, i));
      if (!hit) {
        lit += c;
        i += 1;
        continue;
      }
      flush();
      tokens.push(hit[1]);
      i += hit[0].length;
    } else {
      // Iterate by code point so an astral literal is copied whole.
      const cp = pattern.codePointAt(i) ?? 0;
      const ch = String.fromCodePoint(cp);
      lit += ch;
      i += ch.length;
    }
  }
  flush();
  return tokens;
}

const pad2 = (n: number) => String(n).padStart(2, "0");

/** `1st`, `2nd`, `3rd`, `4th`, `11th`, `12th`, `13th`, `21st`, ... */
function ordinalSuffix(day: number): string {
  const tens = day % 100;
  if (tens >= 11 && tens <= 13) return "th";
  switch (day % 10) {
    case 1:
      return "st";
    case 2:
      return "nd";
    case 3:
      return "rd";
    default:
      return "th";
  }
}

function render(token: Token, date: Date): string {
  switch (token.kind) {
    case "year":
      return String(date.getFullYear()).padStart(4, "0");
    case "monthLong":
      return MONTH_NAMES[date.getMonth()];
    case "monthShort":
      return MONTH_NAMES[date.getMonth()].slice(0, 3);
    case "monthPadded":
      return pad2(date.getMonth() + 1);
    case "monthPlain":
      return String(date.getMonth() + 1);
    case "dayPadded":
      return pad2(date.getDate());
    case "dayPlain":
      return String(date.getDate());
    case "dayOrdinal":
      return `${date.getDate()}${ordinalSuffix(date.getDate())}`;
    case "weekdayLong":
      return WEEKDAY_NAMES[date.getDay()];
    case "weekdayShort":
      return WEEKDAY_NAMES[date.getDay()].slice(0, 3);
    case "literal":
      return token.text;
  }
}

/** `date` (local time) rendered with an already validated `pattern`. */
export function formatJournalTitle(pattern: string, date: Date): string {
  return tokenize(pattern)
    .map((t) => render(t, date))
    .join("");
}

/**
 * The patterns a settings screen offers as one-tap choices, in the order it
 * shows them. `""` is "unset", which keeps `YYYY-MM-DD`.
 *
 * A declared mirror of `outl_actions::JOURNAL_TITLE_PRESETS`: both sides
 * read the `presets` list in `journal_title_cases.json`, and the Rust test
 * also proves each one parses, so a chip can never offer a pattern Save
 * would refuse.
 */
export const JOURNAL_TITLE_PRESETS: readonly string[] = [
  "",
  "MMM do, yyyy",
  "MMMM d, yyyy",
  "EEEE, MMM d, yyyy",
  "dd/MM/yyyy",
];

const [format, setFormat] = createSignal<string | null>(null);

/** The one `[calendar] journal_title_format` every journal label reads. `null` = unset. */
export function journalTitleFormat(): string | null {
  return format();
}

/** Only a non-empty string sets a format; anything else clears it. */
export function setJournalTitleFormat(value: unknown): void {
  setFormat(typeof value === "string" && value.length > 0 ? value : null);
}

/**
 * The slug's date drawn with the configured format, or `null` when no format
 * is set or `slug` is not a canonical `YYYY-MM-DD` naming a real calendar day
 * (so `2026-02-30` and `2026-1-5` stay untouched).
 */
export function journalDateLabel(slug: string): string | null {
  const pattern = format();
  if (!pattern) return null;
  const date = journalSlugToDate(slug);
  if (!date) return null;
  // Strict: `2026-02-30` rolls into March and `0050-..` into 1950, and
  // neither re-formats to the slug it came from.
  const again = formatJournalSlug(date.getFullYear(), date.getMonth(), date.getDate());
  if (again !== slug) return null;
  return formatJournalTitle(pattern, date);
}

/**
 * The text to draw for a `[[target]]`: the formatted date when a format is set
 * and `target` is a real journal slug, else `target` as written. The ref
 * itself (`data-outl-ref`, click payload) stays the slug.
 */
export function journalRefLabel(target: string): string {
  return journalDateLabel(target) ?? target;
}

/**
 * The page property band's logic: what the collapsed summary line
 * says, what a display hint means, and whether the band is open.
 *
 * **Display only.** Every property stays a `key:: value` string; a hint
 * changes how a value is drawn, never what is stored or written. Which
 * keys are visible at all is `propertyChips`'s decision
 * (`@outl/shared/markdown`) and this file starts from it rather than
 * keeping a second list of internal keys.
 */

import { createSignal, type Accessor } from "solid-js";

import { propertyChips } from "@outl/shared/markdown";

/** How a value is drawn. `plain` is everything without a hint. */
export type PropertyHint = "tags" | "url" | "draft" | "plain";

/** One entry of the summary line. The line shows `label`; `key` is for hover / a11y. */
export interface SummaryItem {
  key: string;
  label: string;
}

export interface PropertySummary {
  items: SummaryItem[];
  /** Visible properties that did not fit in `items`. */
  overflow: number;
}

/**
 * Declared mirror of `outl_md::index::is_truthy` (private there): the
 * same `true` / `yes` / `1` / `on` set `pinned::` is read with, trimmed
 * and case-insensitive. Pinned by a table in the test.
 */
export function isTruthyValue(value: string): boolean {
  return ["true", "yes", "1", "on"].includes(value.trim().toLowerCase());
}

/**
 * Split a `tags::` value into its tags, for display only.
 *
 * A comma or whitespace separates, as in
 * `outl_actions::merge_pages::props::tag_entries`: outl's own importers
 * write `tags:: #book #fiction` (`outl_md::frontmatter`, the Logseq DB
 * adapter), hand-written pages often use `a, b`. Unlike that reader,
 * nothing inside `[[…]]` separates, so `[[Multi Word, Page]]` stays one
 * tag. Trimmed, empties dropped.
 */
export function splitTags(value: string): string[] {
  const out: string[] = [];
  let depth = 0;
  let current = "";
  for (let i = 0; i < value.length; i++) {
    if (value.startsWith("[[", i)) {
      depth++;
      current += "[[";
      i++;
    } else if (value.startsWith("]]", i) && depth > 0) {
      depth--;
      current += "]]";
      i++;
    } else if ((value[i] === "," || /\s/.test(value[i])) && depth === 0) {
      out.push(current);
      current = "";
    } else {
      current += value[i];
    }
  }
  out.push(current);
  return out.map((t) => t.trim()).filter((t) => t !== "");
}

export function propertyHint(key: string, value: string): PropertyHint {
  switch (key.toLowerCase()) {
    case "tags":
      return "tags";
    case "url":
      return "url";
    case "draft":
      return isTruthyValue(value) ? "draft" : "plain";
    default:
      return "plain";
  }
}

/** Keys the summary leads with, in this order; the rest keep the backend's. */
const LEAD_KEYS = ["date", "url", "tags"];

function summaryLabel(key: string, value: string): string {
  if (key.toLowerCase() !== "tags") return value;
  const n = splitTags(value).length;
  return `${n} ${n === 1 ? "tag" : "tags"}`;
}

/**
 * The one-line readout: at most `limit` values, then a count of the rest.
 *
 * Omitted from the summary only — they still appear in the expanded
 * form — a `draft` that is not truthy, a `title` that merely copies
 * the page heading, and a bare `key::` (an empty value, or `tags::`
 * holding no tag), which would read as a blank slot or `0 tags`.
 */
export function pagePropertySummary(
  properties: ReadonlyArray<readonly [string, string]> | undefined,
  pageTitle: string,
  limit = 3,
): PropertySummary {
  const heading = pageTitle.trim().toLowerCase();
  const shown = propertyChips(properties).filter((chip) => {
    const key = chip.key.toLowerCase();
    if (key === "tags") return splitTags(chip.value).length > 0;
    if (chip.value.trim() === "") return false;
    if (key === "draft") return isTruthyValue(chip.value);
    if (key === "title") return chip.value.trim().toLowerCase() !== heading;
    return true;
  });
  const rank = (key: string) => {
    const i = LEAD_KEYS.indexOf(key.toLowerCase());
    return i === -1 ? LEAD_KEYS.length : i;
  };
  // `sort` is stable, so the unranked keep the backend's alpha order.
  const ordered = [...shown].sort((a, b) => rank(a.key) - rank(b.key));
  return {
    items: ordered
      .slice(0, limit)
      .map((c) => ({ key: c.key, label: summaryLabel(c.key, c.value) })),
    overflow: Math.max(0, ordered.length - limit),
  };
}

/** localStorage key: this device's choice, like focus mode. Not an `Op`. */
export const BAND_KEY = "outl.page-props-expanded";

type Store = Pick<Storage, "getItem" | "setItem">;

function safeStore(): Store | null {
  try {
    return typeof localStorage === "undefined" ? null : localStorage;
  } catch {
    return null;
  }
}

export interface BandPreference {
  expanded: Accessor<boolean>;
  set: (next: boolean) => void;
  toggle: () => void;
}

/**
 * Expanded vs collapsed, remembered on this device.
 *
 * A view preference, not state that converges between devices, so it
 * stays out of the op log (root `CLAUDE.md` invariant 7 does not apply)
 * — the same call focus mode makes. A full or locked storage costs
 * persistence, never the toggle.
 */
export function createBandPreference(store: Store | null = safeStore()): BandPreference {
  let initial = false;
  try {
    initial = store?.getItem(BAND_KEY) === "on";
  } catch {
    // Locked storage: start collapsed.
  }
  const [expanded, setExpanded] = createSignal(initial);
  const set = (next: boolean) => {
    setExpanded(next);
    try {
      store?.setItem(BAND_KEY, next ? "on" : "off");
    } catch {
      // Persistence only.
    }
  };
  return { expanded, set, toggle: () => set(!expanded()) };
}

let shared: BandPreference | undefined;

/** The one preference a window has, so every page reads the same signal. */
export function pagePropertyBand(): BandPreference {
  shared ??= createBandPreference();
  return shared;
}

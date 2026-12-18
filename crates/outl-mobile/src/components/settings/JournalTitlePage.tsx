/**
 * "Journal Title" subpage: how a journal day is named on screen.
 *
 * Display only: files and refs keep `YYYY-MM-DD`. Saving is **not**
 * optimistic. The backend validates the pattern, so the checkmark and the
 * app-wide label move only after it accepted one, and a refusal is said
 * right here, beside the field that caused it.
 */

import { Show, createEffect, createSignal, type JSX } from "solid-js";
import {
  JOURNAL_TITLE_PRESETS,
  formatJournalTitle,
  journalTitleFormat,
  setJournalTitleFormat,
} from "@outl/shared/journal";

import { saveJournalTitleFormat } from "../../lib/api";
import { haptic } from "../../lib/haptics";
import { CheckRow, InsetGroup } from "./ios-list";

/** `pattern` drawn for `date`; the live preview must never take the page down. */
function preview(pattern: string, date: Date): string {
  if (pattern === "") return "YYYY-MM-DD";
  try {
    return formatJournalTitle(pattern, date);
  } catch {
    return "";
  }
}

export function JournalTitlePage(props: {
  /** The pattern the config held at the last read (trimmed). `""` is unset. */
  saved: string;
  onSaved: (pattern: string) => void;
}): JSX.Element {
  const today = new Date();
  const [draft, setDraft] = createSignal(props.saved);
  const [error, setError] = createSignal<string | null>(null);

  // A read that lands after the page opened must reach the field.
  createEffect(() => setDraft(props.saved));

  async function save(raw: string) {
    const next = raw.trim();
    if (next === props.saved) return;
    try {
      const checked = await saveJournalTitleFormat(next);
      setJournalTitleFormat(checked);
      props.onSaved(next);
      setError(null);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  }

  /** The stored pattern is set but the boot check dropped it. */
  const rejected = () =>
    props.saved !== "" && draft().trim() === props.saved && journalTitleFormat() === null;

  return (
    <>
      <InsetGroup
        radiogroup="Journal Title"
        footer="Display only. Files and links keep YYYY-MM-DD."
      >
        {JOURNAL_TITLE_PRESETS.map((pattern) => (
          <CheckRow
            label={pattern === "" ? "Default" : preview(pattern, today)}
            detail={pattern === "" ? "YYYY-MM-DD" : pattern}
            checked={props.saved === pattern}
            onSelect={() => {
              haptic("selection");
              void save(pattern);
            }}
          />
        ))}
      </InsetGroup>

      <InsetGroup
        header="Custom"
        footer={
          <Show when={error() || rejected()}>
            <Show
              when={error()}
              fallback={
                <span role="status" class="block text-(--color-outl-fg)">
                  Not a valid pattern, showing YYYY-MM-DD.
                </span>
              }
            >
              {(msg) => (
                <span role="alert" class="block text-(--color-outl-fg)">
                  {msg()}
                </span>
              )}
            </Show>
          </Show>
        }
      >
        <div class="flex min-h-11 items-center px-4">
          <input
            type="text"
            aria-label="Journal title format"
            placeholder="YYYY-MM-DD"
            autocapitalize="off"
            autocorrect="off"
            spellcheck={false}
            value={draft()}
            onInput={(e) => setDraft(e.currentTarget.value)}
            onChange={(e) => void save(e.currentTarget.value)}
            class="w-full bg-transparent py-2 font-mono text-body text-(--color-outl-fg) outline-none placeholder:text-(--color-outl-fg-dim)"
          />
        </div>
        <div class="ml-4 flex min-h-11 items-center justify-between gap-3 border-t border-(--color-outl-border)/40 py-2 pr-4">
          <span class="text-body text-(--color-outl-fg-dim)">Preview</span>
          <span class="min-w-0 truncate text-body text-(--color-outl-fg)">
            {preview(draft().trim(), today)}
          </span>
        </div>
      </InsetGroup>
    </>
  );
}

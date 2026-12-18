import { For, Show, type JSX } from "solid-js";

import {
  JOURNAL_TITLE_PRESETS,
  formatJournalTitle,
} from "@outl/shared/journal";
import { setStreamEnabled, streamEnabled } from "@outl/shared/journal-stream";

import { CARET_FIELD_CLASS, CaretField, FIELD_CLASS, Segmented, SettingsCard, SettingsRow, Toggle } from "./controls";
import type { SettingsState } from "./settings-state";

const WEEK_START = [
  { value: "", label: "Auto" },
  { value: "monday", label: "Monday" },
  { value: "sunday", label: "Sunday" },
] as const;

const TZ_LIST_ID = "settings-timezones";

/** IANA names for the datalist, or none where the runtime cannot list them. */
function timezoneNames(): string[] {
  const list = (Intl as unknown as { supportedValuesOf?: (k: string) => string[] }).supportedValuesOf;
  try {
    return list ? list("timeZone") : [];
  } catch {
    return [];
  }
}

function osTimezone(): string {
  return Intl.DateTimeFormat().resolvedOptions().timeZone ?? "";
}

export function JournalPane(props: { s: SettingsState }): JSX.Element {
  const d = () => props.s.draft()!;
  const format = () => d().journal_title_format ?? "";
  const preview = () =>
    formatJournalTitle(format().trim() === "" ? "yyyy-MM-dd" : format().trim(), new Date());
  const zones = timezoneNames();
  return (
    <>
      <SettingsCard>
        <SettingsRow
          title="Continuous journal"
          hint="Scroll past the end of a day to read earlier days. This device only, applies immediately."
        >
          <Toggle
            label="Continuous journal"
            checked={streamEnabled()}
            onChange={(on) => setStreamEnabled(on)}
          />
        </SettingsRow>
        <SettingsRow
          title="Journal title format"
          for="settings-journal-title-format"
          stacked
          hint={
            <>
              Display pattern for journal headers and{" "}
              <code class="font-mono">[[YYYY-MM-DD]]</code> refs. Files stay{" "}
              <code class="font-mono">journals/YYYY-MM-DD.md</code>.
            </>
          }
        >
          <div class="flex items-center gap-3">
            <input
              id="settings-journal-title-format"
              type="text"
              aria-label="Journal title format"
              placeholder="YYYY-MM-DD"
              value={format()}
              onInput={(e) => props.s.patch({ journal_title_format: e.currentTarget.value })}
              class={`${FIELD_CLASS} min-w-0 flex-1 font-mono`}
            />
            <div class="shrink-0 rounded-md border border-(--color-selected)/40 bg-(--color-selected)/10 px-3 py-1.5 text-chrome">
              Preview: <span class="font-semibold">{preview()}</span>
            </div>
          </div>
          <div class="mt-3 flex flex-wrap gap-1.5">
            <For each={JOURNAL_TITLE_PRESETS}>
              {(preset) => (
                <button
                  type="button"
                  aria-pressed={format() === preset}
                  title={preset === "" ? "Default (YYYY-MM-DD)" : undefined}
                  onClick={() => props.s.patch({ journal_title_format: preset })}
                  class="whitespace-nowrap rounded-md border px-2 py-1 text-chrome-secondary"
                  classList={{
                    "border-(--color-selected) bg-(--color-selected)/15": format() === preset,
                    "border-(--color-outl-fg)/15 text-(--color-outl-fg-dim) hover:text-(--color-outl-fg)":
                      format() !== preset,
                  }}
                >
                  {preset === "" ? "Default" : preset}
                </button>
              )}
            </For>
          </div>
          <Show when={props.s.titleFormatRejected()}>
            <div class="mt-3 text-chrome-secondary" role="status">
              Not a valid pattern, showing YYYY-MM-DD.
            </div>
          </Show>
        </SettingsRow>
      </SettingsCard>
      <SettingsCard>
        <SettingsRow
          title="Week starts on"
          hint="First column in the mini-calendar and the date picker. Auto keeps each one's usual first day."
        >
          <Segmented
            label="Week starts on"
            value={(d().week_start ?? "") as "" | "monday" | "sunday"}
            options={WEEK_START}
            onChange={(week_start) => props.s.patch({ week_start })}
          />
        </SettingsRow>
        <SettingsRow
          title="Timezone"
          for="settings-timezone"
          hint="IANA timezone for deciding today's journal day. Applies the next time outl opens."
        >
          <CaretField>
            <input
              id="settings-timezone"
              type="text"
              list={zones.length > 0 ? TZ_LIST_ID : undefined}
              placeholder={osTimezone() || "Follow the OS"}
              value={d().timezone ?? ""}
              onInput={(e) => props.s.patch({ timezone: e.currentTarget.value })}
              class={`${FIELD_CLASS} ${CARET_FIELD_CLASS} w-56 font-mono placeholder:text-(--color-outl-fg-dim)`}
            />
          </CaretField>
          <Show when={zones.length > 0}>
            <datalist id={TZ_LIST_ID}>
              <For each={zones}>{(z) => <option value={z} />}</For>
            </datalist>
          </Show>
        </SettingsRow>
      </SettingsCard>
    </>
  );
}

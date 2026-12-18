import { Show, type JSX } from "solid-js";

import { CRASH_REPORTS_SETTING } from "@outl/shared/onboarding";

import { SettingsCard, SettingsRow, Toggle } from "./controls";
import type { SettingsState } from "./settings-state";

/**
 * Privacy (RFC 0377). Reporting is on by default, so this pane is the
 * disclosure the opt-out footing rests on, not a preference among others.
 * The copy is `@outl/shared/onboarding`'s: mobile renders the same
 * sentences, and three of outl's privacy declarations go to an app store,
 * so a client must not phrase it.
 */
export function PrivacyPane(props: { s: SettingsState }): JSX.Element {
  return (
    <>
      <SettingsCard>
        <SettingsRow
          title={CRASH_REPORTS_SETTING.title}
          // An off switch is a claim, and on a failed read it is the wrong
          // one: reporting defaults to on, so "off, and locked" is the one
          // thing this row must never say. The sentence is the catalog's,
          // so both clients fail the same way.
          hint={
            <Show when={!props.s.telemetryError()} fallback={CRASH_REPORTS_SETTING.unavailable}>
              {CRASH_REPORTS_SETTING.body}
            </Show>
          }
        >
          <Toggle
            label={CRASH_REPORTS_SETTING.title}
            checked={props.s.telemetry() === true}
            disabled={props.s.telemetry() === null || props.s.telemetryBusy()}
            onChange={(next) => void props.s.toggleTelemetry(next)}
          />
        </SettingsRow>
      </SettingsCard>
      <p class="text-chrome-secondary text-(--color-outl-fg-dim)">
        Saved as soon as you flip it. This one is not part of Save changes or Cancel.
      </p>
    </>
  );
}

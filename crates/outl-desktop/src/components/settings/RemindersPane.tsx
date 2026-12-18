import type { JSX } from "solid-js";

import { FIELD_CLASS, SettingsCard, SettingsRow, Toggle } from "./controls";
import type { SettingsState } from "./settings-state";

export function RemindersPane(props: { s: SettingsState }): JSX.Element {
  const d = () => props.s.draft()!;
  return (
    <SettingsCard>
      <SettingsRow
        title="Reminder notifications"
        hint={
          <>
            Deliver <code class="font-mono">remind::</code> rules as OS notifications on this
            device. The system asks for permission the first time one fires. Turn it off to keep
            the rules tracked without being interrupted.
          </>
        }
      >
        <Toggle
          label="Reminder notifications"
          checked={d().reminders_enabled}
          onChange={(reminders_enabled) => props.s.patch({ reminders_enabled })}
        />
      </SettingsRow>
      <SettingsRow
        title="Quiet hours"
        for="settings-quiet-hours"
        hint="A reminder landing inside this window waits for the window to end, it is never dropped. Leave empty for none."
      >
        <input
          id="settings-quiet-hours"
          type="text"
          placeholder="22:00-07:00"
          value={d().reminders_quiet_hours}
          onInput={(e) => props.s.patch({ reminders_quiet_hours: e.currentTarget.value })}
          class={`${FIELD_CLASS} w-40 font-mono`}
        />
      </SettingsRow>
    </SettingsCard>
  );
}

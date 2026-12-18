import { For, Show, type JSX } from "solid-js";

import type { ThemeMode } from "@outl/shared/theme";

import { CARET_FIELD_CLASS, CaretField, FIELD_CLASS, Segmented, SettingsCard, SettingsRow } from "./controls";
import type { SettingsState } from "./settings-state";

const MODES = [
  { value: "auto", label: "Auto" },
  { value: "light", label: "Light" },
  { value: "dark", label: "Dark" },
] as const;

export function AppearancePane(props: { s: SettingsState }): JSX.Element {
  const d = () => props.s.draft()!;
  const themeOptions = () => (
    <For each={props.s.themes() ?? []}>{(name) => <option value={name}>{name}</option>}</For>
  );
  return (
    <>
      <SettingsCard>
        <SettingsRow
          title="Theme mode"
          hint="Auto follows the OS appearance. Picking a theme previews it live, Save changes keeps it and Cancel puts the old one back."
        >
          <Segmented
            label="Theme mode"
            value={d().theme_mode as ThemeMode}
            options={MODES}
            onChange={(theme_mode) => props.s.patchTheme({ theme_mode })}
          />
        </SettingsRow>
        <SettingsRow
          title="Light theme"
          for="settings-theme-light"
          hint={<Show when={props.s.renderedSide() === "light"}>Active now</Show>}
        >
          <CaretField>
            <select
              id="settings-theme-light"
              value={d().theme}
              onChange={(e) => props.s.patchTheme({ theme: e.currentTarget.value })}
              class={`${FIELD_CLASS} ${CARET_FIELD_CLASS}`}
            >
              {themeOptions()}
            </select>
          </CaretField>
        </SettingsRow>
        <SettingsRow
          title="Dark theme"
          for="settings-theme-dark"
          hint={<Show when={props.s.renderedSide() === "dark"}>Active now</Show>}
        >
          <CaretField>
            <select
              id="settings-theme-dark"
              value={d().theme_dark}
              onChange={(e) => props.s.patchTheme({ theme_dark: e.currentTarget.value })}
              class={`${FIELD_CLASS} ${CARET_FIELD_CLASS}`}
            >
              {themeOptions()}
            </select>
          </CaretField>
        </SettingsRow>
      </SettingsCard>
      <SettingsCard>
        <SettingsRow
          title="Font size"
          for="settings-font-size"
          hint="In pixels. Saved with your settings, but the desktop does not apply it yet."
        >
          <input
            id="settings-font-size"
            type="number"
            min={10}
            max={32}
            value={d().font_size}
            onInput={(e) => props.s.patch({ font_size: Number(e.currentTarget.value) || 15 })}
            class={`${FIELD_CLASS} w-24`}
          />
        </SettingsRow>
      </SettingsCard>
    </>
  );
}

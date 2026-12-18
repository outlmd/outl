/**
 * The panes of the Settings window, in sidebar order.
 *
 * One list, because the order and the copy are facts the nav, the pane
 * header and the tests all read. The `SettingsSection` type lives here
 * (and is re-exported by the store) so a new pane cannot be added to one
 * without the other.
 */
export const SETTINGS_SECTIONS = [
  { id: "appearance", label: "Appearance", subtitle: "Theme and text size" },
  { id: "editor", label: "Editor", subtitle: "How blocks behave while you write" },
  {
    id: "journal",
    label: "Journal & Calendar",
    subtitle: "Display and date behavior for daily notes",
  },
  { id: "reminders", label: "Reminders", subtitle: "Notifications on this device" },
  { id: "workspace", label: "Workspace", subtitle: "Where your notes live" },
  { id: "sync", label: "Sync", subtitle: "Devices that share this workspace" },
  { id: "privacy", label: "Privacy", subtitle: "What leaves this machine" },
] as const;

export type SettingsSection = (typeof SETTINGS_SECTIONS)[number]["id"];

import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const api = vi.hoisted(() => ({ getSettings: vi.fn(), updateSettings: vi.fn() }));
vi.mock("../lib/api", () => api);

const os = vi.hoisted(() => ({ platform: vi.fn() }));
vi.mock("@tauri-apps/plugin-os", () => os);

vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("@outl/shared/api/commands", () => ({
  listThemes: vi.fn().mockResolvedValue([]),
}));
vi.mock("@outl/shared/api/telemetry", () => ({
  getTelemetryEnabled: vi.fn().mockResolvedValue(true),
  setTelemetryEnabled: vi.fn(),
}));
const theme = vi.hoisted(() => ({ installTheme: vi.fn() }));
const diagram = vi.hoisted(() => ({ setDiagramsMode: vi.fn() }));
vi.mock("@outl/shared/theme", () => ({
  installTheme: theme.installTheme,
  pickSide: () => "light",
}));
vi.mock("@outl/shared/diagram", () => diagram);
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => ({ close: vi.fn() }) }));
vi.mock("./SyncPanel", () => ({ SyncPanel: () => null }));

import { SettingsModal } from "./SettingsModal";
import { chromeHandlers } from "../lib/chrome-handlers";
import type { HandlerCtx } from "../lib/handler-context";
import { appState, setAppState } from "../lib/store";
import { journalTitleFormat, setJournalTitleFormat } from "@outl/shared/journal";
import { STREAM_PREF_KEY, setStreamEnabled, streamEnabled } from "@outl/shared/journal-stream";

const settings = (last_workspace: string) => ({
  vim_mode: false,
  theme: "a",
  theme_dark: "b",
  theme_mode: "auto",
  diagrams: "pele",
  journal_title_format: "",
  font_size: 15,
  last_workspace,
  reminders_enabled: true,
  reminders_quiet_hours: "",
  sync_transport: "iroh",
  managed: false,
  week_start: "",
  timezone: "",
  config_path: "/home/u/.config/outl/config.toml",
});

let dispose: (() => void) | undefined;

async function mount(onSwitchWorkspace: () => Promise<boolean>, section?: string) {
  const host = document.createElement("div");
  document.body.appendChild(host);
  dispose = render(() => <SettingsModal onSwitchWorkspace={onSwitchWorkspace} />, host);
  setAppState("settingsOpen", true);
  await vi.waitFor(() => expect(nav("Appearance")).toBeTruthy());
  await vi.waitFor(() => expect(host.textContent).not.toContain("Loading"));
  if (section) go(section);
  return host;
}

function nav(label: string): HTMLButtonElement | undefined {
  return [...document.querySelectorAll("nav button")].find((b) =>
    b.textContent?.trim().startsWith(label),
  ) as HTMLButtonElement | undefined;
}

function go(label: string) {
  nav(label)!.click();
}

const type = (el: HTMLInputElement, value: string) => {
  el.value = value;
  el.dispatchEvent(new Event("input", { bubbles: true }));
};

function buttonByText(text: string): HTMLButtonElement | undefined {
  return [...document.querySelectorAll("button")].find(
    (b) => b.textContent?.trim() === text,
  ) as HTMLButtonElement | undefined;
}

beforeEach(() => {
  setAppState("settingsSection", "appearance");
  theme.installTheme.mockReset();
  diagram.setDiagramsMode.mockReset();
  api.getSettings.mockReset().mockResolvedValue(settings("/ws/one"));
  os.platform.mockReset().mockReturnValue("linux");
});

afterEach(() => {
  dispose?.();
  dispose = undefined;
  setAppState("settingsOpen", false);
  document.body.innerHTML = "";
});

describe("SettingsModal workspace switch", () => {
  it("runs the switch flow from the Switch… button", async () => {
    const onSwitch = vi.fn().mockResolvedValue(false);
    await mount(onSwitch, "Workspace");
    buttonByText("Switch…")!.click();
    expect(onSwitch).toHaveBeenCalledOnce();
  });

  it("closes the modal once the workspace was switched", async () => {
    await mount(vi.fn().mockResolvedValue(true), "Workspace");
    buttonByText("Switch…")!.click();
    await vi.waitFor(() => expect(appState.settingsOpen).toBe(false));
  });

  it("stays open when the switch was cancelled or failed", async () => {
    const onSwitch = vi.fn().mockResolvedValue(false);
    await mount(onSwitch, "Workspace");
    buttonByText("Switch…")!.click();
    await vi.waitFor(() => expect(onSwitch).toHaveBeenCalled());
    await Promise.resolve();
    expect(appState.settingsOpen).toBe(true);
  });

  it("does not mention a File menu off macOS", async () => {
    const host = await mount(vi.fn(), "Workspace");
    expect(host.textContent).toContain("Folder that holds your notes.");
    expect(host.textContent).not.toContain("File →");
  });

  it("mentions File → Switch Workspace… on macOS", async () => {
    os.platform.mockReturnValue("macos");
    const host = await mount(vi.fn(), "Workspace");
    expect(host.textContent).toContain("File → Switch Workspace… works too.");
  });

  it("shows the current workspace after it changed behind the modal", async () => {
    const host = await mount(vi.fn(), "Workspace");
    await vi.waitFor(() => expect(host.textContent).toContain("/ws/one"));
    setAppState("settingsOpen", false);
    api.getSettings.mockResolvedValue(settings("/ws/two"));
    setAppState("settingsOpen", true);
    await vi.waitFor(() => expect(host.textContent).toContain("/ws/two"));
  });
});

describe("SettingsModal continuous journal", () => {
  it("the_toggle_is_checked_by_default_and_applies_at_once", async () => {
    localStorage.clear();
    setStreamEnabled(true);
    const host = await mount(vi.fn(), "Journal & Calendar");
    const box = host.querySelector<HTMLButtonElement>('button[role="switch"][aria-label="Continuous journal"]')!;
    expect(box.getAttribute("aria-checked")).toBe("true");

    box.click();
    expect(streamEnabled()).toBe(false);
    expect(localStorage.getItem(STREAM_PREF_KEY)).toBe("false");
    setStreamEnabled(true);
  });
});

describe("SettingsModal journal title format", () => {
  const field = (host: HTMLElement) =>
    host.querySelector<HTMLInputElement>('input[aria-label="Journal title format"]')!;

  afterEach(() => setJournalTitleFormat(null));

  it("shows the current value", async () => {
    api.getSettings.mockResolvedValue({ ...settings("/ws/one"), journal_title_format: "MMM do, yyyy" });
    setJournalTitleFormat("MMM do, yyyy");
    const host = await mount(vi.fn(), "Journal & Calendar");
    expect(field(host).value).toBe("MMM do, yyyy");
    expect(host.textContent).not.toContain("Not a valid pattern");
  });

  it("warns when the saved pattern was dropped at boot", async () => {
    api.getSettings.mockResolvedValue({ ...settings("/ws/one"), journal_title_format: "QQ nonsense" });
    setJournalTitleFormat(null);
    const host = await mount(vi.fn(), "Journal & Calendar");
    expect(host.textContent).toContain("Not a valid pattern, showing YYYY-MM-DD.");
  });

  it("saves the new pattern and applies it without a restart", async () => {
    api.updateSettings.mockReset().mockImplementation(async (s) => s);
    const host = await mount(vi.fn(), "Journal & Calendar");
    type(field(host), "MMM do, yyyy");
    buttonByText("Save changes")!.click();
    await vi.waitFor(() => expect(api.updateSettings).toHaveBeenCalled());
    expect(api.updateSettings.mock.calls[0][0].journal_title_format).toBe("MMM do, yyyy");
    await vi.waitFor(() => expect(journalTitleFormat()).toBe("MMM do, yyyy"));
  });

  it("keeps the modal open and the display untouched when the save is refused", async () => {
    api.updateSettings.mockReset().mockRejectedValue(new Error("[calendar] journal_title_format: unknown token `Q`"));
    setJournalTitleFormat("yyyy/MM/dd");
    const host = await mount(vi.fn(), "Journal & Calendar");
    type(field(host), "Q-MM-dd");
    buttonByText("Save changes")!.click();
    await vi.waitFor(() => expect(api.updateSettings).toHaveBeenCalled());
    await vi.waitFor(() => expect(buttonByText("Save changes")).toBeTruthy());
    expect(appState.settingsOpen).toBe(true);
    expect(journalTitleFormat()).toBe("yyyy/MM/dd");
  });
});

describe("SettingsModal navigation", () => {
  it("marks the active section and renders only that pane", async () => {
    const host = await mount(vi.fn());
    expect(nav("Appearance")!.getAttribute("aria-current")).toBe("page");
    expect(host.textContent).not.toContain("Quiet hours");
    go("Reminders");
    expect(nav("Reminders")!.getAttribute("aria-current")).toBe("page");
    expect(nav("Appearance")!.getAttribute("aria-current")).toBeNull();
    expect(host.textContent).toContain("Quiet hours");
    expect(appState.settingsSection).toBe("reminders");
  });

  it("opens on the section the sync dot asked for", async () => {
    setAppState("settingsSection", "sync");
    await mount(vi.fn());
    expect(nav("Sync")!.getAttribute("aria-current")).toBe("page");
  });

  it("closes through the same path and opens the plugin screen from Plugins", async () => {
    await mount(vi.fn());
    nav("Plugins")!.click();
    expect(appState.settingsOpen).toBe(false);
    expect(appState.marketplaceOpen).toBe(true);
    setAppState("marketplaceOpen", false);
  });

  it("shows only a known online count", async () => {
    await mount(vi.fn());
    expect(nav("Sync")!.textContent).not.toContain("online");
    setAppState("syncOnlineCount", 2);
    expect(nav("Sync")!.textContent).toContain("2 online");
    setAppState("syncOnlineCount", null);
  });

  it("shows the config path in the footer", async () => {
    const host = await mount(vi.fn());
    expect(host.textContent).toContain("/home/u/.config/outl/config.toml");
  });
});

describe("SettingsModal calendar", () => {
  afterEach(() => {
    setJournalTitleFormat(null);
    setAppState("workspace", null);
  });

  it("sends week start and timezone on save", async () => {
    api.updateSettings.mockReset().mockImplementation(async (x) => x);
    const host = await mount(vi.fn(), "Journal & Calendar");
    [...host.querySelectorAll("button")]
      .find((b) => b.textContent?.trim() === "Sunday")!
      .click();
    type(host.querySelector<HTMLInputElement>("#settings-timezone")!, "Europe/Lisbon");
    buttonByText("Save changes")!.click();
    await vi.waitFor(() => expect(api.updateSettings).toHaveBeenCalled());
    const sent = api.updateSettings.mock.calls[0][0];
    expect(sent.week_start).toBe("sunday");
    expect(sent.timezone).toBe("Europe/Lisbon");
  });

  it("applies the saved week start to the workspace without a restart", async () => {
    setAppState("workspace", { week_start: null } as never);
    api.updateSettings.mockReset().mockImplementation(async (x) => x);
    const host = await mount(vi.fn(), "Journal & Calendar");
    [...host.querySelectorAll("button")]
      .find((b) => b.textContent?.trim() === "Sunday")!
      .click();
    buttonByText("Save changes")!.click();
    await vi.waitFor(() => expect(appState.workspace?.week_start).toBe("sunday"));
  });

  it("a preset chip sets the draft and the preview follows", async () => {
    const host = await mount(vi.fn(), "Journal & Calendar");
    const chip = [...host.querySelectorAll("button")].find(
      (b) => b.textContent?.trim() === "dd/MM/yyyy",
    )!;
    expect(chip.getAttribute("aria-pressed")).toBe("false");
    chip.click();
    const input = host.querySelector<HTMLInputElement>('input[aria-label="Journal title format"]')!;
    expect(input.value).toBe("dd/MM/yyyy");
    expect(chip.getAttribute("aria-pressed")).toBe("true");
    expect(host.textContent).toMatch(/Preview: \d{2}\/\d{2}\/\d{4}/);
  });
});

describe("SettingsModal previews", () => {
  it("reverts the theme and diagram previews when Esc flips the flag", async () => {
    // The Esc cascade in chrome-handlers sets the flag directly.
    const host = await mount(vi.fn(), "Appearance");
    host.querySelector<HTMLButtonElement>('[aria-label="Theme mode"] button:last-child')!.click();
    go("Editor");
    [...host.querySelectorAll("button")].find((b) => b.textContent?.trim() === "Off")!.click();
    expect(diagram.setDiagramsMode).toHaveBeenLastCalledWith("off");
    theme.installTheme.mockClear();

    setAppState("settingsOpen", false);

    expect(diagram.setDiagramsMode).toHaveBeenLastCalledWith("pele");
    expect(theme.installTheme).toHaveBeenCalledWith({ mode: "auto", preset: "a", presetDark: "b" });
  });

  it("reverts the theme preview through the real Esc handler with an input focused", async () => {
    const host = await mount(vi.fn(), "Appearance");
    host.querySelector<HTMLButtonElement>('[aria-label="Theme mode"] button:last-child')!.click();
    const input = document.createElement("input");
    host.appendChild(input);
    input.focus();
    expect(document.activeElement).toBe(input);
    theme.installTheme.mockClear();

    const ctx = { deps: { applyView: vi.fn(), setError: vi.fn() } } as unknown as HandlerCtx;
    void chromeHandlers(ctx).ExitInsert?.();

    expect(appState.settingsOpen).toBe(false);
    expect(theme.installTheme).toHaveBeenCalledWith({ mode: "auto", preset: "a", presetDark: "b" });
  });

  it("keeps the previews after a successful save", async () => {
    api.updateSettings.mockReset().mockImplementation(async (x) => x);
    const host = await mount(vi.fn(), "Editor");
    [...host.querySelectorAll("button")].find((b) => b.textContent?.trim() === "Off")!.click();
    buttonByText("Save changes")!.click();
    await vi.waitFor(() => expect(appState.settingsOpen).toBe(false));
    expect(diagram.setDiagramsMode).toHaveBeenLastCalledWith("off");
  });
});

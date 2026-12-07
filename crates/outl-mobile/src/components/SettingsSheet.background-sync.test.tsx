/**
 * How `SettingsSheet` feeds the "Background sync" section.
 *
 * The section itself is pinned in `settings/BackgroundSyncSection.test.tsx`.
 * What belongs to the sheet is when the list is read (on every open, not
 * once at mount), where the section sits, and that "no window has run yet"
 * is never said about a list nobody has read.
 */

import { createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const bg = vi.hoisted(() => ({ list: vi.fn() }));

vi.mock("../lib/haptics", () => ({ haptic: () => {} }));
vi.mock("@outl/shared/api/telemetry", () => ({
  getTelemetryEnabled: async () => true,
  setTelemetryEnabled: async (enabled: boolean) => enabled,
}));
// Only the read is replaced; the words and the tone stay the real ones.
vi.mock("../lib/bg-sync-windows", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../lib/bg-sync-windows")>()),
  listBgSyncWindows: bg.list,
}));

import type { BgSyncWindow } from "../lib/bg-sync-windows";
import { SettingsSheet } from "./SettingsSheet";

const WINDOW: BgSyncWindow = {
  started_at: "2026-12-07T09:30:00.123Z",
  duration_ms: 3200,
  kind: "refresh",
  outcome: "synced",
  started_transport: true,
  peers_reached: 1,
  ops_received: 12,
  ops_sent: 0,
};

let dispose: (() => void) | undefined;

beforeEach(() => {
  bg.list.mockReset();
});

afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

/** Let the sheet's reads settle. */
function settle(): Promise<void> {
  return new Promise((r) => setTimeout(r, 0));
}

function mount(open: () => boolean) {
  const host = document.createElement("div");
  document.body.appendChild(host);
  dispose = render(
    () => (
      <SettingsSheet
        open={open()}
        onClose={() => {}}
        onOpenDevices={() => {}}
        onOpenGuide={() => {}}
        onOpenTrash={() => {}}
      />
    ),
    host,
  );
}

const text = () => document.body.textContent ?? "";

describe("SettingsSheet background sync", () => {
  it("lists the windows it read, between Sync and Editor", async () => {
    bg.list.mockResolvedValue([WINDOW]);
    mount(() => true);
    await settle();

    expect(text()).toContain("Synced");
    expect(text()).toContain("1 peer · ↓12 ↑0");
    const sync = text().indexOf("Devices and sync");
    const section = text().indexOf("Background sync");
    const editor = text().indexOf("Diagrams");
    expect(sync).toBeGreaterThan(-1);
    expect(section).toBeGreaterThan(sync);
    expect(editor).toBeGreaterThan(section);
  });

  it("says nothing was run once the read came back empty", async () => {
    bg.list.mockResolvedValue([]);
    mount(() => true);
    await settle();
    expect(text()).toContain("No background window has run yet.");
  });

  it("says nothing at all about windows while the read is in flight", () => {
    bg.list.mockReturnValue(new Promise(() => {}));
    mount(() => true);
    expect(text()).not.toContain("Background sync");
    expect(text()).not.toContain("No background window has run yet.");
    // The rest of the sheet does not wait for it.
    expect(text()).toContain("Devices and sync");
  });

  it("reads again on every open, not once at mount", async () => {
    bg.list.mockResolvedValueOnce([]).mockResolvedValueOnce([WINDOW]);
    const [open, setOpen] = createSignal(false);
    mount(open);
    expect(bg.list).not.toHaveBeenCalled();

    setOpen(true);
    await settle();
    expect(bg.list).toHaveBeenCalledTimes(1);
    expect(text()).toContain("No background window has run yet.");

    setOpen(false);
    setOpen(true);
    await settle();
    expect(bg.list).toHaveBeenCalledTimes(2);
    expect(text()).toContain("Synced");
    expect(text()).not.toContain("No background window has run yet.");
  });
});

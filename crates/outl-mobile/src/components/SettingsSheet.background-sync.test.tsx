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
        peers={null}
      />
    ),
    host,
  );
}

const text = () => document.body.textContent ?? "";

const row = () =>
  [...document.body.querySelectorAll("button")].find((b) =>
    b.textContent?.includes("Background Sync"),
  ) as HTMLButtonElement;

describe("SettingsSheet background sync", () => {
  it("shows the last run on the row and the windows on the subpage", async () => {
    bg.list.mockResolvedValue([WINDOW]);
    mount(() => true);
    await settle();

    expect(row().textContent).toMatch(/ago|just now|unknown time/);
    // The windows are one push away, not on the root.
    expect(text()).not.toContain("1 peer · ↓12 ↑0");
    row().click();
    expect(text()).toContain("Synced");
    expect(text()).toContain("1 peer · ↓12 ↑0");
  });

  it("says none yet on the row, and nothing was run on the subpage, once the read came back empty", async () => {
    bg.list.mockResolvedValue([]);
    mount(() => true);
    await settle();
    expect(row().textContent).toContain("None yet");
    row().click();
    expect(text()).toContain("No background window has run yet.");
  });

  it("claims nothing while the read is in flight", () => {
    bg.list.mockReturnValue(new Promise(() => {}));
    mount(() => true);
    expect(row().textContent).toBe("Background Sync");
    row().click();
    expect(text()).not.toContain("No background window has run yet.");
    expect(text()).not.toContain("Synced");
  });

  it("reads again on every open, not once at mount, and never while closed", async () => {
    bg.list.mockResolvedValueOnce([]).mockResolvedValueOnce([WINDOW]);
    const [open, setOpen] = createSignal(false);
    mount(open);
    expect(bg.list).not.toHaveBeenCalled();

    setOpen(true);
    await settle();
    expect(bg.list).toHaveBeenCalledTimes(1);
    expect(row().textContent).toContain("None yet");

    setOpen(false);
    setOpen(true);
    await settle();
    expect(bg.list).toHaveBeenCalledTimes(2);
    expect(row().textContent).not.toContain("None yet");
  });

  it("reads once for the row and the subpage together", async () => {
    bg.list.mockResolvedValue([WINDOW]);
    mount(() => true);
    await settle();
    row().click();
    expect(bg.list).toHaveBeenCalledTimes(1);
  });
});

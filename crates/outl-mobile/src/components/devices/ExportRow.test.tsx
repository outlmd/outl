/**
 * The export row's share path: iOS passes `onShare`, so a finished export
 * opens the sheet by itself and keeps a button to open it again. Without it
 * (Android, browser) the row is the plain one.
 */

import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { ExportReport } from "@outl/shared/api/trust";

import { ExportRow } from "./ExportRow";

const report = (dir: string): ExportReport => ({ dir, pages: 2, assets: 1 });

let dispose: (() => void) | undefined;

function mount(props: {
  onExport: () => Promise<ExportReport>;
  onShare?: (dir: string) => Promise<void>;
}) {
  const host = document.createElement("div");
  document.body.appendChild(host);
  dispose = render(() => <ExportRow onExport={props.onExport} onShare={props.onShare} />, host);
}

const flush = () => new Promise((r) => setTimeout(r, 0));
const text = () => document.body.textContent ?? "";
const buttonWithText = (t: string) =>
  [...document.body.querySelectorAll("button")].find((b) => b.textContent?.includes(t));
const alert = () => document.body.querySelector('[role="alert"]');

async function exportOnce() {
  buttonWithText("Export as Markdown")!.click();
  await flush();
}

afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

describe("ExportRow share", () => {
  it("shares a finished export once and names the folder, not the path", async () => {
    const onShare = vi.fn(async () => {});
    mount({ onExport: async () => report("/var/mobile/outl-export-1"), onShare });
    await exportOnce();
    expect(onShare).toHaveBeenCalledTimes(1);
    expect(onShare).toHaveBeenCalledWith("/var/mobile/outl-export-1");
    expect(buttonWithText("Share export")).toBeDefined();
    expect(text()).toContain("2 pages and 1 attachment copied to outl-export-1");
    expect(text()).not.toContain("/var/mobile");
  });

  it("keeps the report after a cancelled sheet and shares again on tap", async () => {
    const onShare = vi.fn(async () => {});
    mount({ onExport: async () => report("/w/outl-export-1"), onShare });
    await exportOnce();
    expect(text()).toContain("copied to outl-export-1");
    expect(alert()).toBeNull();
    buttonWithText("Share export")!.click();
    await flush();
    expect(onShare).toHaveBeenCalledTimes(2);
    expect(onShare).toHaveBeenLastCalledWith("/w/outl-export-1");
    expect(text()).toContain("copied to outl-export-1");
    expect(alert()).toBeNull();
  });

  it("keeps the report and says so quietly when the share is rejected", async () => {
    const onShare = vi.fn(async () => {
      throw new Error("no share sheet");
    });
    mount({ onExport: async () => report("/w/outl-export-1"), onShare });
    await exportOnce();
    expect(alert()).toBeNull();
    expect(text()).toContain("copied to outl-export-1");
    const status = [...document.body.querySelectorAll('[role="status"]')].map((n) => n.textContent);
    expect(status.some((t) => t?.includes("no share sheet"))).toBe(true);
  });

  it("disables the button while a share is in flight", async () => {
    let finish!: () => void;
    const onShare = vi
      .fn<(dir: string) => Promise<void>>()
      .mockResolvedValueOnce(undefined)
      .mockImplementationOnce(() => new Promise<void>((r) => (finish = r)));
    mount({ onExport: async () => report("/w/outl-export-1"), onShare });
    await exportOnce();
    const button = buttonWithText("Share export") as HTMLButtonElement;
    button.click();
    await flush();
    expect(button.disabled).toBe(true);
    button.click();
    expect(onShare).toHaveBeenCalledTimes(2);
    finish();
    await flush();
    expect(button.disabled).toBe(false);
  });

  it("shares the new folder after a second export", async () => {
    const onShare = vi.fn(async () => {});
    const onExport = vi
      .fn<() => Promise<ExportReport>>()
      .mockResolvedValueOnce(report("/w/outl-export-1"))
      .mockResolvedValueOnce(report("/w/outl-export-2"));
    mount({ onExport, onShare });
    await exportOnce();
    await exportOnce();
    expect(onShare).toHaveBeenCalledTimes(2);
    expect(onShare).toHaveBeenLastCalledWith("/w/outl-export-2");
    expect(text()).toContain("copied to outl-export-2");
  });

  it("without onShare keeps the plain report with the full path and no button", async () => {
    mount({ onExport: async () => report("/x") });
    await exportOnce();
    expect(text()).toContain("2 pages and 1 attachment copied to /x");
    expect(buttonWithText("Share export")).toBeUndefined();
  });
});

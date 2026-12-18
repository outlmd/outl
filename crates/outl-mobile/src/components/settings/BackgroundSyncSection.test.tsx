/**
 * The section is presentational: the sheet reads the windows and hands
 * them down, so nothing here may reach for the host. The Tauri bridge is
 * mocked (the lib it imports names `invoke`) and one test pins that it is
 * never called. The lib itself is not mocked, because the words under test
 * are `describeWindow`'s.
 */

import { createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

const core = vi.hoisted(() => ({ invoke: vi.fn(async () => []) }));
vi.mock("@tauri-apps/api/core", () => core);

import type { BgSyncWindow } from "../../lib/bg-sync-windows";
import { BackgroundSyncSection } from "./BackgroundSyncSection";

const STARTED = Date.parse("2026-12-07T09:30:00.123Z");
const NOW = STARTED + 5 * 60 * 1000;

function win(over: Partial<BgSyncWindow> = {}): BgSyncWindow {
  return {
    started_at: "2026-12-07T09:30:00.123Z",
    duration_ms: 3200,
    kind: "refresh",
    outcome: "synced",
    started_transport: true,
    peers_reached: 1,
    ops_received: 12,
    ops_sent: 0,
    ...over,
  };
}

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  core.invoke.mockClear();
});

function mount(windows: BgSyncWindow[]) {
  const host = document.createElement("div");
  document.body.appendChild(host);
  dispose = render(
    () => <BackgroundSyncSection windows={windows} nowMs={NOW} />,
    host,
  );
  return host;
}

const rows = () => [...document.body.querySelectorAll("li")];

describe("<BackgroundSyncSection />", () => {
  it("names itself and says what it is for", () => {
    mount([]);
    const text = document.body.textContent ?? "";
    // The page title is the screen's header; the section names itself for
    // assistive tech.
    expect(
      document.body.querySelector("section")?.getAttribute("aria-label"),
    ).toBe("Background sync");
    expect(text).toContain(
      "What the system let outl do while the app was closed.",
    );
  });

  it("says so when no window has run, and draws no rows", () => {
    mount([]);
    expect(document.body.textContent).toContain(
      "No background window has run yet.",
    );
    expect(rows()).toHaveLength(0);
  });

  it("lists one row per window, newest first as given, with kind and outcome", () => {
    mount([
      win(),
      win({
        started_at: "2026-12-07T08:00:00Z",
        kind: "processing",
        outcome: "expired",
        started_transport: false,
        duration_ms: 850,
      }),
    ]);
    expect(document.body.textContent).not.toContain(
      "No background window has run yet.",
    );
    const [first, second] = rows();
    expect(rows()).toHaveLength(2);

    expect(first.textContent).toContain("Synced");
    expect(first.textContent).toContain("5 min ago");
    expect(first.textContent).toContain("Refresh");
    expect(first.textContent).toContain("3.2 s");
    expect(first.textContent).toContain("1 peer · ↓12 ↑0");
    expect(first.textContent).toContain("started sync");

    expect(second.textContent).toContain("Expired by the system");
    expect(second.textContent).toContain("Processing");
    expect(second.textContent).toContain("850 ms");
    expect(second.textContent).not.toContain("started sync");
  });

  it("renders a null count as n/a and not as zero", () => {
    mount([
      win({
        outcome: "no_transport",
        started_transport: false,
        peers_reached: null,
        ops_received: null,
        ops_sent: null,
      }),
    ]);
    const text = rows()[0].textContent ?? "";
    expect(text).toContain("No transport");
    expect(text).toContain("n/a");
    expect(text).not.toMatch(/peer|↓|↑/);
    expect(text).not.toMatch(/\b0\b/);
  });

  it("keeps a real zero beside an unavailable count", () => {
    mount([win({ ops_received: null, ops_sent: 0 })]);
    expect(rows()[0].textContent).toContain("1 peer · ↓n/a ↑0");
  });

  it("paints the dot from a token, and writes the outcome beside it", () => {
    mount([win(), win({ outcome: "timed_out" })]);
    const dots = [
      ...document.body.querySelectorAll<HTMLElement>("li [aria-hidden='true']"),
    ];
    expect(dots.map((d) => d.style.background)).toEqual([
      "var(--color-outl-accent-alt)",
      "var(--color-outl-warn)",
    ]);
    expect(rows()[1].textContent).toContain("Timed out");
  });

  it("paints an unreachable window with the same warn token as a timed out one", () => {
    mount([win({ outcome: "timed_out" }), win({ outcome: "unreachable" })]);
    const dots = [
      ...document.body.querySelectorAll<HTMLElement>("li [aria-hidden='true']"),
    ];
    expect(dots.map((d) => d.style.background)).toEqual([
      "var(--color-outl-warn)",
      "var(--color-outl-warn)",
    ]);
    expect(rows()[1].textContent).toContain("No peer reachable");
  });

  it("is not interactive: no button, link or focus stop", () => {
    mount([win(), win({ outcome: "expired" })]);
    expect(
      document.body.querySelectorAll(
        "button, a, input, select, textarea, [tabindex], [role]",
      ),
    ).toHaveLength(0);
  });

  it("never asks the host for anything", () => {
    mount([win()]);
    expect(core.invoke).not.toHaveBeenCalled();
  });

  it("follows the list it is handed, so no prop was destructured", () => {
    const [list, setList] = createSignal<BgSyncWindow[]>([]);
    const host = document.createElement("div");
    document.body.appendChild(host);
    dispose = render(
      () => <BackgroundSyncSection windows={list()} nowMs={NOW} />,
      host,
    );
    expect(document.body.textContent).toContain(
      "No background window has run yet.",
    );

    setList([win({ outcome: "nothing_pending" })]);
    expect(document.body.textContent).not.toContain(
      "No background window has run yet.",
    );
    expect(rows()[0].textContent).toContain("Nothing to sync");

    setList([]);
    expect(rows()).toHaveLength(0);
    expect(document.body.textContent).toContain(
      "No background window has run yet.",
    );
  });
});

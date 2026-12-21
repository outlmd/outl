/**
 * The sync dot replaced the separate refresh glyph in the top capsule
 * (#362): tap syncs now, press-and-hold opens devices. These pin that
 * split, that a tap during a pass is dropped, and that the dot spins for
 * both the manual and the automatic pass.
 */

import { createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("../lib/haptics", () => ({ haptic: () => {} }));

import type { PageView } from "@outl/shared";
import type { RegistryItem } from "@outl/shared/api/types";
import { syncPluginUpdateCount } from "@outl/shared/plugins";
import { createLongPress } from "../lib/long-press";
import { JournalChrome } from "./JournalChrome";

let dispose: (() => void) | undefined;

const noop = () => {};
const lp = createLongPress({ onLongPress: noop });

function mount(
  opts: {
    syncing?: boolean;
    refreshing?: boolean;
    todaySlug?: string;
    daySlug?: string;
    pageKind?: "journal" | "page";
    canBack?: boolean;
    canForward?: boolean;
  } = {},
) {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const onRefresh = vi.fn();
  const onBack = vi.fn();
  const onForward = vi.fn();
  const onOpenDevices = vi.fn();
  const [syncing, setSyncing] = createSignal(opts.syncing ?? false);
  const [refreshing, setRefreshing] = createSignal(opts.refreshing ?? false);
  dispose = render(
    () => (
      <JournalChrome
        view={
          opts.pageKind
            ? ({
                page: { slug: "p", title: "P", kind: opts.pageKind },
                outline: [],
              } as unknown as PageView)
            : null
        }
        canBack={opts.canBack}
        canForward={opts.canForward}
        onBack={onBack}
        onForward={onForward}
        online
        peers={[
          {
            node_id: "n1",
            alias: "mac",
            online: true,
            rtt_ms: null,
            pending_ops: null,
          },
        ]}
        syncing={syncing()}
        refreshing={refreshing()}
        todaySlug={opts.todaySlug ?? null}
        daySlug={opts.daySlug}
        toolbarButtons={[]}
        titleLongPress={lp}
        onJumpToday={noop}
        onPrevDay={noop}
        onNextDay={noop}
        onFoldAll={noop}
        onUnfoldAll={noop}
        onRefresh={onRefresh}
        onRunToolbarButton={noop}
        onOpenPlugins={noop}
        onOpenDevices={onOpenDevices}
        onOpenSettings={noop}
      />
    ),
    host,
  );
  const dot = host.querySelector<HTMLButtonElement>('button[title="Sync now"]')!;
  return { host, dot, onRefresh, onBack, onForward, onOpenDevices, setSyncing, setRefreshing };
}

function pointer(type: string): Event {
  const e = new Event(type, { bubbles: true }) as Event & {
    clientX: number;
    clientY: number;
  };
  Object.assign(e, { clientX: 0, clientY: 0 });
  return e;
}

beforeEach(() => vi.useFakeTimers());

afterEach(() => {
  vi.useRealTimers();
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

/**
 * The first frame of a cold start, before any page has arrived. A journal
 * is what is opening, and the date is knowable without the workspace, so
 * the header says so instead of rendering the "Page" fallback over an
 * empty title for as long as the open takes.
 */
describe("JournalChrome title while the first page opens", () => {
  it("names today's journal before the view arrives", () => {
    const { host } = mount({ todaySlug: "2026-10-14" });

    expect(host.textContent).toContain("Journal");
    expect(host.querySelector("h1")?.textContent).toBe("Today");
    // No day stepper yet: nothing can step a day that has not loaded.
    expect(host.querySelector('button[aria-label="Previous day"]')).toBeNull();
  });

  it("says nothing at all until the date resolves", () => {
    const { host } = mount();

    expect(host.querySelector("h1")?.textContent).toBe("");
  });
});

describe("JournalChrome journal title", () => {
  it("names the day being read, not the open page", () => {
    const { host } = mount({ pageKind: "journal", todaySlug: "2026-12-07", daySlug: "2026-12-07" });
    expect(host.querySelector("h1")?.textContent).toBe("Today");
  });
});

describe("JournalChrome plugin updates", () => {
  afterEach(() => syncPluginUpdateCount([]));

  it("keeps the plain label and no dot when nothing is waiting", () => {
    const { host } = mount();
    expect(host.querySelector('button[aria-label="Plugin commands"]')).not.toBeNull();
    expect(host.querySelector("[data-testid=plugins-dot]")).toBeNull();
  });

  it("puts a dot on the plugin button and says how many updates are waiting", () => {
    const { host } = mount();
    syncPluginUpdateCount([
      { installed: true, update: "2.0.0", compatible: true, incompatible_reason: null } as RegistryItem,
    ]);
    const btn = host.querySelector('button[aria-label="Plugin commands, 1 update available"]');
    expect(btn).not.toBeNull();
    expect(btn!.querySelector("[data-testid=plugins-dot]")).not.toBeNull();
  });
});

describe("JournalChrome reminders", () => {
  it("has no reminders bell in the header", () => {
    const { host } = mount();
    expect(host.querySelector('[aria-label="Reminders"]')).toBeNull();
  });
});

describe("JournalChrome sync dot", () => {
  it("has no separate refresh button any more", () => {
    const { host } = mount();
    const syncButtons = [...host.querySelectorAll("button")].filter((b) =>
      /sync now/i.test(b.getAttribute("aria-label") ?? ""),
    );
    expect(syncButtons).toHaveLength(1);
  });

  it("syncs now on tap", () => {
    const { dot, onRefresh, onOpenDevices } = mount();
    expect(dot.getAttribute("aria-label")).toMatch(/^Sync now/);
    dot.click();
    expect(onRefresh).toHaveBeenCalledTimes(1);
    expect(onOpenDevices).not.toHaveBeenCalled();
  });

  it("opens devices on press-and-hold and swallows the click after", () => {
    const { dot, onRefresh, onOpenDevices } = mount();
    dot.dispatchEvent(pointer("pointerdown"));
    vi.advanceTimersByTime(500);
    dot.dispatchEvent(pointer("pointerup"));
    dot.click();
    expect(onOpenDevices).toHaveBeenCalledTimes(1);
    expect(onRefresh).not.toHaveBeenCalled();
  });

  it("ignores taps and spins while a pass runs", () => {
    const { dot, onRefresh, setSyncing, setRefreshing } = mount();
    for (const set of [setSyncing, setRefreshing]) {
      set(true);
      expect(dot.getAttribute("aria-busy")).toBe("true");
      expect(dot.querySelector(".animate-spin")).not.toBeNull();
      dot.click();
      expect(onRefresh).not.toHaveBeenCalled();
      set(false);
    }
    expect(dot.querySelector(".animate-spin")).toBeNull();
    dot.click();
    expect(onRefresh).toHaveBeenCalledTimes(1);
  });
});

describe("JournalChrome top inset", () => {
  it("pads the header from --safe-area-inset-top, floored at 12px", () => {
    mount();
    const header = document.querySelector("header") as HTMLElement;
    expect(header.getAttribute("style")).toContain(
      "max(var(--safe-area-inset-top), 12px)",
    );
    // The Tailwind `pt-2` must not sit under the inline value.
    expect(header.className).not.toMatch(/(^|\s)pt-2(\s|$)/);
  });

  it("pads the header from the side insets, floored at 12px", () => {
    // Landscape on a notched iPhone: top is 0, the cutout is on a side.
    mount();
    const header = document.querySelector("header") as HTMLElement;
    const style = header.getAttribute("style") ?? "";
    expect(style).toContain("max(var(--safe-area-inset-left), 12px)");
    expect(style).toContain("max(var(--safe-area-inset-right), 12px)");
    // A Tailwind `px-3` would be overridden anyway; keep one owner.
    expect(header.className).not.toMatch(/(^|\s)px-3(\s|$)/);
  });
});

describe("JournalChrome navigation history", () => {
  const q = (host: HTMLElement, label: string) =>
    host.querySelector<HTMLButtonElement>(`button[aria-label="${label}"]`);

  it("shows Back and Forward by canBack / canForward", () => {
    const { host, onBack, onForward } = mount({
      pageKind: "journal",
      canBack: true,
      canForward: true,
    });
    q(host, "Back")!.click();
    q(host, "Forward")!.click();
    expect(onBack).toHaveBeenCalledTimes(1);
    expect(onForward).toHaveBeenCalledTimes(1);
    expect(q(host, "Back to today's journal")).toBeNull();
  });

  it("hides both with no trail on a journal", () => {
    const { host } = mount({ pageKind: "journal" });
    expect(q(host, "Back")).toBeNull();
    expect(q(host, "Forward")).toBeNull();
  });

  it("falls back to Back to today's journal off a journal with no trail", () => {
    const { host } = mount({ pageKind: "page" });
    expect(q(host, "Back")).toBeNull();
    expect(q(host, "Back to today's journal")).not.toBeNull();
  });

  it("shows only Forward when only forward exists", () => {
    const { host } = mount({ pageKind: "journal", canForward: true });
    expect(q(host, "Back")).toBeNull();
    expect(q(host, "Forward")).not.toBeNull();
  });
});

describe("JournalChrome actions on the open page", () => {
  it("bring the stream back to the open day before folding it", async () => {
    const { setStreamReading, setStreamRevealHook } = await import("../lib/stream-anchor");
    const reveal = vi.fn();
    setStreamRevealHook(reveal);
    setStreamReading("2026-12-04");
    const { host } = mount({ pageKind: "journal", daySlug: "2026-12-04" });
    host.querySelector<HTMLButtonElement>('button[aria-label="Fold all"]')!.click();
    expect(reveal).toHaveBeenCalledWith("p");

    // Already on the open day: nothing scrolls.
    reveal.mockClear();
    setStreamReading("p");
    host.querySelector<HTMLButtonElement>('button[aria-label="Unfold all"]')!.click();
    expect(reveal).not.toHaveBeenCalled();
    setStreamReading(null);
    setStreamRevealHook(null);
  });
});

/**
 * What the open Devices sheet shows. `DevicesSheet.test.tsx` pins the
 * boundary (a closed sheet costs nothing); this pins the body.
 */

import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

type Handler = (e: { payload: unknown }) => void;

const bridge = vi.hoisted(() => ({
  handlers: {} as Record<string, (e: { payload: unknown }) => void>,
  listen: vi.fn(),
  peerList: vi.fn(),
  peerStatus: vi.fn(),
  peerRemove: vi.fn(),
  deviceActivity: vi.fn(),
  exportMarkdown: vi.fn(),
  mergedEdits: vi.fn(),
  undoMergedEdit: vi.fn(),
  hostname: vi.fn(),
}));

vi.mock("@tauri-apps/api/event", () => ({ listen: bridge.listen }));
vi.mock("@tauri-apps/plugin-os", () => ({ hostname: bridge.hostname }));
vi.mock("@tauri-apps/plugin-barcode-scanner", () => ({
  scan: vi.fn(),
  cancel: vi.fn(async () => {}),
  checkPermissions: vi.fn(async () => "granted"),
  requestPermissions: vi.fn(async () => "granted"),
  Format: { QRCode: "QR_CODE" },
}));
vi.mock("@outl/shared/api/commands", () => ({
  peerList: bridge.peerList,
  peerStatus: bridge.peerStatus,
  peerRemove: bridge.peerRemove,
  peerPairHost: vi.fn(),
  peerPairJoin: vi.fn(),
  resolvePageLabels: vi.fn(async () => []),
}));
vi.mock("@outl/shared/api/trust", () => ({
  deviceActivity: bridge.deviceActivity,
  exportMarkdown: bridge.exportMarkdown,
  shareExport: vi.fn(),
  mergedEdits: bridge.mergedEdits,
  undoMergedEdit: bridge.undoMergedEdit,
}));
vi.mock("../lib/haptics", () => ({ haptic: () => {} }));

import { DevicesSheet } from "./DevicesSheet";

const NODE = "abcdef0123456789abcdef";
const peer = { node_id: NODE, alias: "MacBook", added_at: "" };
const status = (over: Record<string, unknown> = {}) => ({
  node_id: NODE,
  alias: "MacBook",
  online: true,
  rtt_ms: 42,
  pending_ops: 0,
  ...over,
});

let dispose: (() => void) | undefined;
let store: Map<string, string>;

function mount() {
  const host = document.createElement("div");
  document.body.appendChild(host);
  dispose = render(() => <DevicesSheet open={true} onClose={() => {}} />, host);
}

const flush = () => new Promise((r) => setTimeout(r, 0));
const text = () => document.body.textContent ?? "";
const emit = (payload: unknown) => bridge.handlers["sync-progress"]!({ payload });
const button = (label: string) =>
  document.body.querySelector<HTMLButtonElement>(`button[aria-label="${label}"]`)!;
const buttonWithText = (t: string) =>
  [...document.body.querySelectorAll("button")].find((b) => b.textContent?.includes(t))!;

beforeEach(() => {
  bridge.handlers = {};
  bridge.listen.mockReset();
  bridge.listen.mockImplementation(async (name: string, cb: Handler) => {
    bridge.handlers[name] = cb;
    return () => {};
  });
  bridge.peerList.mockReset().mockResolvedValue([peer]);
  bridge.peerStatus.mockReset().mockResolvedValue([status()]);
  bridge.peerRemove.mockReset().mockResolvedValue(undefined);
  bridge.deviceActivity.mockReset().mockResolvedValue({ actors: [], complete: true });
  bridge.exportMarkdown.mockReset();
  bridge.mergedEdits.mockReset().mockResolvedValue([]);
  bridge.undoMergedEdit.mockReset();
  bridge.hostname.mockReset().mockResolvedValue("phone");
  store = new Map();
  vi.stubGlobal("localStorage", {
    getItem: (k: string) => store.get(k) ?? null,
    setItem: (k: string, v: string) => void store.set(k, v),
  });
});

afterEach(() => {
  vi.useRealTimers();
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

describe("status card", () => {
  it("says a device is reachable when a peer is online", async () => {
    mount();
    await flush();
    expect(text()).toContain("A device is reachable");
  });

  it("says no device is reachable with no peers, or with every peer offline", async () => {
    bridge.peerStatus.mockResolvedValue([]);
    mount();
    await flush();
    expect(text()).toContain("No device reachable");
    dispose?.();
    document.body.innerHTML = "";

    bridge.peerStatus.mockResolvedValue([status({ online: false })]);
    mount();
    await flush();
    expect(text()).toContain("No device reachable");
  });

  it("is checking until the first answer lands", async () => {
    bridge.peerStatus.mockReturnValue(new Promise(() => {}));
    mount();
    await flush();
    expect(text()).toContain("Checking for devices…");
  });

  it("leaves checking when the device list cannot be read", async () => {
    // A thrown peerList used to return before the status probe, so the
    // card sat on "Checking for devices…" for the rest of the open.
    bridge.peerList.mockRejectedValue(new Error("boom"));
    mount();
    await flush();
    expect(text()).not.toContain("Checking for devices…");
  });

  it("keeps the last verdict when a later probe fails", async () => {
    mount();
    await flush();
    bridge.peerStatus.mockRejectedValue(new Error("boom"));
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    emit({ phase: "received-ops", peer: "abcdef01", count: 1, nodes: [] });
    emit({ phase: "synced", peer: "abcdef01" });
    await vi.advanceTimersByTimeAsync(1100);
    expect(bridge.peerStatus).toHaveBeenCalledTimes(2);
    expect(text()).toContain("A device is reachable");
  });

  it("shows the live phase while syncing", async () => {
    mount();
    await flush();
    emit({ phase: "received-ops", peer: "abcdef01", count: 120, nodes: [] });
    await flush();
    expect(text()).toContain("Syncing…");
    expect(text()).toContain("Receiving 120 changes from MacBook");
    expect(document.body.querySelector('[role="status"]')?.textContent).toBe("Syncing…");
  });

  it("shows snapshot progress as a bar", async () => {
    mount();
    await flush();
    emit({ phase: "snapshot", peer: "abcdef01", received: 2_000_000, total: 8_000_000 });
    await flush();
    const bar = document.body.querySelector('[role="progressbar"]')!;
    expect(bar.getAttribute("aria-valuenow")).toBe("25");
    expect(text()).toContain("2.0 MB / 8.0 MB");
  });

  it("words an interruption as a retry", async () => {
    mount();
    await flush();
    emit({ phase: "interrupted", peer: "abcdef01", reason: "closed" });
    await flush();
    expect(text()).toContain("MacBook went away, will retry");
  });

  it("names the latest change from the op log", async () => {
    bridge.deviceActivity.mockResolvedValue({
      actors: [{ actor: "ACTOR0AAAAAA", ops: 4, last_at_ms: Date.now() - 13 * 60_000, is_local: true }],
      complete: true,
    });
    mount();
    await flush();
    expect(text()).toContain("Latest change 13 min ago");
  });
});

describe("activity feed", () => {
  it("is absent until something happens, then lists at most five rows", async () => {
    mount();
    await flush();
    expect(document.body.querySelector('section[aria-label="Activity"]')).toBeNull();
    for (let i = 0; i < 8; i++) emit({ phase: "pushed-ops", peer: "abcdef01", count: i + 1 });
    await flush();
    const rows = document.body.querySelectorAll('section[aria-label="Activity"] li');
    expect(rows).toHaveLength(5);
    expect(rows[0]!.textContent).toContain("MacBook");
    expect(rows[0]!.textContent).toContain("8 ops sent");
  });
});

describe("paired devices", () => {
  it("shows alias, pending label and rtt, and removes on tap", async () => {
    mount();
    await flush();
    expect(text()).toContain("MacBook");
    expect(text()).toContain("Up to date");
    expect(text()).toContain("42 ms");
    button("Remove MacBook").click();
    await flush();
    expect(bridge.peerRemove).toHaveBeenCalledWith(NODE);
  });

  it("counts changes waiting", async () => {
    bridge.peerStatus.mockResolvedValue([status({ pending_ops: 3 })]);
    mount();
    await flush();
    expect(text()).toContain("3 changes waiting");
  });

  it("hides the scope note until the info button is pressed", async () => {
    mount();
    await flush();
    const info = button("What removing a device does");
    const note = () => document.getElementById(info.getAttribute("aria-controls")!);
    // Present while closed, so `aria-controls` points at something.
    expect(note()?.textContent).toContain("Removing a device only stops");
    expect(note()?.parentElement?.hidden).toBe(true);
    expect(info.getAttribute("aria-expanded")).toBe("false");
    info.click();
    await flush();
    expect(note()?.parentElement?.hidden).toBe(false);
    expect(info.getAttribute("aria-expanded")).toBe("true");
  });

  it("has one short line when nothing is paired", async () => {
    bridge.peerList.mockResolvedValue([]);
    bridge.peerStatus.mockResolvedValue([]);
    mount();
    await flush();
    expect(text()).toContain("No paired devices yet. Tap Scan to add one.");
    expect(document.body.querySelector('button[aria-label="What removing a device does"]')).toBeNull();
  });
});

describe("changes in this workspace", () => {
  it("renders a card per actor with label, ops and time", async () => {
    const now = Date.now();
    bridge.deviceActivity.mockResolvedValue({
      actors: [
        { actor: "ACTOR0LOCAL1", ops: 8000, last_at_ms: now - 13 * 60_000, is_local: true },
        { actor: "ACTOR28EM7S", ops: 84, last_at_ms: now - 2 * 3_600_000, is_local: false },
      ],
      complete: false,
    });
    mount();
    await flush();
    expect(text()).toContain("This device");
    expect(text()).toContain("Device 28em7s");
    expect(text()).toContain("8,084 changes");
    expect(text()).toContain("8,000");
    expect(text()).toContain("13 min ago");
    expect(text()).toContain("Counts since the last snapshot on this device.");
    expect(document.body.querySelectorAll("[data-segment]")).toHaveLength(2);
  });

  it("says it is reading the op log while it loads", async () => {
    bridge.deviceActivity.mockReturnValue(new Promise(() => {}));
    mount();
    await flush();
    expect(text()).toContain("Reading the op log…");
  });
});

describe("merged edits", () => {
  it("renders nothing for an empty log", async () => {
    mount();
    await flush();
    expect(text()).not.toContain("No merged edits");
    expect(text()).not.toContain("Merged edits");
  });

  it("shows a load error without the empty-list sentence under it", async () => {
    bridge.mergedEdits.mockRejectedValue(new Error("log unreadable"));
    mount();
    await flush();
    expect(text()).toContain("log unreadable");
    expect(text()).not.toContain("No merged edits");
  });

  it("lists a merge and drops it after Undo", async () => {
    bridge.mergedEdits.mockResolvedValue([
      {
        id: "m1",
        page_id: "p",
        page_title: "Plans",
        block_id: "b",
        ours: "one",
        merged: "one two",
        peer_actor: "ACTORPEER001",
        at_ms: Date.now(),
      },
    ]);
    bridge.undoMergedEdit.mockResolvedValue(undefined);
    mount();
    await flush();
    expect(document.body.querySelector('[data-merge-id="m1"]')).not.toBeNull();
    expect(text()).toContain("Merged edits");
    buttonWithText("Undo").click();
    await flush();
    expect(bridge.undoMergedEdit).toHaveBeenCalledWith("m1");
    expect(document.body.querySelector('[data-merge-id="m1"]')).toBeNull();
  });
});

describe("export row", () => {
  it("exports and reports where the copy went", async () => {
    bridge.exportMarkdown.mockResolvedValue({ dir: "/x", pages: 2, assets: 1 });
    mount();
    await flush();
    buttonWithText("Export as Markdown").click();
    await flush();
    expect(bridge.exportMarkdown).toHaveBeenCalledTimes(1);
    expect(text()).toContain("2 pages and 1 attachment copied to /x");
  });

  it("shows the failure", async () => {
    bridge.exportMarkdown.mockRejectedValue(new Error("disk full"));
    mount();
    await flush();
    buttonWithText("Export as Markdown").click();
    await flush();
    expect(document.body.querySelector('[role="alert"]')?.textContent).toBe("disk full");
  });

  it("is the last thing in the scroll content", async () => {
    mount();
    await flush();
    const scroll = document.body.querySelector(".ios-scroll")!;
    expect(scroll.lastElementChild?.textContent).toContain("Export as Markdown");
  });
});

describe("device name", () => {
  it("edits inline and commits on blur only when it changed", async () => {
    mount();
    await flush();
    expect(text()).toContain("phone");
    button("Edit this device's name").click();
    await flush();
    const input = document.body.querySelector<HTMLInputElement>('input[aria-label="This device\'s name"]')!;
    input.blur();
    await flush();
    expect(store.has("outl.deviceName")).toBe(false);

    button("Edit this device's name").click();
    await flush();
    const again = document.body.querySelector<HTMLInputElement>('input[aria-label="This device\'s name"]')!;
    again.value = "Pocket";
    again.blur();
    await flush();
    expect(store.get("outl.deviceName")).toBe("Pocket");
    expect(text()).toContain("Pocket");
  });

  it("keeps what the user is typing when the OS name lands mid-edit", async () => {
    let resolveHost: (name: string) => void = () => {};
    bridge.hostname.mockReturnValue(new Promise<string>((r) => (resolveHost = r)));
    mount();
    await flush();
    button("Edit this device's name").click();
    await flush();
    const input = document.body.querySelector<HTMLInputElement>('input[aria-label="This device\'s name"]')!;
    input.value = "Pocket";
    resolveHost("phone");
    await flush();
    expect(input.value).toBe("Pocket");
    input.blur();
    await flush();
    expect(store.get("outl.deviceName")).toBe("Pocket");
  });
});

describe("refresh after a finished pass", () => {
  it("coalesces a burst of synced events into one refresh", async () => {
    mount();
    await flush();
    const before = bridge.peerList.mock.calls.length;
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    const pass = () => {
      emit({ phase: "received-ops", peer: "abcdef01", count: 3, nodes: [] });
      emit({ phase: "synced", peer: "abcdef01" });
    };
    pass();
    await vi.advanceTimersByTimeAsync(100);
    pass();
    await vi.advanceTimersByTimeAsync(400);
    pass();
    expect(bridge.peerList.mock.calls.length).toBe(before);
    await vi.advanceTimersByTimeAsync(1100);
    expect(bridge.peerList.mock.calls.length).toBe(before + 1);
  });

  it("does not recount after an idle pass that moved nothing", async () => {
    // The journal's 3 s poll runs one of these against every peer; a
    // recount each time is a full op-log census every three seconds.
    mount();
    await flush();
    const lists = bridge.peerList.mock.calls.length;
    const statuses = bridge.peerStatus.mock.calls.length;
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    for (let i = 0; i < 3; i++) {
      emit({ phase: "connecting", peer: "abcdef01" });
      emit({ phase: "pushed-ops", peer: "abcdef01", count: 0 });
      emit({ phase: "synced", peer: "abcdef01" });
      await vi.advanceTimersByTimeAsync(3000);
    }
    expect(bridge.peerList.mock.calls.length).toBe(lists);
    expect(bridge.peerStatus.mock.calls.length).toBe(statuses);
  });

  it("does not ask the backend for more than the open refresh at rest", async () => {
    mount();
    await flush();
    expect(bridge.peerList).toHaveBeenCalledTimes(1);
    expect(bridge.peerStatus).toHaveBeenCalledTimes(1);
    expect(bridge.deviceActivity).toHaveBeenCalledTimes(1);
    expect(bridge.listen.mock.calls.filter((c) => c[0] === "sync-progress")).toHaveLength(1);
  });
});

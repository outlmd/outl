/**
 * The long-press menu is the OS's when the app has one, and the HTML
 * sheet when it does not.
 *
 * Every long-press entry point (a block, a backlink row, a page in the
 * switcher) mounts `<BlockContextMenu>`, so this is where the choice is
 * made, once. The fallback is the half that matters most: a browser,
 * Vitest, or a bridge that is missing or throws must still get a menu,
 * or the actions behind it become unreachable.
 */
import { render } from "solid-js/web";
import { createSignal } from "solid-js";
import { afterEach, describe, expect, it, vi } from "vitest";

import { BlockContextMenu, type BlockContextAction } from "./BlockContextMenu";
import {
  setNativeMenuBackend,
  type NativeMenuBackend,
  type NativeMenuEntry,
  type NativeMenuSection,
} from "../lib/native-menu";

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  setNativeMenuBackend(null);
  document.body.innerHTML = "";
});

function action(id: string, extra: Partial<BlockContextAction> = {}): BlockContextAction {
  return { id, label: id, iconPath: "M0 0", onSelect: vi.fn(), ...extra };
}

function mount(actions: BlockContextAction[], onClose = vi.fn()) {
  const host = document.createElement("div");
  document.body.appendChild(host);
  dispose = render(
    () => <BlockContextMenu open actions={actions} onClose={onClose} />,
    host,
  );
  return { host, onClose };
}

const sheet = (host: HTMLElement) => host.querySelector(".outl-sheet-up");

/** A backend that accepts, records what it was handed and lets the
 *  test answer for the user. */
function fakeNative() {
  const seen: NativeMenuEntry[][] = [];
  let answer: ((id: string | null) => void) | null = null;
  const backend: NativeMenuBackend = {
    open(sections: NativeMenuSection[], _anchor, done) {
      seen.push(sections.flatMap((s) => s.items as NativeMenuEntry[]));
      answer = done;
      return true;
    },
  };
  setNativeMenuBackend(backend);
  return { seen, pick: (id: string | null) => answer!(id) };
}

describe("with a native menu", () => {
  it("hands the enabled rows to native and draws no HTML sheet", () => {
    const native = fakeNative();
    const { host } = mount([
      action("Indent"),
      action("Move up", { enabled: () => false }),
      action("Delete", { destructive: true }),
    ]);
    expect(sheet(host)).toBeNull();
    expect(native.seen).toEqual([
      [
        { id: "Indent", label: "Indent", destructive: false, section: "other", symbol: null },
        { id: "Delete", label: "Delete", destructive: true, section: "danger", symbol: null },
      ],
    ]);
  });

  it("closes, then runs the picked row", async () => {
    const native = fakeNative();
    const order: string[] = [];
    const row = action("Indent", { onSelect: () => order.push("select") });
    mount([row], vi.fn(() => order.push("close")));
    native.pick("Indent");
    await Promise.resolve();
    expect(order).toEqual(["close", "select"]);
  });

  it("closes on cancel and runs nothing", async () => {
    const native = fakeNative();
    const row = action("Indent");
    const { onClose } = mount([row]);
    native.pick(null);
    await Promise.resolve();
    expect(onClose).toHaveBeenCalledOnce();
    expect(row.onSelect).not.toHaveBeenCalled();
  });

  it("opens again on the next long-press", () => {
    const native = fakeNative();
    const [open, setOpen] = createSignal(true);
    const host = document.createElement("div");
    document.body.appendChild(host);
    dispose = render(
      () => (
        <BlockContextMenu open={open()} actions={[action("Indent")]} onClose={() => setOpen(false)} />
      ),
      host,
    );
    native.pick(null);
    setOpen(true);
    expect(native.seen).toHaveLength(2);
  });
});

describe("falling back to the HTML sheet", () => {
  it("draws the sheet where there is no native side (browser, Vitest)", () => {
    const { host } = mount([action("Indent")]);
    expect(sheet(host)).not.toBeNull();
  });

  it("draws the sheet when the backend has no menu", () => {
    setNativeMenuBackend({ open: () => false });
    const { host } = mount([action("Indent")]);
    expect(sheet(host)).not.toBeNull();
  });

  it("draws the sheet when the bridge throws", () => {
    setNativeMenuBackend({
      open: () => {
        throw new Error("bridge gone");
      },
    });
    const { host } = mount([action("Indent")]);
    expect(sheet(host)).not.toBeNull();
  });
});

/**
 * iOS's own long-press, end to end through the real pieces: the
 * recogniser registers the row, native asks for the rows of what it
 * held, the caller's signal mounts the real `<BlockContextMenu>`, and the
 * menu it opens is the one native gets back, synchronously.
 *
 * `native-menu.test.ts` drives the request with an `open` that calls
 * `openNativeMenu` itself; this one proves the caller's path (a setter,
 * the menu's `createComputed`) still opens inside the request. If that
 * path is ever deferred, native gets `null` and the HTML sheet pops up
 * instead, and only this test notices.
 */
import { render } from "solid-js/web";
import { createSignal } from "solid-js";
import { afterEach, describe, expect, it, vi } from "vitest";

import { BlockContextMenu, type BlockContextAction } from "./BlockContextMenu";
import { createLongPress } from "../lib/long-press";
import {
  answerNativeMenuRequest,
  flushNativeMenuTargets,
  installNativeContextMenu,
  resetNativeMenu,
} from "../lib/native-menu";

type Win = Window & {
  webkit?: { messageHandlers?: Record<string, { postMessage?: (m: unknown) => void }> };
  __outlApplyContextMenu?: (raw: unknown) => void;
  __outlContextMenu?: unknown;
  __outlContextMenuRows?: unknown;
};
const win = () => window as unknown as Win;

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  resetNativeMenu();
  delete win().webkit;
  delete win().__outlApplyContextMenu;
  delete win().__outlContextMenu;
  delete win().__outlContextMenuRows;
  document.body.innerHTML = "";
});

function action(id: string, extra: Partial<BlockContextAction> = {}): BlockContextAction {
  return { id, label: id, iconPath: "M0 0", onSelect: vi.fn(), ...extra };
}

function mountRow(actions: BlockContextAction[]) {
  const postMessage = vi.fn();
  win().webkit = { messageHandlers: { outlContextMenu: { postMessage } } };
  installNativeContextMenu();
  win().__outlApplyContextMenu!({ interaction: true });

  const host = document.createElement("div");
  document.body.appendChild(host);
  const [open, setOpen] = createSignal(false);
  let rowEl: HTMLDivElement | undefined;
  dispose = render(() => {
    const press = createLongPress({ onLongPress: () => setOpen(true), menu: "block" });
    return (
      <>
        {/* An explicit ref beside the binding's, as the backlink row has. */}
        <div ref={rowEl} data-row {...press.bind()}>
          row
        </div>
        <BlockContextMenu open={open()} actions={actions} onClose={() => setOpen(false)} />
      </>
    );
  }, host);
  rowEl!.getBoundingClientRect = () =>
    ({ left: 0, top: 10, width: 300, height: 40, right: 300, bottom: 50 }) as DOMRect;
  flushNativeMenuTargets();
  const sent = postMessage.mock.calls
    .map((c) => c[0] as { targets?: { id: number }[] } | null)
    .filter((m) => m?.targets)
    .at(-1);
  return { host, open, rowEl: rowEl!, targets: sent?.targets ?? [] };
}

describe("iOS's long-press through the real menu", () => {
  it("keeps the row's own ref and registers it as a target", () => {
    const { rowEl, targets } = mountRow([action("Indent")]);
    expect(rowEl.hasAttribute("data-row")).toBe(true);
    expect(targets).toHaveLength(1);
  });

  it("answers native with the rows the caller's menu opens, and mounts no sheet", async () => {
    const indent = action("indent", { label: "Indent" });
    const del = action("delete", { label: "Delete", destructive: true });
    const { host, open, targets } = mountRow([del, indent]);

    const raw = answerNativeMenuRequest(targets[0].id);
    expect(raw).not.toBeNull();
    const reply = JSON.parse(raw!) as {
      token: number;
      sections: { section: string; items: { id: string }[] }[];
    };
    expect(open()).toBe(true);
    expect(reply.sections.map((s) => s.section)).toEqual(["structure", "danger"]);
    expect(host.querySelector(".outl-sheet-up")).toBeNull();

    win().__outlApplyContextMenu!({ token: reply.token, id: "delete" });
    expect(open()).toBe(false);
    await Promise.resolve();
    expect(del.onSelect).toHaveBeenCalledOnce();
    expect(indent.onSelect).not.toHaveBeenCalled();
  });

  it("closes the caller's menu when native reports the menu ended", () => {
    const { open, targets } = mountRow([action("indent", { label: "Indent" })]);
    const reply = JSON.parse(answerNativeMenuRequest(targets[0].id)!) as { token: number };
    win().__outlApplyContextMenu!({ token: reply.token, id: null });
    expect(open()).toBe(false);
  });

  it("is no target once the row is disposed", () => {
    const { targets } = mountRow([action("indent")]);
    dispose!();
    dispose = undefined;
    expect(answerNativeMenuRequest(targets[0].id)).toBeNull();
  });
});

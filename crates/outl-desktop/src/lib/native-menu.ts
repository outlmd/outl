/**
 * Right-click menus drawn by the OS, not by the webview.
 *
 * Every context menu in this client goes through `openNativeMenu`, which
 * builds a `@tauri-apps/api/menu` popup at the cursor. `core:menu:default`
 * already grants `new` and `popup`, so no Rust command sits behind it.
 *
 * The rows are the caller's; their labels come from
 * `@outl/shared/context-actions`, so a row reads the same here and in
 * mobile's long-press sheet.
 *
 * `setNativeMenuBackend` is the seam the tests use: the real menu cannot
 * be opened, or clicked, from Vitest.
 */
import { Menu } from "@tauri-apps/api/menu";

/** One row a caller hands in. */
export type NativeMenuRow =
  | {
      id: string;
      label: string;
      /** Drawn last, after a separator: a native menu cannot paint a
       *  row red, so its position is the warning. */
      destructive?: boolean;
      onSelect: () => void;
    }
  /** The OS's own Copy, which copies whatever text is selected in the
   *  webview, exactly as the webview's menu used to. */
  | { predefined: "Copy" };

/** What the backend is asked to build, in drawing order. */
export type NativeMenuEntry =
  | { kind: "item"; id: string; text: string; action: () => void }
  | { kind: "predefined"; item: "Copy" | "Separator" };

/** An open menu, so the next one can close it first. */
export interface NativeMenuHandle {
  close(): Promise<void>;
}

export interface NativeMenuBackend {
  /** Build `entries` and pop them up at the cursor. */
  open(entries: NativeMenuEntry[]): Promise<NativeMenuHandle>;
}

/** App-menu clicks are routed by id in `menu.rs`; a popup id must never
 *  collide with one of those. */
const ID_PREFIX = "ctx:";

const tauriBackend: NativeMenuBackend = {
  async open(entries) {
    const menu = await Menu.new({
      items: entries.map((e) =>
        e.kind === "item"
          ? { id: e.id, text: e.text, action: () => e.action() }
          : { item: e.item },
      ),
    });
    await menu.popup();
    return menu;
  },
};

let backend: NativeMenuBackend = tauriBackend;
let current: NativeMenuHandle | null = null;
/** Menus asked for so far, bumped before the first `await`, so a
 *  listener later in the same event can tell whether one opened. */
let requests = 0;

export function nativeMenuRequests(): number {
  return requests;
}

/** Swap the backend; `null` restores the real one. Tests only. */
export function setNativeMenuBackend(next: NativeMenuBackend | null): void {
  backend = next ?? tauriBackend;
  current = null;
}

/** The rows in drawing order: the caller's order, destructive rows last. */
export function layoutNativeMenu(rows: NativeMenuRow[]): NativeMenuEntry[] {
  const toEntry = (row: NativeMenuRow): NativeMenuEntry =>
    "predefined" in row
      ? { kind: "predefined", item: row.predefined }
      : { kind: "item", id: ID_PREFIX + row.id, text: row.label, action: row.onSelect };
  const isDestructive = (row: NativeMenuRow) => !("predefined" in row) && row.destructive === true;
  const ordinary = rows.filter((r) => !isDestructive(r)).map(toEntry);
  const destructive = rows.filter(isDestructive).map(toEntry);
  if (ordinary.length === 0 || destructive.length === 0) return [...ordinary, ...destructive];
  return [...ordinary, { kind: "predefined", item: "Separator" }, ...destructive];
}

/**
 * Pop up `rows` at the cursor. Resolves `false` when there was nothing
 * to show, and rejects when the OS refused, so the caller can put that
 * on the status line instead of leaving a right-click that did nothing.
 */
export async function openNativeMenu(rows: NativeMenuRow[]): Promise<boolean> {
  if (rows.length === 0) return false;
  requests += 1;
  const previous = current;
  current = null;
  // A menu that failed to close is already gone from the screen; it
  // must not stop the one the user just asked for.
  await previous?.close().catch(() => {});
  current = await backend.open(layoutNativeMenu(rows));
  return true;
}

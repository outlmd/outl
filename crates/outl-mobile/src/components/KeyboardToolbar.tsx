import { createMemo, For, type JSX } from "solid-js";
import {
  PINNED_FIRST,
  PINNED_LAST,
  readSnapshotFromStore,
  resolveContextItems,
  isToolbarAction,
  TOOLBAR_META,
  type ToolbarCommandDescriptor,
  type ToolbarContext,
} from "@outl/shared/toolbar";

import { builtinCommandDescriptors } from "../lib/toolbar-commands";
import { FadingScrollRow } from "./FadingScrollRow";
import { ToolbarGlyph } from "./ToolbarGlyph";

/**
 * Web-rendered keyboard accessory bar — the cross-platform successor to
 * the iOS-only native `OutlToolbarView`. Renders the same Bear-style pill
 * (pinned `+` / MFU-scrolled middle / pinned "hide keyboard") straight in
 * the webview, so iOS and Android share one implementation.
 *
 * It ships on **Android** first (there is no `inputAccessoryView` to
 * swizzle there); iOS keeps its native bar until this is device-validated,
 * at which point the Swift bar retires and this becomes the only one.
 *
 * Keyboard docking is owned by the parent `<KeyboardAccessory />`; this is
 * just the pill. The catalog + ordering live in `@outl/shared/toolbar`, so
 * this file is pure chrome (icons + capsule + the focus-preserving tap
 * glue).
 *
 * **The stored layout is read once per mount and never during a session.**
 * The parent gates this component on `editingId()`, so a mount *is* an
 * editing session. Re-reading after a tap moved the button the user had
 * just hit out from under their finger (issue #269). The row does follow
 * the caret's `context`, but always against that one snapshot, so MFU
 * only acts on new counts at the next session.
 */
export function KeyboardToolbar(props: {
  context: ToolbarContext;
  /** `null` until the plugin list loaded; app commands show meanwhile. */
  commands: readonly ToolbarCommandDescriptor[] | null;
  /** A builtin action, `cmd:<action>` or `plugin:<id>:<command>`. */
  onAction: (id: string) => void;
}): JSX.Element {
  const snapshot = readSnapshotFromStore();
  const commands = () => props.commands ?? builtinCommandDescriptors();
  const items = createMemo(() =>
    resolveContextItems(props.context, snapshot, commands()),
  );

  // The tap is counted by `dispatchToolbarAction`, which both bars fire
  // through — counting here too would double every Android tap.
  function fire(id: string) {
    props.onAction(id);
  }

  return (
    <div class="outl-kb-capsule pointer-events-auto flex max-w-full items-center gap-1 rounded-full bg-(--color-outl-bg-elev) px-2 py-1 shadow-[var(--shadow-capsule)]">
      <ToolbarButton id={PINNED_FIRST} label={TOOLBAR_META[PINNED_FIRST].label} onFire={fire} />
      <FadingScrollRow resetKey={props.context}>
        <For each={items()}>
          {(item) => (
            <ToolbarButton
              id={item.id}
              label={item.label}
              icon={commands().find((c) => c.id === item.id)?.icon}
              onFire={fire}
            />
          )}
        </For>
      </FadingScrollRow>
      <ToolbarButton id={PINNED_LAST} label={TOOLBAR_META[PINNED_LAST].label} onFire={fire} />
    </div>
  );
}

function ToolbarButton(props: {
  id: string;
  label: string;
  icon?: string;
  onFire: (id: string) => void;
}): JSX.Element {
  const destructive = () => {
    if (!isToolbarAction(props.id)) return false;
    const { style } = TOOLBAR_META[props.id];
    return style.kind === "symbol" && style.destructive === true;
  };
  return (
    <button
      type="button"
      aria-label={props.label}
      title={props.label}
      class="flex h-9 w-10 shrink-0 items-center justify-center rounded-full active:bg-(--color-outl-border)/30"
      // Never both: `fg` comes later in the stylesheet and would win.
      classList={{
        "text-(--color-outl-fg)": !destructive(),
        "text-(--color-outl-destructive)": destructive(),
      }}
      // preventDefault on pointerdown keeps focus in the textarea — a
      // plain button tap would blur it and dismiss the soft keyboard,
      // which is exactly what a keyboard accessory must never do. The
      // click still fires (default-prevented focus shift ≠ prevented
      // click), so the action runs with the keyboard still up.
      onPointerDown={(e) => e.preventDefault()}
      onClick={() => props.onFire(props.id)}
    >
      <ToolbarGlyph id={props.id} icon={props.icon} />
    </button>
  );
}

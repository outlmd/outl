/**
 * "Keyboard Toolbar" subpage: which buttons each editing context shows,
 * and in which order. Per-device state in `localStorage`, owned by
 * `@outl/shared/toolbar`; this page only reads it back after each edit.
 * The two pinned buttons are never listed.
 */

import { For, Show, createMemo, createSignal, onMount, type JSX } from "solid-js";
import { Portal } from "solid-js/web";
import {
  addCommandInStore,
  isOrderLocked,
  listContextEntries,
  lockTextOrderInStore,
  readSnapshotFromStore,
  removeCommandInStore,
  reorderInStore,
  restoreDefaultInStore,
  setHiddenInStore,
  TOOLBAR_CONTEXTS,
  unlockOrderInStore,
  type ToolbarContext,
} from "@outl/shared/toolbar";

import { haptic } from "../../lib/haptics";
import { builtinCommandDescriptors, loadToolbarCommands } from "../../lib/toolbar-commands";
import { ConfirmDialog } from "../ConfirmDialog";
import { ActionRow, GroupFooter, InsetGroup, SegmentedControl, SwitchRow } from "./ios-list";
import { ToolbarCommandPicker } from "./ToolbarCommandPicker";
import { ToolbarItemRow } from "./ToolbarItemRow";
import { ToolbarPreview } from "./ToolbarPreview";
import { createRowDrag, moveItem, rowShift } from "./toolbar-reorder";

const CONTEXT_LABEL: Record<ToolbarContext, string> = {
  text: "Text",
  code: "Code",
  table: "Table",
};

export function ToolbarSettingsPage(): JSX.Element {
  const [context, setContext] = createSignal<ToolbarContext>("text");
  const [snapshot, setSnapshot] = createSignal(readSnapshotFromStore());
  const [locked, setLocked] = createSignal(isOrderLocked());
  const [commands, setCommands] = createSignal(builtinCommandDescriptors());
  /** Until plugins have answered, a missing command is not yet "Unavailable". */
  const [loaded, setLoaded] = createSignal(false);
  const [picking, setPicking] = createSignal(false);
  const [confirming, setConfirming] = createSignal(false);

  onMount(() => {
    void loadToolbarCommands()
      .then(setCommands)
      // The built-in commands stay.
      .catch(() => {})
      .finally(() => setLoaded(true));
  });

  const entries = createMemo(() => listContextEntries(context(), snapshot(), commands()));
  const ids = createMemo(() => entries().map((e) => e.id));
  const byId = createMemo(() => new Map(entries().map((e) => [e.id, e])));
  const visible = () => entries().filter((e) => e.available && !e.hidden);
  const iconOf = (id: string) => commands().find((c) => c.id === id)?.icon;
  const addable = () => commands().filter((c) => !byId().has(c.id));

  function refresh() {
    setSnapshot(readSnapshotFromStore());
    setLocked(isOrderLocked());
  }

  function move(from: number, to: number) {
    haptic("light");
    reorderInStore(context(), moveItem(ids(), from, to));
    refresh();
  }

  const rows = createRowDrag(move);

  function offsetOf(index: number): number {
    const d = rows.drag();
    if (!d) return 0;
    return index === d.from ? d.dy : rowShift(index, d.from, d.to, d.height);
  }

  function toggleLock() {
    haptic("light");
    // Locking freezes what is on screen; unlocking removes only the lock.
    if (locked()) unlockOrderInStore();
    else lockTextOrderInStore(ids());
    refresh();
  }

  function restore() {
    restoreDefaultInStore(context());
    setConfirming(false);
    refresh();
  }

  return (
    <>
      <SegmentedControl
        label="Editing context"
        options={TOOLBAR_CONTEXTS.map((value) => ({ value, label: CONTEXT_LABEL[value] }))}
        value={context()}
        onSelect={(next) => {
          haptic("selection");
          setContext(next);
        }}
      />

      <ToolbarPreview context={context()} entries={visible()} iconOf={iconOf} />

      <InsetGroup
        header="Buttons"
        footer="New line and Hide keyboard always stay. Changes apply the next time the keyboard opens."
      >
        <div data-toolbar-list>
          <For each={ids()}>
            {(id, index) => (
              <Show when={byId().get(id)}>
                {(entry) => (
                  <ToolbarItemRow
                    entry={entry()}
                    icon={iconOf(id)}
                    unavailable={!entry().available && loaded()}
                    first={index() === 0}
                    last={index() === ids().length - 1}
                    dragging={rows.drag()?.from === index()}
                    sorting={rows.drag() !== null}
                    offset={offsetOf(index())}
                    onDragStart={(e) => {
                      haptic("selection");
                      rows.start(e, index());
                    }}
                    onDragMove={rows.move}
                    onDragEnd={rows.drop}
                    onDragCancel={rows.cancel}
                    onMoveUp={() => move(index(), index() - 1)}
                    onMoveDown={() => move(index(), index() + 1)}
                    onToggle={() => {
                      haptic("light");
                      setHiddenInStore(context(), id, !entry().hidden);
                      refresh();
                    }}
                    onRemove={() => {
                      haptic("light");
                      removeCommandInStore(context(), id);
                      refresh();
                    }}
                  />
                )}
              </Show>
            )}
          </For>
        </div>
      </InsetGroup>

      <InsetGroup>
        <ActionRow label="+ Add Command" onClick={() => setPicking(true)} />
      </InsetGroup>

      <Show when={context() === "text"}>
        <InsetGroup>
          <SwitchRow on={locked()} onToggle={toggleLock} label="Lock Button Order" />
        </InsetGroup>
        <div class="-mt-6 mb-6">
          <GroupFooter>
            When off, the text buttons you use most move to the front.
          </GroupFooter>
        </div>
      </Show>

      <InsetGroup>
        <ActionRow label="Restore Default" destructive onClick={() => setConfirming(true)} />
      </InsetGroup>

      <Show when={picking()}>
        <ToolbarCommandPicker
          commands={addable()}
          onClose={() => setPicking(false)}
          onPick={(id) => {
            haptic("light");
            addCommandInStore(context(), id);
            setPicking(false);
            refresh();
          }}
        />
      </Show>

      {/* On `body`: the pushed page's slide animation would otherwise
          become the containing block of this fixed overlay. */}
      <Portal>
        <ConfirmDialog
          open={confirming()}
          title="Restore Default?"
          message={`The ${CONTEXT_LABEL[context()]} toolbar goes back to its original buttons and order.`}
          confirmLabel="Restore"
          onConfirm={restore}
          onCancel={() => setConfirming(false)}
        />
      </Portal>
    </>
  );
}

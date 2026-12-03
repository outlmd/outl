/**
 * "This device's name": a quiet row that turns into an input on tap.
 *
 * The name is what the other device lists this one as. It commits on blur
 * or Enter and only when it changed, so opening the editor and leaving it
 * does not turn the OS-suggested name into a user-chosen one. The input is
 * 16px, because iOS zooms the page for anything smaller.
 */

import { Show, createSignal } from "solid-js";

import { PencilIcon } from "./icons";

interface DeviceNameRowProps {
  value: string;
  onCommit: (value: string) => void;
}

export function DeviceNameRow(props: DeviceNameRowProps) {
  const [editing, setEditing] = createSignal(false);
  let cancelled = false;

  function finish(input: HTMLInputElement) {
    const next = input.value;
    setEditing(false);
    if (!cancelled && next !== props.value) props.onCommit(next);
    cancelled = false;
  }

  return (
    <div class="mb-5 flex min-h-11 items-center justify-between gap-3">
      <span class="shrink-0 text-[13px] text-(--color-outl-fg-dim)">This device's name</span>
      <Show
        when={editing()}
        fallback={
          <button
            type="button"
            aria-label="Edit this device's name"
            onClick={() => setEditing(true)}
            class="flex min-h-11 min-w-0 items-center gap-1.5 text-[15px] font-medium text-(--color-outl-fg) active:opacity-60"
          >
            <span class="truncate" classList={{ "text-(--color-outl-fg-dim)": !props.value }}>
              {props.value || "mobile"}
            </span>
            <span class="shrink-0 text-(--color-outl-fg-dim)">
              <PencilIcon />
            </span>
          </button>
        }
      >
        <input
          type="text"
          aria-label="This device's name"
          value={props.value}
          placeholder="mobile"
          autocapitalize="none"
          autocorrect="off"
          ref={(el) => queueMicrotask(() => el.focus())}
          onBlur={(e) => finish(e.currentTarget)}
          onKeyDown={(e) => {
            if (e.key === "Enter") e.currentTarget.blur();
            if (e.key === "Escape") {
              cancelled = true;
              e.currentTarget.blur();
            }
          }}
          class="min-h-11 min-w-0 flex-1 rounded-lg border border-(--color-outl-border) bg-(--color-outl-bg-elev) px-2.5 text-right text-[16px] text-(--color-outl-fg) outline-none focus:border-(--color-outl-accent)"
        />
      </Show>
    </div>
  );
}

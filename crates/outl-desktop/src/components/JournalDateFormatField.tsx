import { type JSX, Show } from "solid-js";

/**
 * The `[calendar] journal_title_format` row of the Settings modal.
 * Display only: the backend validates on Save, and `rejected` says the
 * stored pattern was dropped at boot.
 */
export function JournalDateFormatField(props: {
  value: string;
  rejected: boolean;
  onInput: (value: string) => void;
}): JSX.Element {
  return (
    <label class="block">
      <div class="mb-1 text-chrome font-medium">Journal date format</div>
      <input
        type="text"
        aria-label="Journal date format"
        placeholder="YYYY-MM-DD"
        value={props.value}
        onInput={(e) => props.onInput(e.currentTarget.value)}
        class="w-full rounded border border-(--color-outl-fg)/15 bg-(--color-outl-fg)/5 px-2 py-1 text-chrome outline-none focus:border-(--color-outl-fg)/30"
      />
      <div class="mt-1 text-chrome-secondary opacity-50">
        Display only. Empty shows YYYY-MM-DD. Files and refs keep YYYY-MM-DD.
      </div>
      <Show when={props.rejected}>
        <div class="mt-1 text-chrome-secondary" role="status">
          Not a valid pattern, showing YYYY-MM-DD.
        </div>
      </Show>
    </label>
  );
}

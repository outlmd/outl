import {
  OPEN_FAILED_CHOOSE_LABEL,
  OPEN_FAILED_HEADING,
  OPEN_FAILED_RETRY_LABEL,
  type WorkspaceOpenFailure,
} from "@outl/shared/boot";

/**
 * What a returning user sees when the boot open failed: the configured
 * folder is gone, or the open errored. Without it the loading screen
 * spun forever and nothing said why (#717).
 *
 * Dumb on purpose. `App` owns the calls and the in-flight flag, and
 * puts a failed retry's new reason back into `failure` (same folder, so
 * same fact). A failed "Choose another folder" is about a different
 * folder, so it arrives as `pickError` and is shown apart: folded into
 * `failure`, the old path sat above the new folder's error. The wording
 * is `@outl/shared/boot`'s, shared with the phone.
 */
export function WorkspaceOpenFailed(props: {
  failure: WorkspaceOpenFailure;
  busy: boolean;
  /** Why the folder picked to replace this one did not open either. */
  pickError: string | null;
  onRetry: () => void;
  onChoose: () => void;
}) {
  return (
    <div class="flex h-full flex-col items-center justify-center gap-5 p-8">
      <h1 class="text-xl font-semibold">{OPEN_FAILED_HEADING}</h1>
      <div class="flex max-w-xl flex-col gap-2 text-center text-chrome">
        <code class="break-all rounded bg-(--color-outl-fg)/10 px-2 py-1">
          {props.failure.path}
        </code>
        <p class="text-(--color-outl-destructive)">{props.failure.reason}</p>
        {props.pickError && (
          <p data-pick-error class="text-(--color-outl-destructive)">
            {props.pickError}
          </p>
        )}
      </div>
      <div class="flex gap-3">
        <button
          type="button"
          onClick={() => props.onRetry()}
          disabled={props.busy}
          class="rounded-md bg-(--color-outl-fg)/10 px-4 py-2 text-chrome font-medium active:bg-(--color-outl-fg)/15 disabled:opacity-50"
        >
          {OPEN_FAILED_RETRY_LABEL}
        </button>
        <button
          type="button"
          onClick={() => props.onChoose()}
          disabled={props.busy}
          class="rounded-md bg-(--color-outl-fg)/10 px-4 py-2 text-chrome font-medium active:bg-(--color-outl-fg)/15 disabled:opacity-50"
        >
          {OPEN_FAILED_CHOOSE_LABEL}
        </button>
      </div>
    </div>
  );
}

import type { JSX } from "solid-js";

import { answerLinkAppend, linkAppendQuestion } from "./Journal.link-append";
import { ConfirmDialog } from "./ConfirmDialog";

/**
 * The question an `outl://daily/…?append=…` link raises: who is asking,
 * and the exact markdown they want added.
 *
 * Presentational over the module-level queue in `Journal.link-append.ts`.
 * The wording is `@outl/shared/api/link-append-flow`'s (`linkAppendCopy`);
 * this only draws it. The markdown goes through `ConfirmDialog`'s
 * `detail` as a text node, so a sender cannot style or script the prompt
 * that asks the user to trust it.
 *
 * Add is not destructive, hence the accent tone. Backdrop, Escape and
 * Cancel all answer `false`, which cancels the proposal.
 */
export function DeepLinkAppendDialog(): JSX.Element {
  return (
    <ConfirmDialog
      open={linkAppendQuestion() !== null}
      title={linkAppendQuestion()?.label ?? ""}
      message={linkAppendQuestion()?.message ?? ""}
      detail={linkAppendQuestion()?.detail}
      confirmLabel={linkAppendQuestion()?.confirmLabel}
      tone="accent"
      onCancel={() => answerLinkAppend(false)}
      onConfirm={() => answerLinkAppend(true)}
    />
  );
}

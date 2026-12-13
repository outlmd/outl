/**
 * When the workspace could not be opened at boot.
 *
 * The backend's opener used to log the failure and return, so a client
 * behind the loading screen waited on a readiness latch nobody would
 * ever flip (issue #717). The reason is now latched in Rust and read
 * through `workspace_open_failure`; the wording lives here, once, so
 * the two GUI clients cannot say different things about the same
 * condition.
 */
import { invoke } from "@tauri-apps/api/core";

/**
 * Why the boot opener failed. Mirror of
 * `outl_tauri_shared::WorkspaceOpenFailure`, pinned by that crate's
 * `tests/wire_mirrors.rs`.
 */
export interface WorkspaceOpenFailure {
  path: string;
  reason: string;
}

/**
 * The opener's failure, or `null` while it is still opening or after it
 * succeeded.
 *
 * Rejects on a backend built before the command existed; callers treat
 * that as "no failure", which is exactly what that backend means.
 */
export function workspaceOpenFailure(): Promise<WorkspaceOpenFailure | null> {
  return invoke<WorkspaceOpenFailure | null>("workspace_open_failure");
}

/** Heading of the failure screen. */
export const OPEN_FAILED_HEADING = "outl couldn't open your workspace";

/** Retry button: opens the same folder again. */
export const OPEN_FAILED_RETRY_LABEL = "Try again";

/** Escape hatch: pick a different folder. */
export const OPEN_FAILED_CHOOSE_LABEL = "Choose another folder";

/**
 * One line for a surface with no room for the screen (the phone's
 * load-failed state). Path and reason verbatim: the reason is the only
 * thing that tells the user what to fix.
 */
export function openFailedMessage(failure: WorkspaceOpenFailure): string {
  return `${OPEN_FAILED_HEADING} (${failure.path}): ${failure.reason}`;
}

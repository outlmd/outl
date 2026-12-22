/**
 * The update click, shared by the desktop modal and the mobile sheet.
 *
 * `start` asks first (`confirm`) and does nothing on a no. The first call then always passes `approved: []`. When the new version asks for
 * permissions the user has not approved, `pending()` holds them and nothing
 * is installed until `allow()` (an explicit click) calls again with exactly
 * that list. `decline()` only forgets them: no backend call.
 *
 * The backend answers with what is missing from the list it got, so a second
 * ask (the author published again in between) shows the first list too.
 * Otherwise each yes would drop the previous one and the update never ends.
 */
import { createSignal } from "solid-js";

import { pluginUpdate } from "../api/commands-plugins";

export interface PendingApproval {
  id: string;
  version: string;
  permissions: string[];
}

/** What the user is asked to confirm before an update starts. */
export interface UpdateRequest {
  id: string;
  name: string;
  from: string;
  to: string;
}

/**
 * `run` is the client's busy wrapper (it refreshes the list and shows errors).
 * `confirm` is the client's own dialog: it resolves `false` on cancel.
 */
export function createUpdateFlow(
  run: (id: string, fn: () => Promise<unknown>) => Promise<void>,
  confirm: (req: UpdateRequest) => Promise<boolean>,
) {
  const [pending, setPending] = createSignal<PendingApproval | null>(null);

  // Which row is mid-update, so only its button reads "updating…" (the busy
  // id also covers enable, remove and resume).
  const [updating, setUpdating] = createSignal<string | null>(null);

  const call = (id: string, approved: string[]) =>
    run(id, async () => {
      setUpdating(id);
      try {
        const out = await pluginUpdate(id, approved);
        setPending(
          out.status === "needs_approval"
            ? { id, version: out.version, permissions: [...approved, ...out.permissions] }
            : null,
        );
      } finally {
        setUpdating(null);
      }
    });

  return {
    pending,
    updating,
    start: async (req: UpdateRequest) => {
      if (await confirm(req)) await call(req.id, []);
    },
    allow: () => {
      const p = pending();
      // Kept until the call answers: a run refused because another row is busy,
      // or one that failed, must not swallow the user's yes.
      return p ? call(p.id, p.permissions) : Promise.resolve();
    },
    decline: () => setPending(null),
  };
}

/** The words of the confirmation, so both clients ask the same thing. */
export function updateConfirmCopy(req: UpdateRequest): { title: string; message: string } {
  return {
    title: `Update ${req.name} to ${req.to}?`,
    message: `${req.from} → ${req.to}. Settings, secrets and stored data are kept.`,
  };
}

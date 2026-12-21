/**
 * One run per key at a time.
 *
 * A plugin command can take seconds now that the host no longer holds the
 * workspace while it runs, so a chord, a slash row or a palette pick can be
 * triggered again before the first one answers. The second trigger is
 * ignored, not queued: running the same command twice is never what a
 * repeated keypress means. `running()` is reactive, for a status indicator.
 */
import { createSignal } from "solid-js";

export function createSingleFlight() {
  const [running, setRunning] = createSignal<readonly string[]>([]);

  /** Runs `fn` unless `key` is in flight; resolves `undefined` when ignored. */
  async function run<T>(key: string, fn: () => Promise<T>): Promise<T | undefined> {
    if (running().includes(key)) return undefined;
    setRunning((keys) => [...keys, key]);
    try {
      return await fn();
    } finally {
      setRunning((keys) => keys.filter((k) => k !== key));
    }
  }

  return { run, running };
}

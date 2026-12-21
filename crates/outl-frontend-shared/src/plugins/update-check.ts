/**
 * "Plugin updates available" count, shared by both clients.
 *
 * The backend asks the registry (network), so the check is rationed: once
 * now, then at most once in 24 h. A laptop sleeps through a 24 h timer, so
 * what runs is an hourly look, plus one on every return to visible, that asks
 * only when 24 h have passed since the last good answer. A failed check is
 * silent and retried on a later look, never sooner than an hour.
 */
import { createSignal } from "solid-js";

import { hasActionableUpdate, pluginUpdates } from "../api/commands-plugins";
import type { RegistryItem } from "../api/plugins";

const HOUR = 3_600_000;
const DAY = 24 * HOUR;

const [count, setCount] = createSignal(0);
/** How many installed plugins have an update this outl can run. */
export const pluginUpdateCount = count;

// Each recheck or marketplace listing starts a new generation; an answer from
// an older one (another workspace, or a list the user already sees) is dropped.
let generation = 0;
let inFlight: number | null = null;
let lastOk: number | null = null;
let lastTry: number | null = null;

async function check(): Promise<void> {
  const mine = generation;
  inFlight = mine;
  lastTry = Date.now();
  try {
    const updates = await pluginUpdates();
    if (mine !== generation) return;
    lastOk = Date.now();
    setCount(updates.length);
  } catch (error) {
    console.warn("plugin_updates failed", error);
  } finally {
    if (inFlight === mine) inFlight = null;
  }
}

function look(): void {
  if (inFlight === generation) return;
  const now = Date.now();
  if (lastOk !== null && now - lastOk < DAY) return;
  if (lastTry !== null && now - lastTry < HOUR) return;
  void check();
}

/** Forget what was learned and ask again now: the workspace changed. */
export function recheckPluginUpdates(): void {
  generation += 1;
  lastOk = null;
  lastTry = null;
  setCount(0);
  void check();
}

/** The marketplace just listed the registry: make the count match the rows on screen. */
export function syncPluginUpdateCount(items: readonly RegistryItem[]): void {
  generation += 1;
  lastOk = Date.now();
  setCount(items.filter(hasActionableUpdate).length);
}

/** Start checking (call once the workspace is open). Returns the uninstall. */
export function installPluginUpdateCheck(): () => void {
  const onVisible = () => {
    if (document.visibilityState === "visible") look();
  };
  look();
  const timer = setInterval(look, HOUR);
  document.addEventListener("visibilitychange", onVisible);
  return () => {
    clearInterval(timer);
    document.removeEventListener("visibilitychange", onVisible);
    generation += 1;
    inFlight = null;
    lastOk = null;
    lastTry = null;
    setCount(0);
  };
}

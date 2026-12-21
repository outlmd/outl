/**
 * Property: a line a plugin run left with nothing applied reaches the user.
 * Dropping the subscription fails here rather than shipping a plugin that is
 * stopped, or paused, in silence.
 */
import { beforeEach, describe, expect, it, vi } from "vitest";

const bus = vi.hoisted(() => {
  const handlers = new Map<string, (e: { payload: unknown }) => void>();
  return {
    handlers,
    listen: vi.fn(async (name: string, handler: (e: { payload: unknown }) => void) => {
      handlers.set(name, handler);
      return () => handlers.delete(name);
    }),
  };
});
vi.mock("@tauri-apps/api/event", () => ({ listen: bus.listen }));

import { installPluginNotices } from "./plugin-notices";
import { appState, setAppState } from "./store";

beforeEach(() => {
  bus.handlers.clear();
  setAppState({ lastError: null });
});

describe("plugin-notice", () => {
  it("puts a stop line on the error toast", async () => {
    await installPluginNotices();

    bus.handlers.get("plugin-notice")!({
      payload: { notifications: [], errors: ["Todoist (run.x): the timer run was stopped"] },
    });

    expect(appState.lastError).toBe("plugin: Todoist (run.x): the timer run was stopped");
  });

  it("puts a plain notification on the toast as it is", async () => {
    await installPluginNotices();

    bus.handlers.get("plugin-notice")!({
      payload: { notifications: ["synced"], errors: [] },
    });

    expect(appState.lastError).toBe("synced");
  });
});

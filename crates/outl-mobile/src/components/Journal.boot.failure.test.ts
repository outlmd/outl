/**
 * The boot load against a workspace the backend could not open (#717).
 *
 * Its own file because `Journal.boot.test.ts` sits at the file-size
 * ratchet. The harness here is the minimum the load needs: the opener's
 * failure is latched in Rust, so these tests only check that the load
 * asks for it and stops.
 */
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { PageView } from "@outl/shared/api/types";

const commands = vi.hoisted(() => ({
  openTodayJournal: vi.fn(),
  openJournalFor: vi.fn(),
  openPageBySlug: vi.fn(),
  reloadWorkspace: vi.fn(async () => {}),
  syncNow: vi.fn(async () => {}),
}));
vi.mock("@outl/shared/api/commands", () => commands);
vi.mock("@outl/shared/api/graph", () => ({ openExistingPage: vi.fn() }));

const bootApi = vi.hoisted(() => ({
  bootMark: vi.fn(),
  waitWorkspaceReady: vi.fn(async () => true),
  workspaceOpenFailure: vi.fn(
    async () => null as null | { path: string; reason: string },
  ),
  openFailedMessage: (f: { path: string; reason: string }) =>
    `open failed: ${f.path} ${f.reason}`,
  BOOT_MARKS: ["html_parsed", "theme_applied", "first_content", "interactive"],
  BOOT_STYLE_KEY: "outl.boot.style",
  cacheBootStyle: vi.fn(),
}));
vi.mock("@outl/shared/boot", () => bootApi);

const splash = vi.hoisted(() => ({ dismissBootSplash: vi.fn() }));
vi.mock("../lib/splash", () => splash);

import { createJournalBoot } from "./Journal.boot";
import type { JournalBootDeps } from "./Journal.boot";

function harness() {
  const state = {
    loaded: false,
    loadFailed: false,
    error: null as string | null,
  };
  const deps: JournalBootDeps = {
    view: () => null,
    editingId: () => null,
    applyView: () => {},
    setError: (m) => {
      state.error = m;
    },
    setLoaded: (v) => {
      state.loaded = v;
    },
    setLoadFailed: (v) => {
      state.loadFailed = v;
    },
    setSyncing: () => {},
    withError: async (fn) => fn(),
    refreshPeerStatus: async () => {},
  };
  return { boot: createJournalBoot(deps), state };
}

beforeEach(() => {
  for (const fn of Object.values(commands)) fn.mockReset();
  bootApi.waitWorkspaceReady.mockReset();
  bootApi.waitWorkspaceReady.mockResolvedValue(true);
  bootApi.workspaceOpenFailure.mockReset();
  bootApi.workspaceOpenFailure.mockResolvedValue(null);
  splash.dismissBootSplash.mockReset();
});

describe("boot load after a failed open", () => {
  /**
   * A failed open used to leave the load burning its attempts on
   * `workspace_loading`, so the user saw a skeleton and then a generic
   * timeout. The load must surface the latched reason the moment the
   * wait returns.
   */
  it("stops at a failed open and shows why instead of asking again", async () => {
    bootApi.waitWorkspaceReady.mockResolvedValueOnce(false);
    bootApi.workspaceOpenFailure.mockResolvedValueOnce({
      path: "/w",
      reason: "Access is denied.",
    });
    const { boot, state } = harness();

    await boot.loadTodayWithRetry();

    expect(commands.openTodayJournal).not.toHaveBeenCalled();
    expect(state.error).toBe("open failed: /w Access is denied.");
    expect(state.loadFailed).toBe(true);
    expect(state.loaded).toBe(true);
    expect(splash.dismissBootSplash).toHaveBeenCalled();
  });

  it("treats a backend without the failure command as no failure", async () => {
    bootApi.workspaceOpenFailure.mockRejectedValueOnce(new Error("no command"));
    commands.openTodayJournal.mockResolvedValue({
      page: { id: "page-1", slug: "2026-10-14", title: "", kind: "journal" },
      outline: [{ id: "b1" }],
    } as unknown as PageView);
    const { boot, state } = harness();

    await boot.loadTodayWithRetry();

    expect(state.loadFailed).toBe(false);
    expect(commands.openTodayJournal).toHaveBeenCalledTimes(1);
  });
});

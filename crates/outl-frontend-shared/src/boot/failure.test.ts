import { beforeEach, describe, expect, it, vi } from "vitest";

import {
  OPEN_FAILED_HEADING,
  openFailedMessage,
  workspaceOpenFailure,
} from "./failure";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

beforeEach(() => {
  invoke.mockReset();
  invoke.mockResolvedValue(null);
});

describe("workspaceOpenFailure", () => {
  it("asks the backend and resolves its answer", async () => {
    const failure = { path: "/w", reason: "no such folder" };
    invoke.mockResolvedValue(failure);
    await expect(workspaceOpenFailure()).resolves.toEqual(failure);
    expect(invoke).toHaveBeenCalledWith("workspace_open_failure");
  });

  it("resolves null while there is nothing to report", async () => {
    invoke.mockResolvedValue(null);
    await expect(workspaceOpenFailure()).resolves.toBeNull();
  });

  it("lets a backend without the command reject", async () => {
    invoke.mockRejectedValue(new Error("command not found"));
    await expect(workspaceOpenFailure()).rejects.toThrow("command not found");
  });
});

describe("openFailedMessage", () => {
  it("carries the heading, the path and the reason verbatim", () => {
    const msg = openFailedMessage({
      path: "C:\\Users\\a\\outl",
      reason: "Access is denied. (os error 5)",
    });
    expect(msg).toContain(OPEN_FAILED_HEADING);
    expect(msg).toContain("C:\\Users\\a\\outl");
    expect(msg).toContain("Access is denied. (os error 5)");
  });

  /** A Windows reason ends in its own period; the path must not run into it. */
  it("keeps the path and the reason apart without doubling punctuation", () => {
    const msg = openFailedMessage({ path: "C:\\w.", reason: "Access is denied." });
    expect(msg).toBe(`${OPEN_FAILED_HEADING} (C:\\w.): Access is denied.`);
  });
});

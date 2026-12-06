import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { createMockBackend, MockWorkspace } from "../mock";
import { journalSpine, journalStreamDays, type StreamDayReply } from "./journal-stream";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

const today = new Date(2026, 9, 11);

beforeEach(() => {
  const call = createMockBackend(new MockWorkspace(today), today);
  invoke.mockReset();
  invoke.mockImplementation((cmd: string, args?: Record<string, unknown>) =>
    Promise.resolve(call(cmd, args)),
  );
});

describe("journal stream wrappers", () => {
  it("asks for the spine before a cursor, newest first", async () => {
    const spine = await journalSpine("2026-10-11");
    expect(invoke).toHaveBeenCalledWith("journal_spine", { before: "2026-10-11" });
    expect(spine.every((s) => s < "2026-10-11")).toBe(true);
    expect([...spine].sort().reverse()).toEqual(spine);
  });

  it("keeps the spine free of the cursor day itself", async () => {
    expect(await journalSpine("2000-01-01")).toEqual([]);
  });

  it("returns one reply per slug, in order, and None for a missing day", async () => {
    const spine = await journalSpine("2026-10-11");
    expect(spine.length).toBeGreaterThan(0);
    const replies: StreamDayReply[] = await journalStreamDays([spine[0], "1999-01-01"]);
    expect(invoke).toHaveBeenCalledWith("journal_stream_days", { slugs: [spine[0], "1999-01-01"] });
    expect(replies.map((r) => r.slug)).toEqual([spine[0], "1999-01-01"]);
    expect(replies[0].view?.page.slug).toBe(spine[0]);
    expect(replies[0].hidden_rows).toBe(0);
    expect(replies[1].view).toBeNull();
  });

  it("never creates a missing day", async () => {
    await journalStreamDays(["1999-01-01"]);
    expect(await journalSpine("2026-10-11")).not.toContain("1999-01-01");
  });

  it("the mock replies with the keys of the Rust wire fixture", async () => {
    const fixture = JSON.parse(
      readFileSync(
        resolve(process.cwd(), "../outl-tauri-shared/tests/wire_fixtures/journal_stream_days.json"),
        "utf8",
      ),
    ) as Array<{ view: Record<string, unknown> }>;
    const [day] = await journalStreamDays([(await journalSpine("2026-10-11"))[0]]);
    expect(Object.keys(day).sort()).toEqual(Object.keys(fixture[0]).sort());
    // The mock's view is the shared PageView builder; the fixture's key set
    // is what Rust serialises, so every mock key must exist there.
    for (const key of Object.keys(day.view ?? {})) {
      expect(Object.keys(fixture[0].view)).toContain(key);
    }
  });
});

import { describe, expect, it } from "vitest";

import { monthGrid, stepSlug } from "./index";

describe("stepSlug", () => {
  it("leaves a slug that is not a day where it is", () => {
    // The cursor is always a slug this module produced, so this is the
    // guard against a caller's bug, not a user path: a picker that
    // stays put is better than one that jumps to 1970.
    expect(stepSlug("not-a-day", { kind: "days", by: 1 }, "2026-11-30")).toBe(
      "not-a-day",
    );
  });

  it("goes to today whatever the cursor is", () => {
    expect(stepSlug("1999-01-01", { kind: "today" }, "2026-11-30")).toBe(
      "2026-11-30",
    );
  });

  it("steps across a daylight-saving change without losing a day", () => {
    // Local-time `Date` arithmetic loses or repeats a day on the
    // transition in zones that observe it; the step is in UTC parts.
    expect(stepSlug("2026-03-28", { kind: "days", by: 2 }, "2026-11-30")).toBe(
      "2026-03-30",
    );
    expect(stepSlug("2026-10-24", { kind: "days", by: 2 }, "2026-11-30")).toBe(
      "2026-10-26",
    );
  });
});

describe("monthGrid", () => {
  it("is empty for a month that does not exist", () => {
    expect(monthGrid(2026, -1, "monday")).toEqual([]);
    expect(monthGrid(2026, 12, "monday")).toEqual([]);
  });

  it("lists every day once, in order", () => {
    const days = monthGrid(2026, 2, "sunday").flat().filter((d) => d !== null);
    expect(days).toHaveLength(31);
    expect(days[0]).toBe("2026-03-01");
    expect(days[30]).toBe("2026-03-31");
  });
});

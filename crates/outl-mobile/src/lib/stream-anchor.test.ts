import { describe, expect, it } from "vitest";

import type { PageView } from "@outl/shared/api/types";

import { saveStreamResume, takeStreamResume } from "./stream-anchor";

const anchorView = { page: { slug: "2026-12-06" } } as unknown as PageView;
const saved = { anchor: "2026-12-06", focused: "2026-12-05", anchorView };

describe("the way back from a zoom", () => {
  it("restores_the_anchor_when_the_next_mount_opens_on_the_focused_day", () => {
    saveStreamResume(saved);
    expect(takeStreamResume("2026-12-05")).toEqual(saved);
  });

  it("is_consumed_by_every_mount_so_a_later_visit_cannot_resurrect_it", () => {
    saveStreamResume(saved);
    expect(takeStreamResume("2026-11-01")).toBeNull();
    expect(takeStreamResume("2026-12-05")).toBeNull();
  });

  it("ignores_a_stream_whose_anchor_was_the_focused_day", () => {
    saveStreamResume({ ...saved, anchor: "2026-12-05" });
    expect(takeStreamResume("2026-12-05")).toBeNull();
  });
});

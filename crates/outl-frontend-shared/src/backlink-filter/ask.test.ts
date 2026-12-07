import { describe, expect, it } from "vitest";

import { askVerdict } from "./ask";

const ask = { key: "a", seq: 3, order: "newest" };
const now = { key: "a", latestSeq: 3, order: "newest", writePending: false };

describe("askVerdict", () => {
  it("the_latest_ask_for_the_same_page_applies", () => {
    expect(askVerdict(ask, now, false)).toBe("apply");
  });

  it("another_page_drops_without_a_re_ask", () => {
    expect(askVerdict(ask, { ...now, key: "b" }, false)).toBe("drop");
  });

  it("an_older_ask_is_re_asked", () => {
    expect(askVerdict(ask, { ...now, latestSeq: 4 }, false)).toBe("reask");
  });

  it("a_write_in_flight_re_asks_unless_the_reply_is_the_writes_own", () => {
    expect(askVerdict(ask, { ...now, writePending: true }, false)).toBe("reask");
    expect(askVerdict(ask, { ...now, writePending: true }, true)).toBe("apply");
  });

  it("a_moved_order_drops_without_a_re_ask", () => {
    expect(askVerdict(ask, { ...now, order: "oldest" }, false)).toBe("drop");
  });

  it("a_stale_ask_stays_stale_even_for_its_own_reply", () => {
    expect(askVerdict(ask, { ...now, latestSeq: 4 }, true)).toBe("reask");
  });

  it("keys_compare_through_the_caller_s_equality", () => {
    const same = (a: { slug: string }, b: { slug: string }) => a.slug === b.slug;
    expect(
      askVerdict({ ...ask, key: { slug: "x" } }, { ...now, key: { slug: "x" } }, false, same),
    ).toBe("apply");
  });
});

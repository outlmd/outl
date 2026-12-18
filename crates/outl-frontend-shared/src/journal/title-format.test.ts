import { afterEach, describe, expect, it } from "vitest";

import {
  formatJournalTitle,
  journalDateLabel,
  journalHeading,
  journalRefLabel,
  journalTitleFormat,
  setJournalTitleFormat,
} from "./index";

// 2026-12-14 is a Monday.
const day = (y: number, m: number, d: number) => new Date(y, m - 1, d);

afterEach(() => setJournalTitleFormat(null));

describe("formatJournalTitle", () => {
  it("formats the Logseq-style pattern", () => {
    expect(formatJournalTitle("MMM do, yyyy", day(2026, 12, 14))).toBe("Dec 14th, 2026");
    expect(formatJournalTitle("MMM do, yyyy", day(2026, 12, 1))).toBe("Dec 1st, 2026");
  });

  it("reads every token", () => {
    const d = day(2026, 3, 4);
    expect(formatJournalTitle("yyyy YYYY", d)).toBe("2026 2026");
    expect(formatJournalTitle("MMMM MMM MM M", d)).toBe("March Mar 03 3");
    expect(formatJournalTitle("dd DD d D", d)).toBe("04 04 4 4");
    expect(formatJournalTitle("do Do", d)).toBe("4th 4th");
    expect(formatJournalTitle("EEEE EEE E", d)).toBe("Wednesday Wed Wed");
  });

  it("handles the teens in ordinals", () => {
    const got = [1, 2, 3, 4, 11, 12, 13, 21, 22, 23, 31].map((n) =>
      formatJournalTitle("do", day(2026, 1, n)),
    );
    expect(got).toEqual(["1st", "2nd", "3rd", "4th", "11th", "12th", "13th", "21st", "22nd", "23rd", "31st"]);
  });

  it("keeps quoted text and doubled quotes literal", () => {
    expect(formatJournalTitle("'Week of' d MMM yyyy", day(2026, 12, 14))).toBe("Week of 14 Dec 2026");
    expect(formatJournalTitle("d MMM yyyy ''", day(2026, 1, 5))).toBe("5 Jan 2026 '");
    expect(formatJournalTitle("'o''clock' yyyy", day(2026, 1, 5))).toBe("o'clock 2026");
  });

  it("does not read MMMM as MMM + M", () => {
    expect(formatJournalTitle("MMMM", day(2026, 9, 1))).toBe("September");
  });

  it("copies non-letter literals, including astral ones", () => {
    expect(formatJournalTitle("yyyy年M月d日", day(2026, 1, 5))).toBe("2026年1月5日");
    expect(formatJournalTitle("yyyy 😀 d", day(2026, 1, 5))).toBe("2026 😀 5");
  });
});

describe("the format signal", () => {
  it("starts unset and accepts only a non-empty string", () => {
    expect(journalTitleFormat()).toBeNull();
    setJournalTitleFormat("yyyy-MM-dd");
    expect(journalTitleFormat()).toBe("yyyy-MM-dd");
    for (const v of ["", null, undefined, 3, {}]) {
      setJournalTitleFormat(v);
      expect(journalTitleFormat()).toBeNull();
    }
  });
});

describe("journalRefLabel / journalDateLabel", () => {
  it("returns the target untouched while no format is set", () => {
    expect(journalRefLabel("2026-12-14")).toBe("2026-12-14");
    expect(journalDateLabel("2026-12-14")).toBeNull();
  });

  it("formats a canonical journal slug once a format is set", () => {
    setJournalTitleFormat("MMM do, yyyy");
    expect(journalRefLabel("2026-12-14")).toBe("Dec 14th, 2026");
    expect(journalDateLabel("2026-12-14")).toBe("Dec 14th, 2026");
  });

  it("leaves anything that is not a real canonical date alone", () => {
    setJournalTitleFormat("MMM do, yyyy");
    for (const target of ["2026-1-5", "Project", "2026-02-30", "2026-13-01", "2026-12-14 notes", ""]) {
      expect(journalRefLabel(target)).toBe(target);
      expect(journalDateLabel(target)).toBeNull();
    }
  });
});

describe("journalHeading with a format", () => {
  it("keeps the long date when unset and swaps it when set", () => {
    expect(journalHeading("2026-12-14", "2026-12-14")?.date).toBe("December 14, 2026");
    setJournalTitleFormat("yyyy-MM-dd EEE");
    expect(journalHeading("2026-12-14", "2026-12-14")).toEqual({
      title: "Today",
      date: "2026-12-14 Mon",
    });
  });
});

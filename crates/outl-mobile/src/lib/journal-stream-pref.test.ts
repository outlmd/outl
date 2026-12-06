import { describe, expect, it } from "vitest";

import {
  STREAM_PREF_KEY,
  readStreamPreference,
  setStreamEnabled,
  streamEnabled,
} from "./journal-stream-pref";

const memory = (initial?: string) => {
  const map = new Map<string, string>();
  if (initial !== undefined) map.set(STREAM_PREF_KEY, initial);
  return {
    getItem: (k: string) => map.get(k) ?? null,
    setItem: (k: string, v: string) => void map.set(k, v),
    map,
  };
};

describe("journal stream preference", () => {
  it("mobile_stream_is_on_by_default", () => {
    expect(readStreamPreference(memory())).toBe(true);
    expect(streamEnabled()).toBe(true);
  });

  it("the_preference_only_turns_it_off", () => {
    expect(readStreamPreference(memory("false"))).toBe(false);
    expect(readStreamPreference(memory("true"))).toBe(true);
    expect(readStreamPreference(memory("garbage"))).toBe(true);
  });

  it("an_unreadable_store_means_on", () => {
    const broken = {
      getItem: () => {
        throw new Error("denied");
      },
      setItem: () => {},
    };
    expect(readStreamPreference(broken)).toBe(true);
    expect(readStreamPreference(null)).toBe(true);
  });

  it("setting_it_persists_and_flips_the_signal", () => {
    const store = memory();
    setStreamEnabled(false, store);
    expect(streamEnabled()).toBe(false);
    expect(store.map.get(STREAM_PREF_KEY)).toBe("false");
    setStreamEnabled(true, store);
    expect(streamEnabled()).toBe(true);
  });

  it("a_full_storage_costs_persistence_not_the_toggle", () => {
    const full = {
      getItem: () => null,
      setItem: () => {
        throw new Error("quota");
      },
    };
    setStreamEnabled(false, full);
    expect(streamEnabled()).toBe(false);
    setStreamEnabled(true, full);
  });
});

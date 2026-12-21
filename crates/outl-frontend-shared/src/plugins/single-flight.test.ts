import { describe, expect, it } from "vitest";

import { createSingleFlight } from "./single-flight";

describe("createSingleFlight", () => {
  it("runs a key once while it is in flight and ignores the second trigger", async () => {
    const flight = createSingleFlight();
    let release!: () => void;
    let runs = 0;
    const first = flight.run("p:cmd", () => {
      runs++;
      return new Promise<string>((r) => (release = () => r("done")));
    });
    const second = flight.run("p:cmd", async () => {
      runs++;
      return "again";
    });
    expect(await second).toBeUndefined();
    expect(flight.running()).toEqual(["p:cmd"]);
    release();
    expect(await first).toBe("done");
    expect(runs).toBe(1);
    expect(flight.running()).toEqual([]);
  });

  it("lets different keys overlap and a key run again after it settles", async () => {
    const flight = createSingleFlight();
    const a = flight.run("a", async () => 1);
    const b = flight.run("b", async () => 2);
    expect([await a, await b]).toEqual([1, 2]);
    expect(await flight.run("a", async () => 3)).toBe(3);
  });

  it("frees the key when the run throws", async () => {
    const flight = createSingleFlight();
    await expect(
      flight.run("a", async () => {
        throw new Error("boom");
      }),
    ).rejects.toThrow("boom");
    expect(flight.running()).toEqual([]);
    expect(await flight.run("a", async () => 1)).toBe(1);
  });
});

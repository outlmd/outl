import { describe, expect, it } from "vitest";

import { createCoalesced } from "./coalesce";

function deferred<T>() {
  let resolve!: (v: T) => void;
  let reject!: (e: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

describe("createCoalesced", () => {
  it("starts one call and runs exactly one more after it, however many arrive meanwhile", async () => {
    const calls: Array<ReturnType<typeof deferred<string>>> = [];
    const args: string[] = [];
    const sweep = createCoalesced((arg: string) => {
      args.push(arg);
      const d = deferred<string>();
      calls.push(d);
      return d.promise;
    });

    const first = sweep("p1");
    const late = Array.from({ length: 49 }, (_, i) => sweep(`p${i + 2}`));
    expect(args).toEqual(["p1"]);

    calls[0].resolve("one");
    expect(await first).toBe("one");
    await Promise.resolve();
    // The trailing sweep covers the edits committed while the first ran.
    expect(args).toEqual(["p1", "p50"]);

    calls[1].resolve("two");
    expect(await Promise.all(late)).toEqual(Array(49).fill("two"));
    expect(args).toHaveLength(2);
  });

  it("runs again after it goes idle", async () => {
    let n = 0;
    const sweep = createCoalesced(async () => ++n);
    expect(await sweep()).toBe(1);
    expect(await sweep()).toBe(2);
  });

  it("still runs the trailing call when the first one fails, and reports the failure to its own callers only", async () => {
    const calls: Array<ReturnType<typeof deferred<string>>> = [];
    const sweep = createCoalesced(() => {
      const d = deferred<string>();
      calls.push(d);
      return d.promise;
    });
    const first = sweep();
    const trailing = sweep();
    calls[0].reject(new Error("boom"));
    await expect(first).rejects.toThrow("boom");
    await Promise.resolve();
    expect(calls).toHaveLength(2);
    calls[1].resolve("ok");
    expect(await trailing).toBe("ok");
  });

  it("starts at most one call while the host never answers", () => {
    let started = 0;
    const sweep = createCoalesced(() => {
      started++;
      return new Promise<string>(() => {});
    });
    for (let i = 0; i < 50; i++) void sweep();
    expect(started).toBe(1);
  });

  it("hands the reply to the first waiter as is and runs `repeat` for the others", async () => {
    const calls: Array<ReturnType<typeof deferred<{ views: string[] }>>> = [];
    const sweep = createCoalesced(
      () => {
        const d = deferred<{ views: string[] }>();
        calls.push(d);
        return d.promise;
      },
      (r) => ({ ...r, views: [] }),
    );
    void sweep();
    const a = sweep();
    const b = sweep();
    const c = sweep();
    calls[0].resolve({ views: ["x"] });
    await Promise.resolve();
    calls[1].resolve({ views: ["confetti"] });
    expect((await Promise.all([a, b, c])).map((r) => r.views)).toEqual([["confetti"], [], []]);
  });
});

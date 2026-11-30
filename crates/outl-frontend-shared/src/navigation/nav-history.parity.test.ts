/**
 * Runs the scenarios `outl_actions::NavHistory` runs, from the same file.
 * The Rust type owns the rule; `createNavHistory` is its declared mirror.
 */
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { createNavHistory } from "./nav-history";

interface Step {
  op: "visit" | "back" | "forward" | "drop_back" | "drop_forward" | "clear";
  from?: string;
  to?: string;
  current?: string;
  back: string[];
  forward: string[];
  result?: string | null;
}
interface Scenario {
  name: string;
  cap: number;
  steps: Step[];
}

const here = dirname(fileURLToPath(import.meta.url));
const fixture = join(
  here,
  "../../../outl-actions/tests/fixtures/nav_history_scenarios.json",
);
const scenarios: Scenario[] = JSON.parse(readFileSync(fixture, "utf8"));

describe("NavHistory parity with outl_actions::NavHistory", () => {
  it("fixture is not empty", () => {
    expect(scenarios.length).toBeGreaterThan(0);
  });

  for (const sc of scenarios) {
    it(sc.name, () => {
      const h = createNavHistory<string>((a, b) => a === b, sc.cap);
      sc.steps.forEach((st, i) => {
        const at = `step ${i} (${st.op})`;
        let got: string | undefined;
        switch (st.op) {
          case "visit":
            h.visit(st.from as string, st.to as string);
            break;
          case "back":
            got = h.back(st.current as string);
            break;
          case "forward":
            got = h.forward(st.current as string);
            break;
          case "drop_back":
            got = h.dropBack();
            break;
          case "drop_forward":
            got = h.dropForward();
            break;
          case "clear":
            h.clear();
            break;
        }
        expect(got ?? null, `${at}: result`).toEqual(st.result ?? null);
        expect(h.backEntries(), `${at}: back`).toEqual(st.back);
        expect(h.forwardEntries(), `${at}: forward`).toEqual(st.forward);
      });
    });
  }
});

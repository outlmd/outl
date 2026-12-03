import { createRoot } from "solid-js";
import { describe, expect, it } from "vitest";

import type { ExportReport } from "../api/trust";
import { createExportAction, exportDoneText } from "./export";

const report = (pages: number, assets: number): ExportReport => ({ dir: "/x", pages, assets });

describe("exportDoneText", () => {
  it("counts pages and attachments with the right plural", () => {
    expect(exportDoneText(report(1, 0))).toBe("1 page copied to");
    expect(exportDoneText(report(2, 1))).toBe("2 pages and 1 attachment copied to");
    expect(exportDoneText(report(3, 4))).toBe("3 pages and 4 attachments copied to");
  });
});

describe("createExportAction", () => {
  it("runs once while busy and keeps the report", async () => {
    let calls = 0;
    let finish: (r: ExportReport) => void = () => {};
    await createRoot(async (dispose) => {
      const a = createExportAction(() => {
        calls++;
        return new Promise((r) => (finish = r));
      });
      const first = a.run();
      void a.run();
      expect(calls).toBe(1);
      expect(a.busy()).toBe(true);
      finish(report(2, 0));
      await first;
      expect(a.busy()).toBe(false);
      expect(a.report()?.pages).toBe(2);
      dispose();
    });
  });

  it("turns a failure into an error line", async () => {
    await createRoot(async (dispose) => {
      const a = createExportAction(() => Promise.reject(new Error("disk full")));
      await a.run();
      expect(a.error()).toBe("disk full");
      expect(a.report()).toBeNull();
      dispose();
    });
  });
});

import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { InlineToken } from "../api/types";
import { setJournalTitleFormat } from "../journal";
import { MarkdownInline } from "./MarkdownInline";

vi.mock("../api/commands", () => ({
  readAssetDataUrl: () => Promise.resolve(""),
}));

const tokens: InlineToken[] = [
  { kind: "ref", value: "2026-12-16" },
  { kind: "plain", value: " and " },
  { kind: "ref", value: "Project" },
];

function mount(variant?: "inline", onRefClick?: (v: string) => void) {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const dispose = render(
    () => <MarkdownInline tokens={tokens} variant={variant} onRefClick={onRefClick} />,
    host,
  );
  return {
    host,
    dispose: () => {
      dispose();
      host.remove();
    },
  };
}

afterEach(() => setJournalTitleFormat(null));

for (const variant of [undefined, "inline"] as const) {
  describe(`MarkdownInline journal ref label (${variant ?? "default"} variant)`, () => {
    it("draws the slug while no format is set", () => {
      const m = mount(variant);
      expect(m.host.querySelector('[data-outl-ref="2026-12-16"]')?.textContent).toBe("2026-12-16");
      m.dispose();
    });

    it("draws the formatted date, keeps the slug as the ref, and follows the signal", () => {
      const clicked: string[] = [];
      const m = mount(variant, (v) => clicked.push(v));
      setJournalTitleFormat("MMM do, yyyy");
      const el = m.host.querySelector('[data-outl-ref="2026-12-16"]') as HTMLElement;
      expect(el.textContent).toBe("Dec 16th, 2026");
      // A page that is not a date keeps its name.
      expect(m.host.querySelector('[data-outl-ref="Project"]')?.textContent).toBe("Project");
      el.click();
      expect(clicked).toEqual(["2026-12-16"]);
      setJournalTitleFormat(null);
      expect(el.textContent).toBe("2026-12-16");
      m.dispose();
    });
  });
}

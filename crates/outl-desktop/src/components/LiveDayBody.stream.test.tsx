/**
 * An empty day inside the journal stream must not drop a first-run tips
 * block between today and the older days.
 */
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("./BlockRow", () => ({ BlockRow: () => null }));
vi.mock("./PageSections", () => ({ PageSections: () => null }));
vi.mock("@outl/shared/polish", () => ({
  FirstRunTips: () => <div data-first-run-tips />,
  isBlankOutline: () => true,
}));

import type { PageMeta } from "@outl/shared/api/types";

import { setAppState } from "../lib/store";
import { LiveDayBody } from "./LiveDayBody";

let dispose: (() => void) | undefined;

function mount(inStream: boolean) {
  setAppState("page", { id: "p", slug: "2026-12-06", title: "t", kind: "journal" } as PageMeta);
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(
    () => (
      <LiveDayBody
        rootBlocks={() => []}
        editingId={() => null}
        visualSet={() => null}
        cb={{} as never}
        zoomed={() => false}
        inStream={inStream}
        onAddFirstBlock={() => {}}
        onOpenPage={() => {}}
      />
    ),
    host,
  );
}

afterEach(() => {
  dispose?.();
  document.body.innerHTML = "";
});

describe("LiveDayBody in the stream", () => {
  it("empty_anchor_in_stream_has_no_first_run_tips", () => {
    mount(true);
    expect(document.querySelector("[data-first-run-tips]")).toBeNull();
    expect(document.body.textContent).toContain("Click to add the first block");
  });

  it("outside_the_stream_the_empty_day_keeps_its_tips", () => {
    mount(false);
    expect(document.querySelector("[data-first-run-tips]")).not.toBeNull();
  });
});

/**
 * The pinned day heading is the window's drag strip on macOS: the stream
 * header is `display: contents`, so the attribute has to sit on the unit.
 */
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { PageMeta } from "@outl/shared/api/types";

vi.mock("../lib/window-chrome", () => ({ dragRegion: () => "" }));

import { setAppState } from "../lib/store";
import { PageHeader } from "./PageHeader";

let dispose: (() => void) | undefined;

afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  setAppState({ page: null });
});

describe("PageHeader drag region in the stream", () => {
  it("the_pinned_unit_carries_the_drag_region", () => {
    const meta = { id: "d", slug: "2026-12-06", title: "d", kind: "journal" } as PageMeta;
    setAppState({ page: meta, todaySlug: "2026-12-06" });
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(
      () => (
        <PageHeader
          focus={() => null}
          pageCrumbLabel={() => ""}
          onAttachFile={vi.fn()}
          onRefClick={vi.fn()}
          onTagClick={vi.fn()}
          onLinkClick={vi.fn()}
          onSetPageProperty={vi.fn()}
          onRenamed={vi.fn()}
          placement="first"
        />
      ),
      host,
    );
    const unit = host.querySelector("[data-stream-pin]")!;
    expect(unit.hasAttribute("data-tauri-drag-region")).toBe(true);
  });
});

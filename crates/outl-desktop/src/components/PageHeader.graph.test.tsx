import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

import { PageHeader } from "./PageHeader";
import { appState, setAppState } from "../lib/store";

let dispose: (() => void) | undefined;

function mount() {
  const host = document.createElement("div");
  document.body.appendChild(host);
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
      />
    ),
    host,
  );
  return host;
}

afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  setAppState({ page: null, graphOpen: false });
});

describe("PageHeader local graph button", () => {
  it("opens the graph around this page, and closes it on a second press", () => {
    setAppState("page", { id: "p-reading", slug: "reading", title: "Reading", kind: "page" });
    const host = mount();
    const btn = host.querySelector<HTMLButtonElement>('button[aria-label="Local graph"]')!;
    // One of the header's arrow stops, like the buttons beside it.
    expect(btn.hasAttribute("data-outl-header-stop")).toBe(true);
    btn.click();
    expect(appState.graphOpen).toEqual({ focus: "reading" });
    btn.click();
    expect(appState.graphOpen).toBe(false);
  });
});

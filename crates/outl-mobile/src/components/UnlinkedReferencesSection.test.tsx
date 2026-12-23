import { createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { PageMeta } from "@outl/shared/api/types";
import type { UnlinkedRef } from "@outl/shared/api/unlinked-references";

const api = vi.hoisted(() => ({
  pageUnlinkedReferences: vi.fn(),
  linkUnlinkedReference: vi.fn(),
}));
vi.mock("@outl/shared/api/unlinked-references", () => api);

vi.mock("@outl/shared/api/commands", () => ({
  resolveEmbeds: vi.fn().mockResolvedValue({}),
  resolvePageEmbeds: vi.fn().mockResolvedValue({}),
  blockRefCounts: vi.fn().mockResolvedValue({}),
}));

import { UnlinkedReferencesSection } from "./UnlinkedReferencesSection";

const mention: UnlinkedRef = {
  block_id: "blk-1",
  matched: "Rust",
  todo: null,
  ancestors: [],
  source_page: { id: "pg-src", slug: "src", title: "Source", kind: "page" },
  source_block: {
    id: "blk-1",
    text: "learning Rust",
    todo: null,
    tokens: [{ kind: "plain", value: "learning Rust" }],
    collapsed: false,
    properties: [],
    children: [],
  },
  source_block_path: [],
};

const flush = () => new Promise((r) => setTimeout(r));
const meta = (slug: string): PageMeta => ({ id: `pg-${slug}`, slug, title: slug, kind: "page" });

let dispose: (() => void) | undefined;
let host: HTMLElement;
let openPage: (slug: string) => void;
const onEditCommitted = vi.fn();

beforeEach(() => {
  const [page, setPage] = createSignal(meta("rust"));
  openPage = (slug) => setPage(meta(slug));
  host = document.createElement("div");
  document.body.appendChild(host);
  dispose = render(
    () => (
      <UnlinkedReferencesSection
        page={page()}
        onEditCommitted={onEditCommitted}
        onOpenPage={vi.fn()}
      />
    ),
    host,
  );
});
afterEach(() => {
  dispose?.();
  document.body.innerHTML = "";
  vi.resetAllMocks();
});

const header = () => host.querySelector<HTMLButtonElement>("button[aria-expanded]")!;
const linkButton = () =>
  host.querySelector<HTMLButtonElement>('button[aria-label="Link mention in Source"]');

async function expand(references: UnlinkedRef[], total = references.length) {
  api.pageUnlinkedReferences.mockResolvedValue({ references, total });
  header().click();
  await flush();
}

describe("<UnlinkedReferencesSection />", () => {
  it("is collapsed by default and fetches nothing on mount", () => {
    expect(header().getAttribute("aria-expanded")).toBe("false");
    expect(header().textContent).not.toContain("·");
    expect(api.pageUnlinkedReferences).not.toHaveBeenCalled();
  });

  it("fetches on expand and lists the mention under its page", async () => {
    await expand([mention], 3);
    expect(api.pageUnlinkedReferences).toHaveBeenCalledWith("rust");
    expect(host.textContent).toContain("Source");
    expect(host.textContent).toContain("learning Rust");
    expect(host.textContent).toContain("Showing 1 of 3");
  });

  it("says so when there is nothing", async () => {
    await expand([]);
    expect(host.textContent).toContain("No unlinked references.");
  });

  it("links a mention, hands the view to the host and refreshes the list", async () => {
    await expand([mention]);
    api.linkUnlinkedReference.mockResolvedValue({ page: { id: "pg-src" } });
    api.pageUnlinkedReferences.mockResolvedValue({ references: [], total: 0 });
    linkButton()!.click();
    await flush();
    expect(api.linkUnlinkedReference).toHaveBeenCalledWith("rust", "src", "blk-1");
    expect(onEditCommitted).toHaveBeenCalledWith({
      sourcePageId: "pg-src",
      view: { page: { id: "pg-src" } },
    });
    expect(linkButton()).toBeNull();
  });

  it("shows the backend's sentence and keeps the row on failure", async () => {
    await expand([mention]);
    api.linkUnlinkedReference.mockRejectedValue("that mention is gone");
    linkButton()!.click();
    await flush();
    expect(host.querySelector('[role="alert"]')!.textContent).toBe("that mention is gone");
    expect(linkButton()!.disabled).toBe(false);
  });

  it("shows a failed listing as an error, not as empty", async () => {
    api.pageUnlinkedReferences.mockRejectedValue("scan failed");
    header().click();
    await flush();
    expect(host.textContent).toContain("scan failed");
    expect(host.textContent).not.toContain("No unlinked references.");
  });

  it("collapses and clears on a page switch", async () => {
    await expand([mention]);
    openPage("go");
    expect(header().getAttribute("aria-expanded")).toBe("false");
    expect(linkButton()).toBeNull();
  });
});

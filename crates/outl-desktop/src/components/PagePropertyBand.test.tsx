/**
 * `<PagePropertyBand />` — the page header's property line.
 *
 * jsdom has no layout, so "one line" is pinned structurally: a single
 * `whitespace-nowrap` button and no property rows, never a measured
 * height.
 */

import { createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

import { BAND_KEY, createBandPreference } from "../lib/page-property-band";
import { PagePropertyBand } from "./PagePropertyBand";

vi.mock("../lib/api", () => ({
  knownPropertyKeys: () => Promise.resolve([]),
}));
vi.mock("@outl/shared/api/commands", () => ({
  searchPages: () => Promise.resolve([]),
}));

const TITLE = "Shipping outl 0.9";
const LONG =
  "What changed in 0.9: the page header, the sync census, and a quieter property band that no longer pushes the outline down.";

const BLOG: ReadonlyArray<readonly [string, string]> = [
  ["author", "Avelino"],
  ["date", "2026-11-28"],
  ["description", LONG],
  ["draft", "false"],
  ["series", "Release notes"],
  ["tags", "rust, crdt, local-first, outliner, sync, iroh, tauri, solid"],
  ["title", TITLE],
  ["url", "https://outl.app/blog/shipping-outl-0-9"],
];

function memoryStore() {
  const data = new Map<string, string>();
  return {
    data,
    getItem: (k: string) => data.get(k) ?? null,
    setItem: (k: string, v: string) => void data.set(k, v),
  };
}

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

function mount(store = memoryStore(), onCommit = vi.fn()) {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const pref = createBandPreference(store);
  const d = render(
    () => (
      <PagePropertyBand
        properties={BLOG}
        pageTitle={TITLE}
        onCommit={onCommit}
        preference={pref}
      />
    ),
    host,
  );
  dispose = () => {
    d();
    host.remove();
  };
  return { host, store, onCommit, pref };
}

const summary = (host: HTMLElement) =>
  host.querySelector("[data-page-property-summary]") as HTMLButtonElement | null;
const rows = (host: HTMLElement) => host.querySelectorAll("[data-property-row]");
const byLabel = (host: HTMLElement, label: string) =>
  host.querySelector(`[aria-label="${label}"]`) as HTMLButtonElement;

describe("collapsed (the default)", () => {
  it("is one summary line with the values, the tag count and the overflow", () => {
    const { host } = mount();
    const line = summary(host)!;
    expect(line.className).toContain("whitespace-nowrap");
    expect(rows(host)).toHaveLength(0);
    const text = line.textContent ?? "";
    expect(text).toContain("2026-11-28");
    expect(text).toContain("https://outl.app/blog/shipping-outl-0-9");
    expect(text).toContain("8 tags");
    expect(text).toContain("+3 more");
    // draft:: false and the title that copies the heading stay out.
    expect(text).not.toContain("false");
    expect(text).not.toContain(TITLE);
  });

  it("is a header stop, so the header's arrow group reaches it", () => {
    const { host } = mount();
    const line = summary(host)!;
    expect(line.hasAttribute("data-outl-header-stop")).toBe(true);
    expect(line.getAttribute("aria-expanded")).toBe("false");
  });

  it("hides with focus mode", () => {
    const { host } = mount();
    expect(host.querySelector("[data-page-property-band]")!.className).toContain(
      "outl-focus-hide",
    );
  });
});

describe("expanded", () => {
  it("shows one row per visible property, draft and title included", () => {
    const { host } = mount();
    summary(host)!.click();
    expect(summary(host)).toBeNull();
    expect(rows(host)).toHaveLength(8);
    const keys = Array.from(rows(host)).map((r) => r.getAttribute("data-property-row"));
    expect(keys).toContain("draft");
    expect(keys).toContain("title");
  });

  it("truncates a long description behind a `more` control", () => {
    const { host } = mount();
    summary(host)!.click();
    const more = byLabel(host, "Show more of description");
    expect(more.getAttribute("aria-expanded")).toBe("false");
    more.click();
    const less = byLabel(host, "Show less of description");
    expect(less.getAttribute("aria-expanded")).toBe("true");
    expect(less.textContent).toBe("less");
  });

  it("shows three tags and a count of the other five", () => {
    const { host } = mount();
    summary(host)!.click();
    const row = host.querySelector('[data-property-row="tags"]')!;
    expect(row.textContent).toContain("rust, crdt, local-first +5");
    expect(row.textContent).not.toContain("solid");
    (row.querySelector('[aria-label="Show more of tags"]') as HTMLButtonElement).click();
    expect(row.textContent).toContain("solid");
  });

  it("offers `more` on a long value of three tags or fewer", () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    const pref = createBandPreference(memoryStore());
    pref.set(true);
    const long = "a-very-long-tag-name-that-does-not-fit-in-one-line, another-equally-long-tag-name-here";
    const d = render(
      () => (
        <PagePropertyBand
          properties={[["tags", long]]}
          pageTitle={TITLE}
          onCommit={vi.fn()}
          preference={pref}
        />
      ),
      host,
    );
    dispose = () => {
      d();
      host.remove();
    };
    expect(long.length).toBeGreaterThan(80);
    const more = byLabel(host, "Show more of tags");
    expect(more).not.toBeNull();
    more.click();
    expect(byLabel(host, "Show less of tags").getAttribute("aria-expanded")).toBe("true");
  });

  it("renders a url in mono", () => {
    const { host } = mount();
    summary(host)!.click();
    const value = host.querySelector('[data-property-row="url"] button')!;
    expect(value.className).toContain("font-mono");
  });

  it("collapses back to the summary", () => {
    const { host } = mount();
    summary(host)!.click();
    byLabel(host, "Hide page properties").click();
    expect(summary(host)).not.toBeNull();
    expect(rows(host)).toHaveLength(0);
  });
});

describe("the keyboard", () => {
  /** The band sits inside the outline region: Enter on one of its
   *  buttons is the button's activation, never a Normal-mode chord. */
  it("keeps Enter and Space on its buttons away from the Normal-mode dispatcher", () => {
    const seen = vi.fn((e: KeyboardEvent) => e.preventDefault());
    window.addEventListener("keydown", seen);
    try {
      const { host } = mount();
      for (const key of ["Enter", " "]) {
        const e = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true });
        summary(host)!.dispatchEvent(e);
        expect(e.defaultPrevented).toBe(false);
      }
      summary(host)!.click();
      const more = byLabel(host, "Show more of description");
      more.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
      expect(seen).not.toHaveBeenCalled();

      // A modified Enter is still a chord.
      more.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", metaKey: true, bubbles: true }));
      expect(seen).toHaveBeenCalledTimes(1);
    } finally {
      window.removeEventListener("keydown", seen);
    }
  });

  /** The pressed toggle unmounts; focus follows it to its replacement
   *  so the header's arrow group still owns the next key. */
  it("moves focus to the other toggle across both transitions", async () => {
    const { host } = mount();
    summary(host)!.focus();
    summary(host)!.click();
    await Promise.resolve();
    expect(document.activeElement).toBe(byLabel(host, "Hide page properties"));
    byLabel(host, "Hide page properties").click();
    await Promise.resolve();
    expect(document.activeElement).toBe(summary(host));
  });
});

describe("what reaches the document", () => {
  it("expanding and collapsing write nothing; an edit does", async () => {
    const { host, onCommit } = mount();
    summary(host)!.click();
    byLabel(host, "Hide page properties").click();
    summary(host)!.click();
    expect(onCommit).not.toHaveBeenCalled();

    (host.querySelector('[data-property-row="author"] button') as HTMLButtonElement).click();
    const input = byLabel(host, "author value") as unknown as HTMLInputElement;
    input.focus();
    input.value = "Roberta";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    await new Promise((r) => setTimeout(r, 200));
    expect(onCommit).toHaveBeenCalledTimes(1);
    expect(onCommit).toHaveBeenCalledWith("author", "Roberta");
  });
});

describe("remembering the choice on this device", () => {
  it("writes the preference and a remount reads it back", () => {
    const first = mount();
    summary(first.host)!.click();
    expect(first.store.data.get(BAND_KEY)).toBe("on");
    dispose?.();
    document.body.innerHTML = "";

    const again = mount(first.store);
    expect(summary(again.host)).toBeNull();
    expect(rows(again.host)).toHaveLength(8);
  });
});

describe("pages with little to summarise", () => {
  it("offers only `+ prop` when there are no properties", () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    const d = render(
      () => (
        <PagePropertyBand
          properties={[]}
          pageTitle={TITLE}
          onCommit={vi.fn()}
          preference={createBandPreference(memoryStore())}
        />
      ),
      host,
    );
    dispose = () => {
      d();
      host.remove();
    };
    expect(summary(host)).toBeNull();
    expect(byLabel(host, "Add page property").textContent?.trim()).toBe("+ prop");
  });

  it("never renders an empty line when every property is omitted", () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    const d = render(
      () => (
        <PagePropertyBand
          properties={[["draft", "false"]]}
          pageTitle={TITLE}
          onCommit={vi.fn()}
          preference={createBandPreference(memoryStore())}
        />
      ),
      host,
    );
    dispose = () => {
      d();
      host.remove();
    };
    expect(summary(host)!.textContent).toBe("1 property");
  });
});

describe("state that has to outlive a re-render", () => {
  function mountLive() {
    const host = document.createElement("div");
    document.body.appendChild(host);
    const [props, setProps] = createSignal<ReadonlyArray<readonly [string, string]>>(BLOG);
    const [title, setTitle] = createSignal(TITLE);
    const pref = createBandPreference(memoryStore());
    const d = render(
      () => (
        <PagePropertyBand
          properties={props()}
          pageTitle={title()}
          onCommit={vi.fn()}
          preference={pref}
        />
      ),
      host,
    );
    dispose = () => {
      d();
      host.remove();
    };
    return { host, setProps, setTitle };
  }

  it("keeps `less` open when the page's properties are re-applied", () => {
    const { host, setProps, setTitle } = mountLive();
    summary(host)!.click();
    byLabel(host, "Show more of description").click();
    // What `applyPageState` does after every block commit: same values,
    // new array, new tuples.
    setProps(BLOG.map(([k, v]) => [k, v] as const));
    expect(byLabel(host, "Show less of description")).not.toBeNull();
    // Another page never inherits it.
    setTitle("Another page");
    expect(byLabel(host, "Show more of description")).not.toBeNull();
  });

  it("does not reopen an add row that was abandoned by collapsing", async () => {
    const { host } = mountLive();
    byLabel(host, "Add page property").click();
    await Promise.resolve();
    expect(host.querySelector("input")).not.toBeNull();
    byLabel(host, "Hide page properties").click();
    summary(host)!.click();
    await Promise.resolve();
    expect(host.querySelector("input")).toBeNull();
  });

  it("does not carry an open add row onto another page with properties", async () => {
    const { host, setProps, setTitle } = mountLive();
    byLabel(host, "Add page property").click();
    await Promise.resolve();
    expect(host.querySelector("input")).not.toBeNull();
    setTitle("Another page");
    setProps([["owner", "bob"]]);
    await Promise.resolve();
    expect(host.querySelector("input")).toBeNull();
    expect(host.querySelector('[data-property-row="owner"]')).not.toBeNull();
  });

  it("does not carry an open add row onto a page with no properties", async () => {
    const { host, setProps } = mountLive();
    byLabel(host, "Add page property").click();
    await Promise.resolve();
    expect(host.querySelector("input")).not.toBeNull();
    setProps([]);
    await Promise.resolve();
    expect(host.querySelector("input")).toBeNull();
  });
});

describe("a pointer never parks focus in the band", () => {
  it("releases a button the runtime focused on mousedown", async () => {
    const { host } = mount();
    summary(host)!.click();
    const hide = byLabel(host, "Hide page properties");
    // WebKitGTK / WebView2: the press focuses the button.
    hide.focus();
    hide.dispatchEvent(new MouseEvent("mouseup", { bubbles: true, detail: 1 }));
    expect(document.activeElement).not.toBe(hide);
    hide.click();
    expect(summary(host)).not.toBeNull();
    // The refocus would run in a microtask; wait for it.
    await Promise.resolve();
    expect(document.activeElement).not.toBe(summary(host));
  });

  it("leaves focus that is not on the pressed button alone", () => {
    const { host } = mount();
    summary(host)!.click();
    const hide = byLabel(host, "Hide page properties");
    hide.focus();
    const row = host.querySelector('[data-property-row="author"]') as HTMLElement;
    row.dispatchEvent(new MouseEvent("mouseup", { bubbles: true, detail: 1 }));
    expect(document.activeElement).toBe(hide);
  });
});

describe("page properties holding a ref", () => {
  const value = "[[Ana]]";
  const tokens = { [value]: [{ kind: "ref" as const, value: "Ana" }] };

  function mountRef() {
    const host = document.createElement("div");
    document.body.appendChild(host);
    const onRefClick = vi.fn();
    const pref = createBandPreference(memoryStore());
    const d = render(
      () => (
        <PagePropertyBand
          properties={[["owner", value]]}
          tokens={tokens}
          onRefClick={onRefClick}
          pageTitle={TITLE}
          onCommit={vi.fn()}
          preference={pref}
        />
      ),
      host,
    );
    dispose = () => {
      d();
      host.remove();
    };
    const ref = () =>
      host.querySelector<HTMLButtonElement>('button[data-outl-ref="Ana"]')!;
    return { host, onRefClick, pref, ref };
  }

  it("collapsed: the ref navigates, the rest of the line expands", () => {
    const m = mountRef();
    expect(m.host.querySelector("button button")).toBeNull();
    expect(summary(m.host)!.getAttribute("aria-label")).toContain("owner");
    m.ref().click();
    expect(m.onRefClick).toHaveBeenCalledWith("Ana");
    expect(m.pref.expanded()).toBe(false);
    m.host.querySelector<HTMLElement>("[data-property-edit]")!.click();
    expect(m.pref.expanded()).toBe(true);
  });

  it("expanded: the ref navigates, the key and the value edit", () => {
    const m = mountRef();
    summary(m.host)!.click();
    expect(m.host.querySelector("button button")).toBeNull();
    const editing = () => m.host.querySelector('input[aria-label="owner value"]');
    m.ref().click();
    expect(m.onRefClick).toHaveBeenCalledWith("Ana");
    expect(editing()).toBeNull();
    byLabel(m.host, "Edit page property owner").click();
    expect(editing()).not.toBeNull();
  });
});

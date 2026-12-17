import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const dialog = vi.hoisted(() => ({ open: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => dialog);

const imp = vi.hoisted(() => ({ importDryRun: vi.fn(), importRun: vi.fn() }));
vi.mock("../lib/import", async (orig) => ({
  ...(await orig<typeof import("../lib/import")>()),
  ...imp,
}));

import { ImportModal } from "./ImportModal";
import type { ImportPreview } from "../lib/import";

let dispose: (() => void) | undefined;

afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

beforeEach(() => {
  vi.clearAllMocks();
});

const preview = (destination: ImportPreview["destination"], extra: Partial<ImportPreview> = {}): ImportPreview => ({
  formatId: "roam",
  formatLabel: "Roam Research",
  pages: 12,
  journals: 3,
  blocks: 140,
  sourceBlocks: 140,
  sourceBlocksMeasured: true,
  refsResolved: 4,
  refsUnresolved: 0,
  embedsResolved: 1,
  assetsCopied: 2,
  assetsMissing: 0,
  assetsRemoteKept: 0,
  warnings: [],
  warningCount: 0,
  skippedCount: 0,
  destination,
  ...extra,
});

const flush = () => new Promise((r) => setTimeout(r, 0));
const buttons = () => [...document.body.querySelectorAll("button")] as HTMLButtonElement[];
const byText = (t: string) => buttons().filter((b) => b.textContent?.trim() === t);
const click = async (b: HTMLButtonElement | undefined) => {
  expect(b).toBeDefined();
  b!.click();
  await flush();
};

function mount(props: { initialDestination?: string; onOpened?: (p: string) => void } = {}) {
  const onClose = vi.fn();
  const onOpened = props.onOpened ?? vi.fn();
  const host = document.createElement("div");
  document.body.appendChild(host);
  dispose = render(
    () => <ImportModal initialDestination={props.initialDestination} onClose={onClose} onOpened={onOpened} />,
    host,
  );
  return { onClose, onOpened };
}

async function chooseSourceAndPreview() {
  dialog.open.mockResolvedValueOnce("/src/backup.json");
  await click(byText("Choose file…")[0]);
  await click(byText("Preview import")[0]);
}

describe("ImportModal", () => {
  it("keeps Preview disabled until a source and a destination are set", async () => {
    mount();
    expect(byText("Preview import")[0].disabled).toBe(true);
    dialog.open.mockResolvedValueOnce("/src/backup.json");
    await click(byText("Choose file…")[0]);
    expect(document.body.querySelector("[data-testid='import-source']")?.textContent).toBe("/src/backup.json");
    expect(byText("Preview import")[0].disabled).toBe(true);
    dialog.open.mockResolvedValueOnce("/dst");
    await click(byText("Choose folder…")[1]);
    expect(document.body.querySelector("[data-testid='import-destination']")?.textContent).toBe("/dst");
    expect(byText("Preview import")[0].disabled).toBe(false);
  });

  it("defaults the destination to the open workspace and the format to auto-detect", async () => {
    mount({ initialDestination: "/work" });
    expect(document.body.querySelector("[data-testid='import-destination']")?.textContent).toBe("/work");
    expect((document.body.querySelector("select") as HTMLSelectElement).value).toBe("auto");
    dialog.open.mockResolvedValueOnce("/src/backup.json");
    await click(byText("Choose file…")[0]);
    await click(byText("Preview import")[0]);
    expect(imp.importDryRun).toHaveBeenCalledWith("/src/backup.json", "auto", "/work");
  });

  it("shows the counts and the warnings of the dry run", async () => {
    imp.importDryRun.mockResolvedValue(
      preview({ kind: "empty" }, { warnings: ["Page A: lossy table"], warningCount: 1 }),
    );
    mount({ initialDestination: "/dst" });
    await chooseSourceAndPreview();
    const stats = document.body.querySelector("[data-testid='import-stats']")!.textContent!;
    expect(stats).toContain("Pages12");
    expect(stats).toContain("Journals3");
    expect(stats).toContain("Blocks140");
    expect(document.body.textContent).toContain("Roam Research");
    expect(document.body.textContent).toContain("Page A: lossy table");
    expect(byText("Import")[0].disabled).toBe(false);
  });

  it("refuses a destination that already holds notes and keeps Import disabled", async () => {
    imp.importDryRun.mockResolvedValue(
      preview({ kind: "occupied", message: "This folder already holds 9 pages. Pick an empty folder to import into." }),
    );
    mount({ initialDestination: "/full" });
    await chooseSourceAndPreview();
    expect(document.body.querySelector("[role='alert']")?.textContent).toContain("already holds 9 pages");
    expect(byText("Import")[0].disabled).toBe(true);

    // Picking an empty folder re-checks and unlocks the button.
    imp.importDryRun.mockResolvedValue(preview({ kind: "empty" }));
    dialog.open.mockResolvedValueOnce("/empty");
    const inBanner = document.body.querySelector("[role='alert']")!.querySelector("button") as HTMLButtonElement;
    await click(inBanner);
    expect(imp.importDryRun).toHaveBeenLastCalledWith("/src/backup.json", "auto", "/empty");
    expect(byText("Import")[0].disabled).toBe(false);
  });

  it("shows a backend error inline and stays on the first step", async () => {
    imp.importDryRun.mockRejectedValue("could not auto-detect the source format");
    mount({ initialDestination: "/dst" });
    await chooseSourceAndPreview();
    expect(document.body.querySelector("[role='alert']")?.textContent).toContain("could not auto-detect");
    expect(byText("Preview import")).toHaveLength(1);
  });

  it("imports, summarises, and opens the workspace", async () => {
    imp.importDryRun.mockResolvedValue(preview({ kind: "empty" }));
    imp.importRun.mockResolvedValue({
      summary: preview({ kind: "notChecked" }),
      reconciliation: null,
      destinationPath: "/dst",
    });
    const { onOpened, onClose } = mount({ initialDestination: "/dst" });
    await chooseSourceAndPreview();
    await click(byText("Import")[0]);
    expect(imp.importRun).toHaveBeenCalledWith("/src/backup.json", "roam", "/dst");
    expect(document.body.textContent).toContain("12 pages and 3 journals");
    await click(byText("Open workspace")[0]);
    expect(onOpened).toHaveBeenCalledWith("/dst");
    expect(onClose).toHaveBeenCalled();
  });

  it("goes back to the preview with the refusal when the run is refused", async () => {
    imp.importDryRun.mockResolvedValue(preview({ kind: "empty" }));
    imp.importRun.mockRejectedValue("This folder already holds 2 pages. Pick an empty folder to import into.");
    mount({ initialDestination: "/dst" });
    await chooseSourceAndPreview();
    await click(byText("Import")[0]);
    expect(document.body.querySelector("[role='alert']")?.textContent).toContain("Pick an empty folder");
    expect(byText("Back")).toHaveLength(1);
  });
});

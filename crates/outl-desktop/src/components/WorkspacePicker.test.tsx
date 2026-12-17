import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("../lib/api", () => ({ setWorkspace: vi.fn() }));
vi.mock("./SyncPanel", () => ({ SyncPanel: () => null }));

import { Onboarding } from "./Onboarding";
import { WorkspacePicker } from "./WorkspacePicker";
import { closeImport, importOpen } from "../lib/import";

let dispose: (() => void) | undefined;

afterEach(() => {
  dispose?.();
  dispose = undefined;
  closeImport();
  document.body.innerHTML = "";
});

const importButton = () =>
  [...document.body.querySelectorAll("button")].find(
    (b) => b.textContent?.trim() === "Import from Roam, Logseq, Obsidian, or Markdown",
  );

function mount(ui: () => import("solid-js").JSX.Element) {
  const host = document.createElement("div");
  document.body.appendChild(host);
  dispose = render(ui, host);
}

describe("first-run import entry", () => {
  it("the workspace picker offers the guided import", () => {
    mount(() => <WorkspacePicker onPicked={() => {}} />);
    expect(importOpen()).toBe(false);
    importButton()!.click();
    expect(importOpen()).toBe(true);
  });

  it("onboarding's first step carries the same button", () => {
    mount(() => <Onboarding onWorkspacePicked={() => {}} onFinish={() => {}} />);
    importButton()!.click();
    expect(importOpen()).toBe(true);
  });
});

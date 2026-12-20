import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { TaskHit } from "@outl/shared/api/overview";

const listOpenTasks = vi.hoisted(() => vi.fn());
vi.mock("@outl/shared/api/overview", () => ({ listOpenTasks }));
vi.mock("../lib/haptics", () => ({ haptic: vi.fn() }));

import { TasksSheet } from "./TasksSheet";

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

function task(over: Partial<TaskHit> = {}): TaskHit {
  return {
    id: "p1",
    source_slug: "proj",
    status: "todo",
    text: "Ship it",
    children: [
      { id: "c1", status: "done", text: "design" },
      { id: "c2", status: "todo", text: "build" },
      { id: "c3", status: null, text: "a note" },
    ],
    children_total: 3,
    subtasks_total: 2,
    subtasks_done: 1,
    ...over,
  };
}

async function mount(tasks: TaskHit[], onOpenTask = vi.fn()) {
  listOpenTasks.mockResolvedValue({ total: tasks.length, tasks });
  const host = document.createElement("div");
  document.body.appendChild(host);
  dispose = render(
    () => <TasksSheet open={true} todaySlug={null} onClose={() => {}} onOpenTask={onOpenTask} />,
    host,
  );
  await vi.waitFor(() => expect(host.querySelector("li")).not.toBeNull());
  return { host, onOpenTask };
}

/** The text assistive tech reads: everything outside `aria-hidden`. */
function heard(el: Element): string {
  const copy = el.cloneNode(true) as Element;
  copy.querySelectorAll("[aria-hidden='true']").forEach((n) => n.remove());
  return copy.textContent ?? "";
}

const toggle = (h: HTMLElement) => h.querySelector<HTMLButtonElement>("[data-subtask-toggle]")!;
const pinch = (li: Element, direction: "spread" | "pinch") =>
  li.dispatchEvent(new CustomEvent("outlpinch", { detail: { direction } }));

beforeEach(() => listOpenTasks.mockReset());

describe("TasksSheet subtasks", () => {
  it("shows the collapsed subtitle and no children", async () => {
    const { host } = await mount([task()]);
    expect(host.querySelector("[data-subtask-summary]")?.textContent).toBe("2 subtasks · 1 done");
    expect(host.querySelector("ul ul")).toBeNull();
    expect(toggle(host).getAttribute("aria-expanded")).toBe("false");
    // A stable name: `aria-expanded` carries the state, so the label
    // never says it a second time.
    expect(toggle(host).getAttribute("aria-label")).toBe("Subtasks of “Ship it”");
    // Nothing to point at while the list is not rendered.
    expect(toggle(host).hasAttribute("aria-controls")).toBe(false);
  });

  it("tapping the summary toggles, it never leaves the sheet", async () => {
    const { host, onOpenTask } = await mount([task()]);
    host.querySelector<HTMLElement>("[data-subtask-summary]")!.click();
    expect(toggle(host).getAttribute("aria-expanded")).toBe("true");
    expect(onOpenTask).not.toHaveBeenCalled();
  });

  it("the chevron is a pointer target only, the summary is the accessible toggle", async () => {
    const { host } = await mount([task()]);
    const chevron = host.querySelector<HTMLButtonElement>("[data-subtask-chevron]")!;
    expect(chevron.getAttribute("aria-hidden")).toBe("true");
    expect(chevron.tabIndex).toBe(-1);
    chevron.click();
    expect(toggle(host).getAttribute("aria-expanded")).toBe("true");
  });

  it("speaks the progress once, with the parent", async () => {
    const { host } = await mount([task()]);
    const open = host.querySelector("li button")!;
    expect(open.textContent).toContain("Ship it, 1 of 2 subtasks done");
    const spoken = [...host.querySelectorAll(".sr-only")].map((e) => e.textContent);
    expect(spoken.filter((t) => t?.includes("subtasks done")).length).toBe(1);
  });

  it("names a plain-children toggle for what it opens", async () => {
    const { host } = await mount([task({ subtasks_total: 0, subtasks_done: 0 })]);
    expect(toggle(host).getAttribute("aria-label")).toBe("Nested blocks of “Ship it”");
  });

  it("the disclosure toggles and shows progress", async () => {
    const { host } = await mount([task()]);
    toggle(host).click();
    expect(toggle(host).getAttribute("aria-expanded")).toBe("true");
    expect(host.querySelector("[data-subtask-summary]")?.textContent).toBe("1/2 done");
    const list = host.querySelector("ul ul")!;
    expect(list.id).toBe(toggle(host).getAttribute("aria-controls"));
    expect(list.querySelectorAll("[data-subtask-child]").length).toBe(3);
    // State is spoken, not only struck through or coloured.
    const children = [...list.querySelectorAll("[data-subtask-child]")].map(heard);
    expect(children).toEqual(["Done: design", "To do: build", "a note"]);
    toggle(host).click();
    expect(host.querySelector("ul ul")).toBeNull();
  });

  it("spread expands and pinch collapses the row", async () => {
    const { host } = await mount([task()]);
    const li = host.querySelector("li[data-pinch-target]")!;
    pinch(li, "pinch");
    expect(host.querySelector("ul ul")).toBeNull();
    pinch(li, "spread");
    expect(host.querySelector("ul ul")).not.toBeNull();
    pinch(li, "pinch");
    expect(host.querySelector("ul ul")).toBeNull();
  });

  it("draws the inner dot when open subtasks remain or expanded", async () => {
    const open = await mount([task()]);
    expect(open.host.querySelector("[data-task-dot]")).not.toBeNull();
    dispose?.();
    document.body.innerHTML = "";
    const { host } = await mount([task({ subtasks_done: 2, children: [] })]);
    expect(host.querySelector("[data-task-dot]")).toBeNull();
    toggle(host).click();
    expect(host.querySelector("[data-task-dot]")).not.toBeNull();
  });

  it("tapping a child opens it under the parent's page", async () => {
    const { host, onOpenTask } = await mount([task()]);
    toggle(host).click();
    host.querySelectorAll<HTMLButtonElement>("[data-subtask-child]")[1]!.click();
    expect(onOpenTask).toHaveBeenCalledWith({ id: "c2", source_slug: "proj" });
  });

  it("offers 'N more on the page' that opens the parent", async () => {
    const { host, onOpenTask } = await mount([task({ children_total: 60 })]);
    toggle(host).click();
    const more = host.querySelector<HTMLButtonElement>("[data-subtask-more]")!;
    expect(more.textContent).toBe("57 more on the page");
    more.click();
    expect(onOpenTask).toHaveBeenCalledWith(expect.objectContaining({ id: "p1", source_slug: "proj" }));
  });

  it("has no disclosure or pinch target without children", async () => {
    const { host } = await mount([
      task({ children: [], children_total: 0, subtasks_total: 0, subtasks_done: 0 }),
    ]);
    expect(host.querySelector("[data-subtask-toggle]")).toBeNull();
    expect(host.querySelector("[data-pinch-target]")).toBeNull();
    expect(host.querySelector("[data-subtask-summary]")).toBeNull();
  });

  it("never nests buttons", async () => {
    const { host } = await mount([task()]);
    toggle(host).click();
    expect(host.querySelectorAll("button button").length).toBe(0);
  });
});

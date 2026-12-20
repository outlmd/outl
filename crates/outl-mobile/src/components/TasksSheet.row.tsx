import { For, Show, createSignal } from "solid-js";
import type { TaskHit } from "@outl/shared/api/overview";
import { hasOpenSubtasks, subtaskProgressLabel, subtaskSummary } from "@outl/shared/tasks";

import { haptic } from "../lib/haptics";
import type { PinchDetail } from "../lib/pinch-spread";

type OpenTask = (task: Pick<TaskHit, "id" | "source_slug">) => void;

/**
 * The sheet's view state: which tasks show their subtasks. Local to
 * one mounted sheet, never an op, so it dies with the sheet.
 */
export function createExpansion() {
  const [open, setOpen] = createSignal<ReadonlySet<string>>(new Set<string>());
  const set = (id: string, on: boolean): boolean => {
    if (open().has(id) === on) return false;
    const next = new Set<string>(open());
    if (on) next.add(id);
    else next.delete(id);
    setOpen(next);
    return true;
  };
  return {
    reset: () => setOpen(new Set<string>()),
    isOpen: (id: string) => open().has(id),
    toggle: (id: string) => set(id, !open().has(id)),
    /** Pinch and spread: buzz only when the state actually changed. */
    pinch: (id: string, on: boolean) => {
      if (set(id, on)) haptic("light");
    },
  };
}

export type Expansion = ReturnType<typeof createExpansion>;

export function TaskRow(props: { task: TaskHit; expansion: Expansion; onOpenTask: OpenTask }) {
  const t = () => props.task;
  const hasKids = () => t().children_total > 0;
  const expanded = () => hasKids() && props.expansion.isOpen(t().id);
  const listId = () => `subtasks-${t().id}`;
  const title = () => t().text || "Untitled task";
  const summary = () => subtaskSummary(t(), expanded());
  const progress = () => subtaskProgressLabel(t());
  const dot = () => expanded() || hasOpenSubtasks(t());
  const more = () => t().children_total - t().children.length;
  const toggleLabel = () =>
    `${t().subtasks_total > 0 ? "Subtasks" : "Nested blocks"} of “${title()}”`;
  const toggle = () => props.expansion.toggle(t().id);

  return (
    <li
      class="border-b border-(--color-outl-border)/50 last:border-b-0"
      // `PINCH_TARGET_ATTR`, spelled as a plain attribute so it stays reactive.
      data-pinch-target={hasKids() ? "" : undefined}
      on:outlpinch={(e: CustomEvent<PinchDetail>) => {
        if (hasKids()) props.expansion.pinch(t().id, e.detail.direction === "spread");
      }}
    >
      <div class="flex items-stretch">
        {/* Opens the task. Its name carries the progress, so a screen
            reader hears "2 of 4 subtasks done" with the parent, once. */}
        <button
          type="button"
          onClick={() => props.onOpenTask(t())}
          class="flex min-h-11 min-w-0 flex-1 items-start gap-3 pl-3 text-left active:bg-(--color-outl-border)/40"
          classList={{ "pr-3": !hasKids(), "py-2.5": !summary(), "pt-2.5 pb-1": !!summary() }}
        >
          <span
            aria-hidden="true"
            data-task-circle
            class="mt-[3px] flex h-[18px] w-[18px] shrink-0 items-center justify-center rounded-full border-[1.5px] border-(--color-outl-todo-open-fg)"
            classList={{ "bg-(--color-outl-todo-open-fg)/25": t().status === "doing" }}
          >
            <Show when={dot()}>
              <span data-task-dot class="h-1.5 w-1.5 rounded-full bg-(--color-outl-accent)" />
            </Show>
          </span>
          <span class="min-w-0 flex-1 text-subheadline leading-snug">
            {title()}
            <Show when={progress()}>{(p) => <span class="sr-only">{`, ${p()}`}</span>}</Show>
          </span>
          <Show when={t().status === "doing"}>
            <span class="shrink-0 text-caption2 font-medium uppercase text-(--color-outl-todo-open-fg)">
              Doing
            </span>
          </Show>
        </button>
        {/* The chevron is a second fingertip target for the same toggle
            as the summary below, so assistive tech gets only one of them. */}
        <Show when={hasKids()}>
          <button
            type="button"
            data-subtask-chevron
            aria-hidden="true"
            tabIndex={-1}
            onClick={toggle}
            class="flex min-h-11 min-w-11 shrink-0 items-center justify-center text-(--color-outl-fg-dim) active:bg-(--color-outl-border)/40"
          >
            {expanded() ? "▾" : "▸"}
          </button>
        </Show>
      </div>
      {/* The summary is the one-handed way in (issue 747): a tap on
          "4 subtasks" opens them, it does not leave the sheet. */}
      <Show when={summary()}>
        {(s) => (
          <button
            type="button"
            data-subtask-toggle
            aria-expanded={expanded()}
            aria-controls={expanded() ? listId() : undefined}
            aria-label={toggleLabel()}
            onClick={toggle}
            class="flex min-h-11 w-full items-start pr-3 pb-2.5 pl-[42px] text-left text-footnote tabular-nums active:bg-(--color-outl-border)/40"
            classList={{
              "text-(--color-outl-accent)": expanded(),
              "text-(--color-outl-fg-dim)": !expanded(),
            }}
          >
            <span data-subtask-summary>{s()}</span>
          </button>
        )}
      </Show>
      <Show when={expanded()}>
        <div class="relative pb-2 pl-3">
          {/* Tree line: from under the parent circle's centre (12px pad + 9px). */}
          <span
            aria-hidden="true"
            class="absolute top-0 bottom-6 left-[20px] w-px bg-(--color-outl-accent)/40"
          />
          <ul id={listId()}>
            <For each={t().children}>
              {(c) => (
                <li class="relative">
                  <span
                    aria-hidden="true"
                    class="absolute top-1/2 left-[8px] h-px w-3 bg-(--color-outl-accent)/40"
                  />
                  <button
                    type="button"
                    data-subtask-child
                    onClick={() => props.onOpenTask({ id: c.id, source_slug: t().source_slug })}
                    class="flex min-h-11 w-full items-center gap-3 pr-3 pl-6 text-left active:bg-(--color-outl-border)/40"
                  >
                    <ChildGlyph status={c.status} />
                    <Show when={c.status}>
                      {(st) => <span class="sr-only">{`${STATUS_SPOKEN[st()]}: `}</span>}
                    </Show>
                    <span
                      class="min-w-0 flex-1 text-subheadline leading-snug"
                      classList={{
                        "line-through text-(--color-outl-todo-done-body-fg)": c.status === "done",
                      }}
                    >
                      {c.text || "Untitled"}
                    </span>
                  </button>
                </li>
              )}
            </For>
            <Show when={more() > 0}>
              <li class="relative">
                <button
                  type="button"
                  data-subtask-more
                  onClick={() => props.onOpenTask(t())}
                  class="flex min-h-11 w-full items-center pr-3 pl-6 text-left text-footnote text-(--color-outl-fg-dim) active:bg-(--color-outl-border)/40"
                >
                  {`${more()} more on the page`}
                </button>
              </li>
            </Show>
          </ul>
        </div>
      </Show>
    </li>
  );
}

/** What the glyph says, for the ear: state is never colour or strikethrough alone. */
const STATUS_SPOKEN: Record<"todo" | "doing" | "done", string> = {
  todo: "To do",
  doing: "In progress",
  done: "Done",
};

function ChildGlyph(props: { status: "todo" | "doing" | "done" | null }) {
  return (
    <span aria-hidden="true" class="flex h-[16px] w-[16px] shrink-0 items-center justify-center">
      <Show
        when={props.status !== null}
        fallback={<span class="h-1.5 w-1.5 rounded-full bg-(--color-outl-fg-dim)" />}
      >
        <Show
          when={props.status === "done"}
          fallback={
            <span
              class="h-[16px] w-[16px] rounded-full border-[1.5px] border-(--color-outl-todo-open-fg)"
              classList={{ "bg-(--color-outl-todo-open-fg)/25": props.status === "doing" }}
            />
          }
        >
          <span class="flex h-[16px] w-[16px] items-center justify-center rounded-full bg-(--color-outl-todo-done-fg) text-caption2 leading-none text-(--color-outl-bg)">
            ✓
          </span>
        </Show>
      </Show>
    </span>
  );
}

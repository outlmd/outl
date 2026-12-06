import { beforeEach, describe, expect, it, vi } from "vitest";

import type { BlockNode } from "@outl/shared/api/types";

const stream = vi.hoisted(() => ({ stepInStream: vi.fn(), canStepInStream: vi.fn() }));
vi.mock("../lib/stream-nav", () => stream);

import { setAppState } from "../lib/store";
import { createCaretNavOps } from "./outline-caret-nav";

const block = (id: string, text = id): BlockNode =>
  ({ id, text, todo: null, tokens: [], collapsed: false, properties: [], children: [] }) as BlockNode;

function harness(blocks: BlockNode[]) {
  const state = { caret: null as number | null, selected: null as string | null, editing: null as string | null };
  const ops = createCaretNavOps({
    navBlocks: () => blocks,
    setCaretIntent: (o) => (state.caret = o),
    setSelectedBlockId: (id) => (state.selected = id),
    setEditingId: (id) => (state.editing = id),
  });
  return { state, ops };
}

const down = { to: "next", landing: { column: 0 } } as const;
const up = { to: "previous", landing: "end" } as const;

beforeEach(() => {
  vi.clearAllMocks();
  stream.canStepInStream.mockReturnValue(true);
  setAppState("selectedBlockId", null);
});

describe("caret exit across days", () => {
  it("crossing_in_insert_mode_follows_the_existing_edge_rule", async () => {
    const { ops, state } = harness([block("a"), block("b")]);
    const target = ops.resolveCaretExit("b", down);
    expect(target).not.toBeNull();
    stream.stepInStream.mockImplementation(async () => {
      setAppState("selectedBlockId", "n1");
      return "moved";
    });
    ops.openCaretLanding(target!);
    await vi.waitFor(() => expect(state.editing).toBe("n1"));
    expect(stream.stepInStream).toHaveBeenCalledWith("older", "first");
  });

  it("going up from the first block enters the newer day at its last row", async () => {
    const { ops } = harness([block("a")]);
    stream.stepInStream.mockImplementation(async () => {
      setAppState("selectedBlockId", "a");
      return "moved";
    });
    ops.openCaretLanding(ops.resolveCaretExit("a", up)!);
    await vi.waitFor(() => expect(stream.stepInStream).toHaveBeenCalledWith("newer", "last"));
  });

  it("stays null off the stream", () => {
    stream.canStepInStream.mockReturnValue(false);
    expect(harness([block("a")]).ops.resolveCaretExit("a", down)).toBeNull();
  });

  it("asks for the side the key points at, and stays null with no day there", () => {
    const { ops } = harness([block("a")]);
    stream.canStepInStream.mockImplementation((dir: string) => dir === "older");
    expect(ops.resolveCaretExit("a", up)).toBeNull();
    expect(ops.resolveCaretExit("a", down)).not.toBeNull();
    expect(stream.canStepInStream).toHaveBeenCalledWith("newer");
    expect(stream.canStepInStream).toHaveBeenCalledWith("older");
  });

  it("opens no editor on a day with no blocks", async () => {
    const { ops, state } = harness([block("a")]);
    stream.stepInStream.mockResolvedValue("moved");
    ops.openCaretLanding(ops.resolveCaretExit("a", up)!);
    await vi.waitFor(() => expect(stream.stepInStream).toHaveBeenCalled());
    await Promise.resolve();
    expect(state.editing).toBeNull();
  });

  it("re-opens the original block when there is no day to cross into", async () => {
    const { ops, state } = harness([block("a")]);
    stream.stepInStream.mockResolvedValue("end");
    ops.openCaretLanding(ops.resolveCaretExit("a", down)!);
    await vi.waitFor(() => expect(state.editing).toBe("a"));
  });
});

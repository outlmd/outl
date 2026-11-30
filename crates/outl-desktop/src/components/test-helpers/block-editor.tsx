import { render } from "solid-js/web";
import { vi } from "vitest";

import type { BlockNode } from "@outl/shared/api/types";
import { BlockRow, type BlockCallbacks } from "../BlockRow";

/**
 * Shared harness for tests that drive a `BlockRow` in edit mode (and so
 * `BlockEditor`'s textarea). The tests own their `vi.mock` calls; these
 * helpers only mount and build events.
 */

let editorDispose: (() => void) | undefined;

/** Unmount whatever `mountEditing` rendered. Call from `afterEach`. */
export function disposeEditing(): void {
  editorDispose?.();
  editorDispose = undefined;
}

export function makeBlock(id: string, text = "hello"): BlockNode {
  return {
    id,
    text,
    todo: null,
    tokens: [],
    collapsed: false,
    properties: [],
    children: [],
  };
}

export function makeCb(over: Partial<BlockCallbacks> = {}): BlockCallbacks {
  return {
    onStartEdit: vi.fn(),
    onCommit: vi.fn().mockResolvedValue(undefined),
    onEnter: vi.fn().mockResolvedValue(undefined),
    onCreateBefore: vi.fn().mockResolvedValue(undefined),
    resolveCaretExit: vi.fn().mockReturnValue(null),
    openCaretLanding: vi.fn(),
    onIndent: vi.fn().mockResolvedValue(undefined),
    onOutdent: vi.fn().mockResolvedValue(undefined),
    onMoveUp: vi.fn().mockResolvedValue(undefined),
    onMoveDown: vi.fn().mockResolvedValue(undefined),
    onDeleteEmpty: vi.fn().mockResolvedValue(undefined),
    onToggleTodo: vi.fn().mockResolvedValue(undefined),
    onToggleCollapsed: vi.fn().mockResolvedValue(undefined),
    onPasteMarkdown: vi.fn().mockResolvedValue(undefined),
    onPastePlain: vi.fn().mockResolvedValue(undefined),
    onRunCodeBlock: vi.fn().mockResolvedValue(undefined),
    onRunPluginCommand: vi.fn().mockResolvedValue(undefined),
    onRefClick: vi.fn(),
    onTagClick: vi.fn(),
    onOpenPage: vi.fn(),
    ...over,
  };
}

export function mountEditing(
  block: BlockNode,
  cb: BlockCallbacks,
): HTMLTextAreaElement {
  const host = document.createElement("div");
  document.body.appendChild(host);
  editorDispose = render(
    () => (
      <BlockRow
        block={block}
        depth={0}
        editingId={block.id}
        visualSet={null}
        cb={cb}
      />
    ),
    host,
  );
  const ta = host.querySelector("textarea");
  if (!ta) throw new Error("textarea did not render in edit mode");
  return ta;
}

export function pasteEvent(flavours: Record<string, string>): ClipboardEvent {
  // jsdom's `ClipboardEvent` ignores `clipboardData` in its init dict.
  const ev = new Event("paste", {
    bubbles: true,
    cancelable: true,
  }) as ClipboardEvent;
  Object.defineProperty(ev, "clipboardData", {
    value: { getData: (type: string) => flavours[type] ?? "" },
  });
  return ev;
}

/** Let the paste handler's awaits settle. */
export function flush(): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, 0));
}

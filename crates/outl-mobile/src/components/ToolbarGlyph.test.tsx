import { render } from "solid-js/web";
import { describe, expect, it } from "vitest";
import { TOOLBAR_META, type ToolbarAction } from "@outl/shared/toolbar";

import swiftActions from "../../swift/OutlKit/Sources/OutlKit/Toolbar/ToolbarAction.swift?raw";
import swiftDrawings from "../../swift/OutlKit/Sources/OutlKit/Toolbar/ToolbarDrawing.swift?raw";
import { PATHS, ToolbarGlyph } from "./ToolbarGlyph";

function drawing(id: string): string {
  const host = document.createElement("div");
  const dispose = render(() => <ToolbarGlyph id={id} />, host);
  const html = host.innerHTML;
  dispose();
  return html;
}

describe("<ToolbarGlyph />", () => {
  it("draws each code and table action differently from the rest", () => {
    const actions: ToolbarAction[] = [
      "codeIndent",
      "codeOutdent",
      "exitFence",
      "tableNextCell",
      "tableNewRow",
      "tableNewCol",
    ];
    const neighbours: ToolbarAction[] = ["indent", "outdent", "moveDown"];
    const drawings = [...actions, ...neighbours].map(drawing);
    expect(new Set(drawings).size).toBe(drawings.length);
    expect(drawings).not.toContain(drawing("plugin:none:none"));
  });
});

describe("native bar parity", () => {
  const byCase = (source: string) =>
    new Map(
      Array.from(source.matchAll(/case \.(\w+): return "([^"]+)"/g), (m) => [m[1], m[2]]),
    );
  const drawings = byCase(swiftDrawings);
  const labels = byCase(swiftActions);

  it("draws the same paths under the same labels", () => {
    expect(drawings.size).toBe(6);
    for (const [name, path] of drawings) {
      const { label, style } = TOOLBAR_META[name as ToolbarAction];
      expect(style.kind === "symbol" && PATHS[style.symbol]).toBe(path);
      expect(labels.get(name)).toBe(label);
    }
  });
});

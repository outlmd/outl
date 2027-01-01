import { render } from "solid-js/web";
import { describe, expect, it } from "vitest";
import type { ToolbarAction } from "@outl/shared/toolbar";

import { ToolbarGlyph } from "./ToolbarGlyph";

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

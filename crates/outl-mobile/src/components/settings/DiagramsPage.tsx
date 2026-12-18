/**
 * "Diagrams" subpage: how a Mermaid fence is drawn. Two choices, so a
 * checkmark list rather than a menu; the sheet owns the write.
 */

import type { JSX } from "solid-js";
import type { DiagramsMode } from "@outl/shared/diagram";

import { CheckRow, InsetGroup } from "./ios-list";

export function DiagramsPage(props: {
  value: DiagramsMode;
  onSelect: (mode: DiagramsMode) => void;
}): JSX.Element {
  return (
    <InsetGroup radiogroup="Diagrams" footer="Mermaid fences. Off leaves the highlighted source.">
      <CheckRow label="Pele" checked={props.value === "pele"} onSelect={() => props.onSelect("pele")} />
      <CheckRow label="Off" checked={props.value === "off"} onSelect={() => props.onSelect("off")} />
    </InsetGroup>
  );
}

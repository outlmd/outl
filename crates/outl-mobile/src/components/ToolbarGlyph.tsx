import type { JSX } from "solid-js";
import { isToolbarAction, parseItemId, TOOLBAR_META } from "@outl/shared/toolbar";

/** Icons drawn as a single path: the context-only actions, then the
 *  app commands (keyed by their `MobileAction` name). The context-only
 *  paths are repeated in `OutlKit/Toolbar/ToolbarDrawing.swift` for the
 *  native bar. */
export const PATHS: Readonly<Record<string, string>> = {
  // codeIndent / codeOutdent: `< >` over a shift arrow.
  "arrow.right.to.line": "M8 3L4 7l4 4M16 3l4 4-4 4M4 18h16M17 15l3 3-3 3",
  "arrow.left.to.line": "M8 3L4 7l4 4M16 3l4 4-4 4M20 18H4M7 15l-3 3 3 3",
  // exitFence: a code block open at the bottom, an arrow leaving it.
  "rectangle.portrait.and.arrow.right":
    "M9 16H4V3h16v13h-5M8 7h8M12 11v10M8.5 17.5L12 21l3.5-3.5",
  // tableNextCell: two cells, an arrow crossing the divider.
  "arrow.right.square": "M3 5h18v14H3zM12 5v3M12 16v3M7 12h10M14 9l3 3-3 3",
  // tableNewRow / tableNewCol: a grid with a plus where the new one goes.
  "rectangle.split.1x2": "M3 3h18v10H3zM3 8h18M12 3v10M12 16v6M9 19h6",
  "rectangle.split.2x1": "M3 3h10v18H3zM3 12h10M8 3v18M16 12h6M19 9v6",
  OpenToday: "M4 6h16v14H4zM4 10h16M8 3v4M16 3v4M10 15h4",
  OpenYesterday: "M4 6h16v14H4zM4 10h16M8 3v4M16 3v4M13 13l-3 2 3 2",
  OpenTomorrow: "M4 6h16v14H4zM4 10h16M8 3v4M16 3v4M11 13l3 2-3 2",
  QuickCapture: "M4 20l4-1L19 8l-3-3L5 16zM14 7l3 3",
  TaskList: "M10 6h10M10 12h10M10 18h10M4 6l1 1 2-2M4 12l1 1 2-2M4 18l1 1 2-2",
  OpenReminders: "M6 16V10a6 6 0 0 1 12 0v6l2 2H4zM10 21h4",
  OpenCalendar: "M4 6h16v14H4zM4 10h16M8 3v4M16 3v4",
  SyncNow: "M20 11a8 8 0 0 0-14-4L4 9M4 4v5h5M4 13a8 8 0 0 0 14 4l2-2M20 20v-5h-5",
  OpenDevices: "M3 5h12v10H3zM1 19h14M17 9h5v11h-5z",
  OpenTrash: "M4 7h16M9 7V5h6v2M6 7l1 13h10l1-13M10 11v5M14 11v5",
  OpenPlugins: "M9 3v5M15 3v5M6 8h12v3a6 6 0 0 1-12 0zM12 17v4",
  OpenSettings: "M4 7h10M18 7h2M4 17h2M10 17h10M16 4v6M8 14v6",
  FoldAll: "M7 4l5 5 5-5M7 20l5-5 5 5",
  UnfoldAll: "M7 9l5-5 5 5M7 15l5 5 5-5",
};

/** Anything without an icon of its own: a command prompt. */
const GENERIC_PATH = "M4 5h16v14H4zM8 9l3 3-3 3M13 15h4";

/**
 * A toolbar button's face: a literal glyph (`[[`, `((`, `#`) or an SVG
 * icon. Builtins follow `TOOLBAR_META`, whose `symbol` names are SF
 * Symbol ids; `cmd:` / `plugin:` ids draw `icon` when
 * it names one we have.
 */
export function ToolbarGlyph(props: { id: string; icon?: string }): JSX.Element {
  // A thunk, so a button whose id changes in place repaints.
  return <>{face(props.id, props.icon)}</>;
}

function face(id: string, icon: string | undefined): JSX.Element {
  if (!isToolbarAction(id)) {
    const parsed = parseItemId(id);
    const name = icon ?? (parsed?.kind === "command" ? parsed.action : "");
    return pathIcon(name);
  }
  const style = TOOLBAR_META[id].style;
  if (style.kind === "text") {
    return <span class="font-mono text-callout font-medium">{style.glyph}</span>;
  }
  switch (style.symbol) {
    case "plus":
      return <Svg>{<path d="M12 5v14M5 12h14" />}</Svg>;
    case "increase.indent":
      return (
        <Svg>
          <path d="M3 6h18" />
          <path d="M3 18h18" />
          <path d="M11 12h10" />
          <path d="M4 9l3 3-3 3" />
        </Svg>
      );
    case "decrease.indent":
      return (
        <Svg>
          <path d="M3 6h18" />
          <path d="M3 18h18" />
          <path d="M11 12h10" />
          <path d="M7 9l-3 3 3 3" />
        </Svg>
      );
    case "arrow.up":
      return <Svg>{<path d="M12 19V5M5 12l7-7 7 7" />}</Svg>;
    case "arrow.down":
      return <Svg>{<path d="M12 5v14M5 12l7 7 7-7" />}</Svg>;
    case "arrow.uturn.left":
      return <Svg>{<path d="M9 7L4 12l5 5M4 12h11a5 5 0 0 0 0-10h-1" />}</Svg>;
    case "arrow.uturn.right":
      return <Svg>{<path d="M15 7l5 5-5 5M20 12H9a5 5 0 0 1 0-10h1" />}</Svg>;
    case "bold":
      return <span class="text-callout font-bold">B</span>;
    case "italic":
      return <span class="font-serif text-callout italic">I</span>;
    case "code":
      return (
        <Svg>
          <path d="M8 9l-3 3 3 3" />
          <path d="M16 9l3 3-3 3" />
        </Svg>
      );
    case "checkmark.circle":
      return (
        <Svg>
          <circle cx="12" cy="12" r="9" />
          <path d="M8.5 12.5l2.5 2.5 4.5-5" />
        </Svg>
      );
    case "trash":
      return (
        <Svg>
          <path d="M4 7h16" />
          <path d="M9 7V5h6v2" />
          <path d="M6 7l1 13h10l1-13" />
        </Svg>
      );
    case "keyboard.down":
      return (
        <Svg>
          <rect x="3" y="4" width="18" height="10" rx="2" />
          <path d="M8 18l4 3 4-3" />
        </Svg>
      );
    default:
      return pathIcon(style.symbol);
  }
}

function pathIcon(name: string): JSX.Element {
  const known = Object.prototype.hasOwnProperty.call(PATHS, name);
  return (
    <Svg>
      <path d={known ? PATHS[name] : GENERIC_PATH} />
    </Svg>
  );
}

function Svg(props: { children: JSX.Element }): JSX.Element {
  return (
    <svg
      width="21"
      height="21"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      stroke-width="2"
      stroke-linecap="round"
      stroke-linejoin="round"
      aria-hidden="true"
    >
      {props.children}
    </svg>
  );
}

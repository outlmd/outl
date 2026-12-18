import type { JSX } from "solid-js";

/**
 * Line glyphs for the Settings sidebar, drawn in `currentColor` on a 24px
 * grid with the same 1.75 stroke as `@outl/shared/icons`. Local because
 * the shared set only carries what more than one client draws.
 */
function Svg(props: { children: JSX.Element }): JSX.Element {
  return (
    <svg
      width="15"
      height="15"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      stroke-width="1.75"
      stroke-linecap="round"
      stroke-linejoin="round"
      aria-hidden="true"
      class="shrink-0"
    >
      {props.children}
    </svg>
  );
}

const ICONS: Record<string, () => JSX.Element> = {
  appearance: () => (
    <Svg>
      <circle cx="12" cy="12" r="9" />
      <path d="M12 3a9 9 0 0 1 0 18z" fill="currentColor" />
    </Svg>
  ),
  editor: () => (
    <Svg>
      <path d="M4 20l4-1L19 8a2.1 2.1 0 0 0-3-3L5 16z" />
      <path d="M14 7l3 3" />
    </Svg>
  ),
  journal: () => (
    <Svg>
      <rect x="4" y="5" width="16" height="15" rx="2" />
      <path d="M4 10h16M9 3v4M15 3v4" />
    </Svg>
  ),
  reminders: () => (
    <Svg>
      <circle cx="12" cy="12" r="9" />
      <path d="M12 7v5l3 2" />
    </Svg>
  ),
  workspace: () => (
    <Svg>
      <rect x="4" y="4" width="16" height="16" rx="2" />
      <path d="M10 4v16" />
    </Svg>
  ),
  sync: () => (
    <Svg>
      <path d="M4 8h14l-3-3M20 16H6l3 3" />
    </Svg>
  ),
  privacy: () => (
    <Svg>
      <path d="M12 3l7 3v5c0 4.5-3 8-7 10-4-2-7-5.5-7-10V6z" />
    </Svg>
  ),
  plugins: () => (
    <Svg>
      <rect x="4" y="4" width="7" height="7" rx="1" />
      <rect x="13" y="4" width="7" height="7" rx="1" />
      <rect x="4" y="13" width="7" height="7" rx="1" />
      <path d="M16.5 13v7M13 16.5h7" />
    </Svg>
  ),
  external: () => (
    <Svg>
      <path d="M7 17L17 7M9 7h8v8" />
    </Svg>
  ),
};

export function NavIcon(props: { name: string }): JSX.Element {
  return (ICONS[props.name] ?? ICONS.appearance)();
}

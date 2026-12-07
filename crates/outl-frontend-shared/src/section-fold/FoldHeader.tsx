import type { JSX } from "solid-js";

import { sectionFolded, toggleSectionFolded, type FoldableSection } from "./pref";

export interface FoldHeaderProps {
  section: FoldableSection;
  /** "Backlinks", "Nested pages", "Mentions under this namespace". */
  title: string;
  /** Shown after `title · `, folded too, so a fold never hides the scale. */
  count: JSX.Element;
  /** Text size / colour classes of the toggle. Default `text-xs`. */
  sizeClass?: string;
  /** Classes on the `<header>`. */
  class?: string;
  /** Extra classes on the toggle button (mobile: `min-h-11`, the 44pt floor). */
  buttonClass?: string;
  /** Replaces `toggleSectionFolded(section)`, for a client that must act on the flip. */
  onToggle?: () => void;
  /** Attributes for the toggle button (e.g. a keyboard-reach stop marker). */
  buttonAttrs?: Record<string, string>;
  /** Trailing controls, outside the toggle button. */
  children?: JSX.Element;
}

/**
 * The ▸/▾ header every foldable section below the outline shares.
 * The fold state is the workspace's, synced between devices (`./pref`, RFC
 * 0683); this component only draws it and flips it.
 */
export function FoldHeader(props: FoldHeaderProps): JSX.Element {
  const folded = () => sectionFolded(props.section);
  return (
    <header class={`flex items-baseline justify-between gap-2 ${props.class ?? ""}`}>
      <button
        type="button"
        data-section-fold={props.section}
        aria-expanded={!folded()}
        onClick={() => (props.onToggle ? props.onToggle() : toggleSectionFolded(props.section))}
        class={`flex items-baseline gap-2 rounded px-1 py-0.5 text-left font-semibold uppercase tracking-wide opacity-60 hover:opacity-100 ${props.sizeClass ?? "text-xs"} ${props.buttonClass ?? ""}`}
        {...props.buttonAttrs}
      >
        <span aria-hidden="true">{folded() ? "▸" : "▾"}</span>
        <span>
          {props.title} · {props.count}
        </span>
      </button>
      {props.children}
    </header>
  );
}

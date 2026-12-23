import { Show, type JSX } from "solid-js";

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

export type FoldHeaderViewProps = Omit<FoldHeaderProps, "section" | "count" | "onToggle"> & {
  folded: boolean;
  onToggle: () => void;
  /** Omit while the count is unknown. */
  count?: JSX.Element;
  /** Draw no count at all, rather than an empty one. */
  hideCount?: boolean;
};

/** The ▸/▾ header itself, with the fold state owned by the caller. */
export function FoldHeaderView(props: FoldHeaderViewProps): JSX.Element {
  return (
    <header class={`flex items-baseline justify-between gap-2 ${props.class ?? ""}`}>
      <button
        type="button"
        aria-expanded={!props.folded}
        onClick={() => props.onToggle()}
        class={`flex items-baseline gap-2 rounded px-1 py-0.5 text-left font-semibold uppercase tracking-wide opacity-60 hover:opacity-100 ${props.sizeClass ?? "text-xs"} ${props.buttonClass ?? ""}`}
        {...props.buttonAttrs}
      >
        <span aria-hidden="true">{props.folded ? "▸" : "▾"}</span>
        <span>
          {props.title}
          <Show when={!props.hideCount}> · {props.count}</Show>
        </span>
      </button>
      {props.children}
    </header>
  );
}

/**
 * The header of the synced foldable sections below the outline.
 * The fold state is the workspace's, synced between devices (`./pref`, RFC
 * 0683); this component only binds it to {@link FoldHeaderView}.
 */
export function FoldHeader(props: FoldHeaderProps): JSX.Element {
  return (
    <FoldHeaderView
      title={props.title}
      count={props.count}
      sizeClass={props.sizeClass}
      class={props.class}
      buttonClass={props.buttonClass}
      folded={sectionFolded(props.section)}
      onToggle={() => (props.onToggle ? props.onToggle() : toggleSectionFolded(props.section))}
      buttonAttrs={{ "data-section-fold": props.section, ...props.buttonAttrs }}
    >
      {props.children}
    </FoldHeaderView>
  );
}

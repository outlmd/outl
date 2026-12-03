import type { JSX } from "solid-js";

/**
 * The floating bar over the top of the page: the batch toolbar's shell
 * and the find bar's. One component, so a restyle of one bar is a
 * restyle of both (`DESIGN.md` names them as one shell at one spot).
 *
 * `top-14`, one row below `<ChromeToggleBar />`'s `top-3` capsules: at
 * `top-3` a narrow window put the bar over the right-hand buttons.
 */
export function FloatingBar(props: {
  ref?: (el: HTMLDivElement) => void;
  role?: JSX.HTMLAttributes<HTMLDivElement>["role"];
  onFocusOut?: (e: FocusEvent) => void;
  onMouseDown?: (e: MouseEvent) => void;
  children: JSX.Element;
}) {
  return (
    <div
      ref={props.ref}
      role={props.role}
      class="fixed top-14 left-1/2 z-30 flex -translate-x-1/2 items-center gap-1 whitespace-nowrap rounded-lg border border-(--color-outl-border) bg-(--color-outl-bg-elev) p-1 shadow-lg"
      onFocusOut={props.onFocusOut}
      onMouseDown={props.onMouseDown}
    >
      {props.children}
    </div>
  );
}

/** The thin rule between groups of buttons. */
export function BarDivider() {
  return <span class="mx-1 h-5 w-px bg-(--color-outl-border)" />;
}

/**
 * A text button on a {@link FloatingBar}.
 *
 * `keepFocus` is for a bar whose input must not lose focus to a press:
 * the button never takes focus, by tab or by click.
 */
export function BarButton(props: {
  label: string;
  title: string;
  onClick: () => void;
  danger?: boolean;
  keepFocus?: boolean;
}) {
  return (
    <button
      type="button"
      title={props.title}
      aria-label={props.title}
      tabIndex={props.keepFocus ? -1 : undefined}
      onMouseDown={(e) => {
        if (props.keepFocus) e.preventDefault();
      }}
      onClick={() => props.onClick()}
      class="rounded-md px-2 py-1 text-chrome text-(--color-outl-fg) active:bg-(--color-outl-accent)/[0.12]"
      classList={{
        "text-(--color-outl-destructive) active:bg-(--color-outl-destructive)/[0.12]":
          props.danger,
      }}
    >
      {props.label}
    </button>
  );
}

---
version: alpha
name: outl
description: Local-first outliner. One Rust-owned palette, three clients — terminal, desktop, mobile.
colors:
  bg: "#0c0814"
  bg-elev: "#15101f"
  fg: "#f4f1fa"
  fg-dim: "#b4adc7"
  fg-dimmer: "#7b7390"
  border: "#382c54"
  hint: "#b4adc7"
  accent: "#a78bfa"
  primary: "{colors.accent}"
  accent-fg: "#0c0814"
  accent-soft: "#c4b5fd"
  accent-alt: "#d6ff47"
  warn: "#fbbf24"
  destructive: "#fb7185"
  destructive-fg: "#0c0814"
  ref-link-fg: "#a78bfa"
  tag-link-fg: "#f0abfc"
  md-link-fg: "#7dd3fc"
  bold-fg: "#f4f1fa"
  italic-fg: "#c4b5fd"
  strike-fg: "#7b7390"
  highlight-bg: "#fbbf24"
  highlight-fg: "#0c0814"
  code-fg: "#d6ff47"
  todo-open-fg: "#fbbf24"
  todo-done-fg: "#d6ff47"
  todo-done-body-fg: "#7b7390"
  property-key-fg: "#7b7390"
  property-value-fg: "#c4b5fd"
  heading-fg: "#f4f1fa"
  dim-fg: "#7b7390"
  selected-bullet-bg: "#a78bfa"
  selected-bullet-fg: "#0c0814"
  cursor-block-bg: "#f4f1fa"
  cursor-block-fg: "#0c0814"
  cursor-caret-fg: "#c4b5fd"
  status-normal-bg: "#a78bfa"
  status-normal-fg: "#0c0814"
  status-insert-bg: "#d6ff47"
  status-insert-fg: "#0c0814"
  status-visual-bg: "#f0abfc"
  status-visual-fg: "#0c0814"
  status-message-fg: "#fbbf24"
  list-selected-bg: "#a78bfa"
  list-selected-fg: "#0c0814"
  help-title-fg: "#c4b5fd"
  graph-page-fg: "#a78bfa"
  graph-journal-fg: "#7dd3fc"
  graph-tag-fg: "#f0abfc"
typography:
  body:
    fontFamily: -apple-system, BlinkMacSystemFont, "SF Pro Text", "SF Pro Display", system-ui, "Helvetica Neue", Helvetica, Arial, sans-serif
    fontSize: 17px
    lineHeight: 1.4
  block-inline:
    fontFamily: "{typography.body.fontFamily}"
    lineHeight: 1.5
  ref-chip:
    fontFamily: "{typography.body.fontFamily}"
    fontSize: 15px
    fontWeight: 500
  popover:
    fontFamily: "{typography.body.fontFamily}"
    fontSize: 13px
  desktop-chrome:
    fontFamily: "{typography.body.fontFamily}"
    fontSize: 13px
  desktop-chrome-secondary:
    fontFamily: "{typography.body.fontFamily}"
    fontSize: 11px
  desktop-chrome-tertiary:
    fontFamily: "{typography.body.fontFamily}"
    fontSize: 10px
  desktop-page-title:
    fontFamily: "{typography.body.fontFamily}"
    fontSize: 24px
    fontWeight: 600
    lineHeight: 1.2
    letterSpacing: -0.011em
  palette-input:
    fontFamily: "{typography.body.fontFamily}"
    fontSize: 15px
  mobile-page-title:
    fontFamily: "{typography.body.fontFamily}"
    fontSize: 17px
    fontWeight: 600
  mobile-title2:
    fontFamily: "{typography.body.fontFamily}"
    fontSize: 22px
    fontWeight: 600
  mobile-title1:
    fontFamily: "{typography.body.fontFamily}"
    fontSize: 28px
    fontWeight: 700
  code:
    fontFamily: ui-monospace, monospace
    fontSize: 14px
  meta:
    fontFamily: ui-monospace, monospace
    fontSize: 12px
  chrome-label:
    fontFamily: ui-monospace, monospace
    fontSize: 10px
  gutter:
    fontFamily: ui-monospace, monospace
    fontSize: 9px
rounded:
  sm: 0.25rem
  md: 0.375rem
  lg: 0.5rem
  pop: 0.5rem
  xl: 0.75rem
  2xl: 1rem
  3xl: 1.5rem
  mark: 0.2em
  bottom-bar: 22px
  scan-frame: 28px
  capsule: 9999px
spacing:
  hairline: 3px
  xs: 4px
  sm: 8px
  row-y: 6px
  row-x: 12px
  md: 16px
  indent: 22px
  lg: 24px
  touch-target: 44px
components:
  canvas:
    backgroundColor: "{colors.bg}"
    textColor: "{colors.fg}"
  block-row:
    padding: 3px
    textColor: "{colors.fg}"
    typography: "{typography.body}"
  block-row-selected-rail:
    backgroundColor: "{colors.accent}"
    width: 3px
    rounded: "{rounded.capsule}"
  indent-guide:
    backgroundColor: "{colors.border}"
    width: 22px
  bullet-selected:
    backgroundColor: "{colors.selected-bullet-bg}"
    textColor: "{colors.selected-bullet-fg}"
  ref-link:
    textColor: "{colors.ref-link-fg}"
  ref-chip:
    textColor: "{colors.accent}"
    rounded: "{rounded.md}"
    padding: 2px 6px
    typography: "{typography.ref-chip}"
  tag-link:
    textColor: "{colors.tag-link-fg}"
  md-link:
    textColor: "{colors.md-link-fg}"
  todo-marker-open:
    textColor: "{colors.todo-open-fg}"
  todo-marker-done:
    textColor: "{colors.todo-done-fg}"
  code-inline:
    backgroundColor: "{colors.border}"
    rounded: "{rounded.sm}"
    typography: "{typography.code}"
  highlight-mark:
    backgroundColor: "{colors.highlight-bg}"
    textColor: "{colors.highlight-fg}"
    rounded: "{rounded.mark}"
  popover:
    backgroundColor: "{colors.bg-elev}"
    textColor: "{colors.fg}"
    rounded: "{rounded.md}"
    typography: "{typography.popover}"
    width: 288px
    height: 224px
  error-toast:
    backgroundColor: "{colors.bg-elev}"
    textColor: "{colors.status-message-fg}"
    rounded: "{rounded.lg}"
    padding: 8px
  floating-bar:
    backgroundColor: "{colors.bg-elev}"
    textColor: "{colors.fg}"
    rounded: "{rounded.lg}"
    padding: 4px
  floating-bar-button:
    textColor: "{colors.fg}"
    rounded: "{rounded.md}"
    padding: 4px 8px
    typography: "{typography.desktop-chrome}"
  floating-bar-button-danger:
    textColor: "{colors.destructive}"
    rounded: "{rounded.md}"
    padding: 4px 8px
    typography: "{typography.desktop-chrome}"
  modal-card:
    backgroundColor: "{colors.bg-elev}"
    rounded: "{rounded.pop}"
    width: 520px
  command-palette:
    backgroundColor: "{colors.bg-elev}"
    rounded: "{rounded.pop}"
    width: 520px
  palette-input:
    textColor: "{colors.fg}"
    typography: "{typography.palette-input}"
    padding: 12px 0
  button-primary:
    backgroundColor: "{colors.primary}"
    textColor: "{colors.accent-fg}"
    rounded: "{rounded.md}"
    padding: 6px 12px
    typography: "{typography.desktop-chrome}"
  button-destructive:
    backgroundColor: "{colors.destructive}"
    textColor: "{colors.destructive-fg}"
    rounded: "{rounded.md}"
    padding: 6px 12px
    typography: "{typography.desktop-chrome}"
  button-cancel:
    textColor: "{colors.fg-dim}"
    rounded: "{rounded.md}"
    padding: 6px 12px
    typography: "{typography.desktop-chrome}"
  button-cancel-hover:
    textColor: "{colors.fg}"
    rounded: "{rounded.md}"
    padding: 6px 12px
    typography: "{typography.desktop-chrome}"
  confirm-dialog-mobile:
    backgroundColor: "{colors.bg-elev}"
    textColor: "{colors.destructive}"
    rounded: "{rounded.2xl}"
    width: 280px
  sidebar-row:
    textColor: "{colors.fg-dim}"
    rounded: "{rounded.sm}"
    padding: 3px 12px 3px 16px
    typography: "{typography.desktop-chrome}"
  sidebar-row-hover:
    textColor: "{colors.fg}"
    rounded: "{rounded.sm}"
    padding: 3px 12px 3px 16px
    typography: "{typography.desktop-chrome}"
  sidebar-section-label:
    textColor: "{colors.fg-dimmer}"
    padding: 0 12px 4px
    typography: "{typography.desktop-chrome-tertiary}"
  calendar-day-selected:
    backgroundColor: "{colors.accent}"
    textColor: "{colors.accent-fg}"
    rounded: "{rounded.sm}"
  graph-panel:
    backgroundColor: "{colors.bg-elev}"
    textColor: "{colors.fg}"
    rounded: "{rounded.lg}"
  graph-chip-selected:
    backgroundColor: "{colors.accent}"
    textColor: "{colors.accent-fg}"
    rounded: "{rounded.capsule}"
    padding: 2px 10px
  graph-node-page:
    backgroundColor: "{colors.graph-page-fg}"
    size: 8px
    rounded: "{rounded.capsule}"
  graph-node-journal:
    backgroundColor: "{colors.graph-journal-fg}"
    size: 8px
    rounded: "{rounded.capsule}"
  graph-node-tag:
    backgroundColor: "{colors.graph-tag-fg}"
    size: 8px
    rounded: "{rounded.capsule}"
  sync-dot-online:
    backgroundColor: "{colors.accent-alt}"
    size: 10px
    rounded: "{rounded.capsule}"
  sync-dot-offline:
    backgroundColor: "{colors.warn}"
    size: 10px
    rounded: "{rounded.capsule}"
  device-share-segment:
    backgroundColor: "{colors.accent-soft}"
  help-title:
    textColor: "{colors.help-title-fg}"
    typography: "{typography.desktop-chrome}"
  bottom-bar:
    backgroundColor: "{colors.bg-elev}"
    textColor: "{colors.fg-dim}"
    rounded: "{rounded.bottom-bar}"
  status-badge-normal:
    backgroundColor: "{colors.status-normal-bg}"
    textColor: "{colors.status-normal-fg}"
  status-badge-insert:
    backgroundColor: "{colors.status-insert-bg}"
    textColor: "{colors.status-insert-fg}"
  status-badge-visual:
    backgroundColor: "{colors.status-visual-bg}"
    textColor: "{colors.status-visual-fg}"
  sheet:
    backgroundColor: "{colors.bg-elev}"
    rounded: "{rounded.lg}"
    padding: 16px
  tui-cursor-block:
    backgroundColor: "{colors.cursor-block-bg}"
    textColor: "{colors.cursor-block-fg}"
  tui-cursor-caret:
    textColor: "{colors.cursor-caret-fg}"
  tui-list-selected:
    backgroundColor: "{colors.list-selected-bg}"
    textColor: "{colors.list-selected-fg}"
  tui-heading:
    textColor: "{colors.heading-fg}"
  tui-hint:
    textColor: "{colors.hint}"
  tui-dim:
    textColor: "{colors.dim-fg}"
  tui-property-key:
    textColor: "{colors.property-key-fg}"
  tui-property-value:
    textColor: "{colors.property-value-fg}"
  tui-bold:
    textColor: "{colors.bold-fg}"
  tui-italic:
    textColor: "{colors.italic-fg}"
  tui-strike:
    textColor: "{colors.strike-fg}"
  tui-inline-code:
    textColor: "{colors.code-fg}"
  tui-todo-done-body:
    textColor: "{colors.todo-done-body-fg}"
---

# outl — design specification

## Overview

outl is a local-first outliner: markdown files on disk, a tree CRDT underneath, and three clients that
paint the same graph — a terminal TUI, a Tauri desktop app, and a Tauri mobile app.

The visual identity is **deep-purple canvas, lavender accent, lemon signal**.
Dark by default (`outl`), with a purple-tinted light counterpart (`outl-light`).
The accent violet `#a78bfa` is the brand; the lemon `#d6ff47` is deliberately a different hue
so code, success and DONE never vanish against a selection painted in the accent.

The one rule that outranks every aesthetic preference:

> **`outl_theme::Palette` is the single owner of every colour on every client.**
> Root [`CLAUDE.md`](CLAUDE.md) invariant 13.

A colour is not a hex you type into a stylesheet.
It is a **field on a Rust struct** (`crates/outl-theme/src/palette.rs`) that every preset must fill,
that the compiler enforces, that rides the Tauri wire as JSON, and that becomes a CSS custom property
named `--color-outl-<kebab(field)>` at runtime.

Fields are named for **what the surface is**, never what it looks like.
`ref_link_fg` means "the foreground of a `[[ref]]`" on all three clients — the TUI underlines it,
the desktop paints it as a link with a 60 %-opacity underline that appears on hover, and mobile reads the same
token as a link too: both clients render block text with the `inline` variant of `MarkdownInline`, and the filled
`pill` chip is the default for compact read-only contexts only. The hue is one fact; the treatment is per-client.

This file owns **what it looks like**.
Its counterpart [`UX.md`](UX.md) owns **what happens** — who the user is, what they are in the middle of,
how an interaction behaves, and what we say when a client cannot deliver it.
An affordance has both halves; when they meet, the visual half is specified here and the behavioural half
links back to it.

Design reasoning that this file does not own:

- [`UX.md`](UX.md) — user and world models, interaction patterns, voice, the domain glossary.
- [`docs/theming.md`](docs/theming.md): how a user picks a theme, all eleven presets, per-client consumption.
- [`docs/rfcs/0022-unified-design-tokens.md`](docs/rfcs/0022-unified-design-tokens.md) — why one namespace, rejected alternatives.
- [`docs/shortcuts.md`](docs/shortcuts.md) — every chord.
- [`docs/client-parity.md`](docs/client-parity.md) — generated per-client verdict per action.

### Key Characteristics

- **Deep-purple canvas.** `bg` `#0c0814`, with exactly one elevation step above it, `bg_elev` `#15101f`.
- **One brand hue, used sparingly.** `accent` `#a78bfa` marks selection, active state, links, the caret and the primary action; the selected block's rail is 3px.
- **Lemon is signal, never decoration.** `accent_alt` `#d6ff47` carries code, DONE, insert mode and an online peer, and is deliberately not a shade of `accent`.
- **One namespace, 48 fields.** Every colour is a `Palette` field and reaches a stylesheet as `--color-outl-<kebab(field)>`; eleven presets fill all 48.
- **22px per outline level**, on both GUI clients (`INDENT_PX` on mobile, `ml-[10px] w-3` on the desktop).
- **System type, no web fonts.** The SF stack in `--font-sans`; desktop chrome is 13px (`text-chrome`), the page title 24px, and mobile body 17px.
- **No hex in a client stylesheet.** Translucency is `color-mix()` over a token or an opacity suffix, never an `rgba()`.
- **Three clients, one palette.** The terminal, the desktop and mobile paint the same fields; what a client does differently is declared, not discovered.

### How to read this file

The YAML front matter holds the tokens an agent can reference by name: `colors`, `typography`, `rounded`, `spacing` and `components`, written as `{colors.accent}`.
The prose below owns everything the front matter cannot say: why a token exists, which file paints it, what the alpha is, and what differs per client.
Where the two disagree on a treatment, the prose is the code's description and the front matter is the nearest token.
Read in this order: Overview, then Colors (the contract), then the surface you are changing (Typography, Layout, Elevation, Components), then [Do's and Don'ts](#dos-and-donts) and [the live exceptions](#the-live-exceptions-named), and finally [Known Gaps](#known-gaps) for what is not defined or not yet true.
Front matter colour names are the `Palette` field names in kebab case, with one addition: `primary` is an alias of `accent` that exists only so the design.md linter has a primary colour to find.
It is not a `Palette` field and no stylesheet reads it, so `Palette` stays the single owner of colour.
A component prefixed `tui-` is painted by the terminal client only (so is `bullet-selected`, which keeps its older name), and a component with a `-hover`, `-selected` or `-danger` suffix is a variant that swaps a token without an alpha.
States made with opacity or a `color-mix` are in the [States](#states) table instead, because the front matter has no way to write them.

## Colors

### The contract, end to end

```
crates/outl-theme/src/palette.rs        Palette { accent: String, … }  ← the only definition
crates/outl-theme/themes/*.toml         [dark] / [light] sections      ← the eleven presets, eight files
crates/outl-theme/src/registry.rs       Registry::builtin()            ← the catalog, include_str! per file
        ↓ serde JSON over the Tauri wire (get_theme)
@outl/shared/theme::applyPaletteToRoot  --color-outl-accent: #a78bfa   ← the only writer
        ↓
BlockRow.tsx                            class="bg-(--color-outl-accent)" ← Tailwind v4 shorthand
```

Forty-eight colour fields, eleven presets in eight theme files, and a parser that rejects a preset with a
missing field is what makes "every preset fills every field" a fact rather than a convention:
`Palette::fields()` lists all forty-eight by name, and three Rust guards walk that list
(`every_palette_field_is_hex`, plus the two token tests below).

The TUI skips the CSS half entirely: `theme_from_palette` (`crates/outl-tui/src/theme.rs`) turns each
`#rrggbb` into `ratatui::Color::Rgb(r, g, b)` and re-applies a **fixed** modifier formula — hard-coded once,
never per-preset, so only the hues vary between themes:

- `UNDERLINED` on the three link roles (`ref_link`, `tag_link`, `md_link`) — the only "clickable" things
  in pretty-render mode, and the underline is the affordance — plus the Insert-mode caret, which reaches
  it through `Theme::cursor_caret_on_char` rather than a palette field. The caret is the one modifier
  applied outside `theme_from_palette`, and it still lives in `theme.rs` so the formula keeps one owner.
  It underlines because it paints the character it sits *before* instead of printing a glyph of its own
  ([#320](https://github.com/outlmd/outl/issues/320)), and a foreground colour paints nothing on a space.
  The two roles never collide on the same cell: a caret on a link char also swaps the hue to
  `cursor_caret_fg` and adds `BOLD`.
- `CROSSED_OUT` on `strike` **and** `todo_done_body`.
- `ITALIC` on `italic` alone.
- `BOLD` on emphasis, cursors and every reverse-video chip: `bold`, `selected_bullet`, `cursor_block`,
  `cursor_caret`, `todo_open`, `todo_done`, `heading`, `status_normal` / `_insert` / `_visual`,
  `help_title`, `list_selected`.

A malformed hex degrades to `Color::Reset` rather than panicking, so a bad config never blocks boot —
`every_palette_field_is_hex` is what catches the typo before it gets that far.

`applyPaletteToRoot` (`crates/outl-frontend-shared/src/theme/palette.ts`) walks `Object.entries(palette)`
rather than naming fields, so a new `Palette` field propagates to both GUI clients with no extra wiring:

```ts
for (const [field, value] of Object.entries(palette)) {
  if (field === "name") continue;
  set(`--color-outl-${kebab(field)}`, value);
}
```

### Roles

Every role below is a real field. Grep it in `crates/outl-theme/src/palette.rs`.
Hex values shown are the `outl` (brand, dark) preset.

**Canvas** — the reading surface.

| Field | Hex | What it means |
|---|---|---|
| `bg` | `#0c0814` | The main canvas. In the two ANSI TUI presets this is `Color::Reset` instead, so the terminal's own background shows through. |
| `bg_elev` | `#15101f` | Anything that floats: popovers, modals, sheets, the picker, toasts. The *only* elevation colour — there is no second step. |
| `fg` | `#f4f1fa` | Body text. Also the source of every translucent chrome layer (`bg-(--color-outl-fg)/10`), so chrome adapts to light and dark presets without a second hue. |
| `fg_dim` | `#b4adc7` | Secondary metadata — timestamps, counts, breadcrumb tails. |
| `fg_dimmer` | `#7b7390` | Placeholders, separators, struck-through DONE bodies, property keys. |
| `border` | `#382c54` | Panel and popover borders, indent guides, the skeleton shimmer's base. |
| `hint` | `#b4adc7` | Footer hint text. Aliases `fg_dim` in the brand presets, but stays a separate field so a preset can pull them apart. |

**Accent rail** — the four hues that carry meaning, plus the two foregrounds that pair with them.

| Field | Hex | What it means |
|---|---|---|
| `accent` | `#a78bfa` | Primary. Selection, active state, the ref-link hue, the caret. |
| `accent_fg` | `#0c0814` | The foreground that reads **on** `accent` — primary buttons, the week strip's selected day, the calendar's selected cell, the mark inside a filled checkbox. Pairs with `accent` exactly as `destructive_fg` pairs with `destructive`. |
| `accent_soft` | `#c4b5fd` | Lighter accent: caret, property values, italic, help titles. |
| `accent_alt` | `#d6ff47` | Secondary hue, deliberately *not* a shade of `accent`. Code and DONE live here so they never disappear against an accent-painted selection. |
| `warn` | `#fbbf24` | "Look at this" — open TODOs, transient status messages, the highlighter fill. |
| `destructive` | `#fb7185` | "This cannot be undone" — delete confirmations, remove-peer, error toasts. Added by RFC 0022; before it the TUI and the desktop each picked an ad-hoc red and mobile had a token no other client could see. |
| `destructive_fg` | `#0c0814` | The foreground **on** `destructive`, where it is a solid fill: the mobile error toast, swipe-to-delete. Neither `#ffffff` nor `bg` could have served as a hardcoded pair: measured over the ten presets that existed then, white fails AA on six and the canvas fails on five, and `nord`, `monokai` and `gruvbox` have no passing option between them. |

`warn` and `destructive` are separate on purpose. Collapsing them is how a "3 blocks archived" toast
ends up the same colour as "delete this page permanently".

`destructive_fg` came first and `accent_fg` copied the pattern, which is worth recording because the
pattern is now the default: a hue painted as a solid fill gets a paired foreground, and `highlight_*`,
`selected_bullet_*`, `status_*_*` and `list_selected_*` were all already shaped that way.

`accent_fg` exists because `accent` is authored as **ink** — a hue picked to read against `bg` — and
being a background is a different job. Ten of the eleven presets resolve `accent_fg` to the canvas, which
is why the clients got away without the field for as long as they did. The eleventh is `monokai`, whose
canvas on its pink accent is 3.93:1, under AA; with a real field it picks `#000000` and reaches 5.55:1.
**Never paint `bg` as a text colour on an accent fill** — that is a coincidence, not a pairing, and it
inverts the moment a preset's `bg` stops being the opposite of its `accent`.
`every_fill_pair_passes_contrast` checks both this pair and `accent`-on-`bg`, because the TUI's
`selected_bullet` / `status_normal` / `list_selected` fills do reuse `accent` with the canvas on top.

Twenty-one surfaces were painting that coincidence, and **only eighteen of them were greppable.**
Eighteen spelled it `text-(--color-outl-bg)`, so one search found them. The other three reached the
same place by other spellings and would have survived a search-and-replace: `stroke="white"` on the
checkmark in mobile's `BacklinksSection`, `bg-white` on `Calendar`'s today dot, and
`color: var(--color-outl-bg)` on `.outl-tips-primary` in `@outl/shared/polish`. All twenty-one read
`--color-outl-accent-fg` now, and so does everything added since.
Counted today as `--color-outl-accent-fg` lines in the non-test `.ts` / `.tsx` / `.css` of the three client packages, minus the `@theme` boot declarations, that is 31 call sites in 20 files:
twenty-six foregrounds on an accent fill (twenty-five `text-` utilities and the checkmark's `stroke`),
two inverted day-marker dots that paint `accent_fg` as a *background* on an accent tile,
and three CSS rules (the `--color-selected-fg` alias, the current find-in-page hit, and the tips card in `@outl/shared/polish`).
The lesson is in the counting: a role used by coincidence has no single spelling to search for, which
is the argument for the field and not just for the fix.

**Inline markdown** — `ref_link_fg`, `tag_link_fg`, `md_link_fg`, `bold_fg`, `italic_fg`, `strike_fg`,
`highlight_bg` / `highlight_fg`, `code_fg`.
**TODO prefixes** — `todo_open_fg`, `todo_done_fg`, `todo_done_body_fg`.
**Structural** — `property_key_fg`, `property_value_fg`, `heading_fg`, `dim_fg`.
**Selection / cursor** — `selected_bullet_bg` / `_fg`, `cursor_block_bg` / `_fg`, `cursor_caret_fg`.
**Chrome** — `status_normal_bg` / `_fg`, `status_insert_bg` / `_fg`, `status_visual_bg` / `_fg`,
`status_message_fg`, `list_selected_bg` / `_fg`, `help_title_fg`.
**Graph** — `graph_page_fg`, `graph_journal_fg`, `graph_tag_fg`: the node fill for a page, a journal and a tag page in the graph view.
They answer one question, *what kind of page is this node*, and nothing else: edges are `fg_dimmer`, the current page's ring is `accent`, a node with no links is `fg_dimmer`, and labels use the text roles.
A node is a graphical object, so the bar is WCAG's 3:1 non-text contrast against both `bg` and `bg_elev` (`every_graph_node_colour_reads_on_both_canvases`).
No two kinds may share a hex, and no kind may equal `fg_dimmer` (`the_graph_node_kinds_are_told_apart`), because the fill is the only thing that tells them apart.
Which page is a *tag page* (every inbound link is a `#tag`) is decided in Rust by `outl_actions::graph`, never by the client painting it.

Three pairings worth stating because a preset author will get them wrong:

- `accent` / `accent_fg` must read against **each other**. Reaching for the canvas because it usually
  works is the specific mistake this field was added to stop.
- A find-in-page hit is **not** `highlight_*`, which means `==highlighted==` text the user wrote.
  The desktop paints every hit with `accent` at 28% (`color-mix`) and the current one with the solid
  `accent` fill and `accent_fg` text, the TUI's reverse video in GUI form (`styles.css`, `::highlight()`).
- `highlight_bg` / `highlight_fg` must read against **each other**, not against `bg`.
  `outl-light` proves the point: it keeps a bright `#fde68a` fill on a light canvas, with the comment
  *"a real highlighter pen doesn't get darker on light paper"* — it does **not** mirror `outl()`'s
  `warn`-on-`bg` pairing.
- Every `status_*_bg` is paired with a `status_*_fg` equal to `bg`, so mode badges are reverse-video
  chips. Insert mode is lemon, Normal is violet, Visual is magenta — three hues a user reads at a
  glance without reading the word.

### Case: the namespace collision that let the OS pick a colour

Before RFC 0022 the desktop wrote two namespaces:

```ts
set("--color-ios-bg",  palette.bg);
set("--color-iosd-bg", palette.bg_elev);   // desktop: "iosd" means ELEVATED
```

Mobile's stylesheet used the same prefix for something else:

```css
--color-ios-bg:  #f6f4fb;   /* light */
--color-iosd-bg: #0c0814;   /* mobile: "iosd" means DARK */
```

`MarkdownInline.tsx` — one shared component — read both namespaces (18 `ios-`, 17 `iosd-`) and reached
the `iosd` set through Tailwind's `dark:` variant, which resolves off `prefers-color-scheme`.

So on the desktop, **the operating system appearance setting changed the elevation of markdown blocks**,
with no relationship to the theme the user picked. One token name, two meanings, and the wrong one
selected by a signal that had no business voting.

The guard: `no_client_references_the_legacy_ios_namespace` (`crates/outl-theme/tests/tokens.rs`).
It checks *functional use*, not mention — `var(--color-ios…)`, Tailwind's `(--color-ios…)`,
`setProperty("--color-ios…`, and a `--color-ios…:` declaration — because a test that fails on a clean
tree gets deleted by the first person who hits it, taking the real guard with it.

### Case: the boot value that cost the first painted frame

The desktop's `@theme` block declared `--color-outl-ref-link` where the `Palette` field is `ref_link_fg`.

What that did **not** cost: the utility still resolved. Tailwind v4's `text-(--var)` shorthand reads a
CSS custom property at paint time whether or not `@theme` declares it — `--color-outl-status-normal-bg`,
`--color-outl-help-title-fg` and `--color-outl-status-insert-bg` are absent from `@theme` today and
render correctly in the built bundle.

What it actually cost: **the first painted frame**. Before `applyPaletteToRoot()` runs over the wire,
`@theme` is the only source of a value. Refs, tags, markdown links, inline code and TODO markers
rendered with that one property unset for one frame, then repainted correctly.

The guard is `the_theme_tokens_match_the_palette` (same file), which reverse-maps every
`--color-outl-*` name in each client's `@theme` block to a `Palette` field and fails on a name with no owner.
It caught this on its first run.

`every_token_a_component_uses_has_a_palette_field` (same file) runs the same check one layer out, over
every `.ts` / `.tsx` / `.css` in the three client crates rather than the `@theme` blocks, and it carries
an `assert!(scanned > 50)` so a scanner that stops reading the right shape fails loudly instead of
passing on an empty sweep. Both are needed: `@theme` is where a *boot value* goes missing, a component
is where an *invented name* goes in, and Tailwind resolves an invented name to an unset property rather
than a compile error.

### Case: the unlayered reset that outranked every text colour

Mobile's `styles.css` carried this, outside any `@layer`:

```css
button, input, textarea { font-family: inherit; font-size: inherit; color: inherit; }
```

**An unlayered rule beats any layered rule, regardless of specificity.** Tailwind v4's utilities live in
`@layer utilities`. So `color: inherit` here outranked every `text-*` class on a `<button>`, and every
text colour set directly on a button in the mobile client did nothing — not one surface, all of them.
In the built CSS, by byte offset: `@layer utilities{` starts at 7206 and
`.text-\(--color-outl-bg\){color:var(--color-outl-bg)}` sits at 26512 inside it, while
`button,input,textarea{…color:inherit}` sat at 57773, outside every layer.

What a user reported was one tile: the week strip's selected day rendering near-black text on the purple
accent fill. The tell that cracked it is in the same `selected()` branch — the day-marker dot uses
`bg-(--color-outl-accent-fg)` and painted correctly, while the label using
`text-(--color-outl-accent-fg)` did not. The reset touches `color`, never `background-color`.

Two hypotheses were tested and **refuted**, and both are the obvious guess:

- *Tailwind never generated the utility.* It did. A fresh build emits it; a stale `dist/` was the red
  herring, and `dist/` is gitignored, so the artifact a reader inspects is whatever they last built.
- *Solid's `classList` does not split a multi-class key.* It does. The purple fill came from the same
  key as the dead text colour, so the key applied.

The fix was to delete the `color: inherit` line and nothing else. Tailwind's preflight already declares
`button, input, select, optgroup, textarea { font: inherit; color: inherit }` **inside `@layer base`**,
which is the correct position: an author layer still beats the UA sheet's `buttontext`, and a utility
still beats the layer. `font-family` and `font-size` were deliberately left unlayered. They defeat
`text-[16px]` on a button in exactly the same way, and changing that is a typography decision across the
whole app rather than part of this fix — it is a live exception, not an oversight nobody noticed.

Unlayered is not the bug, though, which is why this case sits next to a place the codebase does it on
purpose: `.outl-row-chrome` is unlayered so it can own `opacity` against a Tailwind utility, and that is
correct. What separates the two is the selector, not the layer — see
[Layout → unlayered is a sharp tool](#outline-indentation--22px-per-level-on-both-gui-clients).

## Typography

One family, system-native, declared once as `--font-sans` in each client's `@theme` block and
identical in both:

```css
--font-sans:
  -apple-system, BlinkMacSystemFont, "SF Pro Text", "SF Pro Display",
  system-ui, "Helvetica Neue", Helvetica, Arial, sans-serif;
```

No web fonts. Nothing is fetched at boot, so there is no FOUT and no network dependency in an app whose
whole premise is local-first.

Mobile sets the base in `crates/outl-mobile/src/styles.css`:

```css
body {
  font-family: var(--font-sans);
  font-size: 17px;          /* iOS body size, not 16 */
  line-height: 1.4;
  font-synthesis: none;     /* never fake a weight the family doesn't have */
  text-rendering: optimizeLegibility;
  -webkit-font-smoothing: antialiased;
}
```

`font-synthesis: none` is load-bearing: `MarkdownInline` renders `**bold**` as `font-semibold` (600), and a synthesised 600 on a family that has a real one looks smeared next to the real one on the next line.

The scale, as it actually appears in the code:

| Role | Size | Where |
|---|---|---|
| Page title (desktop) | 24px, semibold, `leading-[1.2] tracking-[-0.011em]` | the `<h1>` is in `PageHeader.tsx`, the words in `PageTitle.tsx`. A journal reads as a day (`Today`, `Yesterday`, `Thursday`) with the full date beside it at 15px in `fg-dim`, from `journalHeading()` in `@outl/shared/journal`; `Today` takes `accent`, the one place the header uses it. The ISO slug moves to the eyebrow, in mono, because it is the file name |
| Journal title (mobile) | 17px, semibold | `JournalHeader.tsx`, same `journalHeading()`, date line at 12px under it on every day so the header height never changes |
| Body | 17px / 1.5 | mobile `BlockBody` and `BlockTextarea`; desktop has no CSS base for block text: `DesktopSettings.font_size` (default `15`) is stored and editable in `SettingsModal`, but no stylesheet or component reads it, so a block renders at the webview's default size. The ratio is one shared token, `--outl-block-leading` in `@outl/shared/polish`, the same value on a row and on its edit textarea, so a row does not re-flow when it enters edit mode, and pinned in both clients by `polish/parity.test.ts`. Mobile's `body` still declares 17px / 1.4 as the page default |
| Block heading, `#` to `######` (read mode) | desktop 1.6, 1.4, 1.2, 1.1, 1, 0.9em; mobile `title1`, `title2`, `title3`, `body`, `callout`, `subheadline`; semibold, `leading-tight` | `BlockBody.tsx` (desktop), `BlockReadBody.tsx` (mobile). Level 6 is `fg-dim`. The edit textarea stays at body size and shows the raw marker |
| Ref / tag chip, resolved block ref (`pill` only) | 15px, weight 500 | `MarkdownInline.tsx` `pill` variant, which no block text uses today |
| Inline code, file / asset chip | 14px | `MarkdownInline.tsx` — `` `code` `` and `FileChip` |
| Desktop chrome, primary | 13px, `text-chrome` | what you read in chrome: a sidebar row, a button, a dialog's body, a popover row, a palette result, a field. The macOS size for the same controls |
| Popover row (desktop), orphaned block ref, embed | 13px | the popover rows read `text-chrome`, one `SuggestPopup` shell in `SuggestPopups.tsx` serves all four desktop dropdowns; an unresolved `((ref))` is 13px mono |
| Secondary meta | 12px, mono | truncated paths, the mobile date line |
| Desktop chrome, secondary | 11px, `text-chrome-secondary` | what labels chrome: the page eyebrow, the zoom path, section and group headings, a chord, the status line, a hint under a setting, the sidebar calendar's days |
| Chrome label (mobile) | 11px | `.outl-trust-heading`, mobile's `PageHeader` eyebrow (uppercase) |
| Desktop chrome, tertiary | 10px, `text-chrome-tertiary` | the smallest marks: a section header in caps, a badge, the vim mode badge, a weekday, a footer hint, the code-fence language label |
| Gutter | 9px, mono | `BlockRow.tsx` left gutter. |

The desktop's three chrome sizes are tokens in `src/styles.css`'s `@theme` (`--text-chrome`, `--text-chrome-secondary`, `--text-chrome-tertiary`), never a `text-[Npx]` in a component.
They set the size and nothing else, so a row keeps the line height its container gives it.
Block text is not chrome: it takes `DesktopSettings.font_size`, and the files that paint it are outside the rule.
`components/chrome-native.test.ts` refuses a raw chrome size and lists the few lines that keep one, each with its reason.

The `typography` tokens in the front matter follow the same split.
`body` is the mobile page default (17px, 1.4, `crates/outl-mobile/src/styles.css:321-322`), and it keeps that name because other tokens reference `{typography.body.fontFamily}`.
The `desktop-chrome`, `desktop-chrome-secondary` and `desktop-chrome-tertiary` tokens are the three chrome sizes (13, 11 and 10px, `crates/outl-desktop/src/styles.css:98-100`), `desktop-page-title` is `PageHeader.tsx:168` (24px, 600, 1.2, -0.011em) and `palette-input` is `Picker.tsx:234` (15px).
`mobile-page-title` is `JournalHeader.tsx` (`text-body`, 17px, semibold), `mobile-title2` is the sheet titles (22px, `TasksSheet.tsx:64`) and `mobile-title1` is the Devices title (28px, `devices/TitleRow.tsx:17`); `text-large-title` (34px) is the Settings page title (`SettingsSheet.tsx:281`), the one place the scale tops out; mobile sizes multiply by `--outl-type-scale`, so the front matter shows the scale at 1.
`block-inline` carries a line height only, `--outl-block-leading: 1.5` (`@outl/shared/polish/styles.css:18`), because no code sets a desktop block font size.

Mobile type follows the system text size.
A size is one of the tokens named after the iOS text styles: `micro` 10, `caption2` 11, `caption1` 12, `footnote` 13, `code` 14, `subheadline` 15, `callout` 16, `body` 17, `title3` 20, `title2` 22, `title1` 28, `large-title` 34, each multiplied by `--outl-type-scale`.
A pixel size in a class is a size the user's Settings cannot reach, so `text-[Npx]` is banned on mobile (`lib/text-scale.css.test.ts`).
Content scales from 0.82 to 2.0, and chrome with a fixed set of controls (`.outl-chrome-type`) stops at 1.3, the way UIKit bars do.
A row that holds text takes `min-h-*`, so a larger size wraps instead of clipping.

Chrome icons are line SVGs from `@outl/shared/icons`, hand-drawn on a 24px grid with a 1.75 stroke, rendered at 14px by default and stroked in `currentColor` so they take the palette token of the text next to them.
Eleven of them (`rg -c` of the named exports in `icons/index.tsx`, `PageGlyph` excluded), in the spirit of Lucide (ISC) rather than copied from it.
`PageGlyph` is the one place that picks a page's icon: its own `icon::` when set, else the calendar or page line icon.
Emoji in chrome are out: they bring their own colours, render differently per OS, and read as content.
That holds for every surface, not just the ones a screenshot caught: the desktop's attach button (`PaperclipIcon`), the link and asset chips in `MarkdownInline` (`PageIcon` / `ImageIcon`), and the namespace rows in `NestedPages`, which asks `PageGlyph` rather than spelling its own `icon || "📄"` fallback.

A journal heading is written in English unless the caller asks for a locale.
`journalHeading()` writes `Today` / `Yesterday` / `Tomorrow` itself, so handing the date to the host's locale put two languages in one line — a macOS pt-BR machine read `Today 12 de outubro de 2026`, and a day further out read `quinta-feira` where the accent test expects `Today`.
The default now formats from the module's own `MONTH_NAMES` / `WEEKDAY_NAMES`, which is also what makes the test deterministic: under `LC_ALL=pt_BR.UTF-8` the old code passed every assertion that named a locale and failed the one that didn't.

The page header carries no rule under it.
A full-width border read as two stacked panes, with the title belonging to the chrome instead of to the outline it names; spacing separates them now.
Page chrome that is not the title — attach a file, page history — sits in the eyebrow, so nothing with a label floats between the title and the first block.

Monospace is a **role**, not a decoration. It marks "this is a literal": inline code, code-fence language
labels, block ids, file paths, keyboard chords, a journal's ISO slug in the eyebrow, and a `((ref))` that
could not resolve. Prose never uses it.

Weight carries only two values: normal, and `font-semibold` for `**bold**`.
Emphasis beyond that is carried by hue (`italic_fg`, `strike_fg`), which is what lets the TUI express
the same distinctions with `Modifier::ITALIC` and a colour and get an identical reading.

## Layout

The base unit is **4px** (Tailwind's default scale, unmodified), and layout reaches for `p-2` / `gap-3` /
`mb-4` before it reaches for a bracket. A hundred and eight arbitrary pixel values survive across the two clients
(`rg -o '\[-?[0-9.]+px\]'` over their non-test `.tsx`): 36 are 1 to 6px nudges aligning a glyph against text it sits beside (a bullet's `mt-[5px]`, a
hairline's `-left-[2px]`), and the other 72 are larger, mostly the widths of fixed surfaces (`w-[520px]`), touch targets (`h-[44px]`) and type sizes (`text-[13px]`).
Two carry a design decision rather than an alignment, and those two are below.

The `spacing` tokens in the front matter are the values the components repeat, not a declared scale: `hairline` 3px (the row padding and the rail), `xs` 4px, `sm` 8px, `md` 16px (mobile's base left padding), `indent` 22px and `lg` 24px (`py-6` in `TasksPanel.tsx:133`, `mt-6` in `PageSections.tsx:61`).
`row-y` 6px and `row-x` 12px are `py-1.5` and `px-3`, the padding of a desktop dialog button (`ConfirmDialog.tsx:105`) and a popup row.
`touch-target` 44px is the floor mobile components declare one by one, and is described under [Touch Targets](#touch-targets).

### Outline indentation — 22px per level, on both GUI clients

This is the single most load-bearing measurement in the product, and the two clients arrive at it differently
while agreeing on the number.

Mobile computes it (`crates/outl-mobile/src/components/BlockBody.tsx`):

```ts
export const INDENT_PX = 22;
export function rowPadLeft(depth: number): number {
  return 16 + depth * INDENT_PX;
}
```

It is a function and not an inline expression because `BlockRow` positions the parent-to-children guide
line against the same number, and two copies of `16 + depth * 22` in two files is two chances to move one.

Desktop renders it structurally — one hairline guide element per ancestor level
(`crates/outl-desktop/src/components/BlockRow.tsx`):

```tsx
<For each={Array.from({ length: props.depth })}>
  {() => (
    <span
      aria-hidden="true"
      class="ml-[10px] w-3 shrink-0 self-stretch border-l border-(--color-outl-border)/20"
    />
  )}
</For>
```

`ml-[10px]` + `w-3` (12px) = 22px per level. Mobile's hairline sits at `16 + depth * 22 + 5` px, at 35 % border
opacity; the desktop's at 20 %. Both are `aria-hidden`, and both are deliberately **not** `.outl-row-chrome`.
A guide is a *column* cue, read as a line down the whole page, so revealing it per row makes it flicker under
the pointer and never shows the structure it exists to show. The fold chevron is per-row chrome and does hide.
That is the layout principle in one element: **structure visible on demand, prose visible always.**

`.outl-row-chrome` is defined in the desktop's `styles.css`, unlayered so it wins over Tailwind's utilities:
`opacity: 0` at rest, `1` on `:hover`, `:focus-within`, and the row's `data-selected` / `data-visual` /
`data-editing` states. `focus-within` is load-bearing rather than decorative, since without it the chevron is
unreachable by keyboard and "quieter at rest" becomes "fold is mouse-only". The fade is dropped under
`prefers-reduced-motion`.

It marks the fold chevron and nothing else. The bullet carried it once, which would have hidden the primary
affordance of an outliner; the class had been applied to three elements and only one of them was chrome.

**Unlayered is a sharp tool, and which end you are holding depends on the selector.** An `@layer` rule
always loses to an unlayered one regardless of specificity, so leaving a rule outside a layer is the only
way to own a property that a Tailwind utility also sets. On a class *you* wrote and only put where you
meant it — `.outl-row-chrome` owning `opacity` — that is a deliberate, local override, and the
element it applies to is the element you were thinking about. On an **element selector** it is a silent
killer: it reaches every button, input and textarea in the app, including the ones that do not exist yet,
and the utility it defeats fails by rendering nothing rather than by erroring. That is exactly how
`button { color: inherit }` killed every button text colour on mobile — same mechanism, opposite outcome,
one selector apart. The test is not "is unlayered allowed here" but **"how many elements does this
selector reach, and did I choose all of them?"**

### The two odd numbers

- **3px** — the selected-block rail: `absolute top-[4px] bottom-[4px] -left-[2px] w-[3px] rounded-full bg-(--color-outl-accent)`.
  At 4px it reads as a border; at 2px it disappears on a non-Retina display.
  The same 3px is the desktop row's own vertical padding (`py-[3px]`), which is what keeps a dense outline
  from reading as a list of cards; `.outl-reading` adds 2px more per side when reading rhythm is on.
- **16px** — mobile's base left padding before indentation starts, so depth 0 is not flush to the safe-area edge.

### Viewport and scroll ownership

The desktop pins the height chain to the viewport rather than letting it grow
(`crates/outl-desktop/src/styles.css`, inside `@layer base`):

```css
html, body, #root { height: 100%; }
body, #root { overflow: hidden; }
```

`height: 100%`, not `min-height: 100vh`. With `min-height`, every descendant `h-full` resolves against an
unbounded parent, the outline's inner `overflow-y-auto` concludes it already fits, and the whole document
scrolls instead of the column. **Exactly one element opts into scrolling, explicitly.**

`@layer base` is required so Tailwind's preflight does not win the cascade and paint a white window.

### Safe areas (mobile only)

Both mobile shells are edge-to-edge, so the status bar, notch and home indicator sit on top of the page, and
neither webview publishes them reliably through `env(safe-area-inset-*)`.
The native side therefore measures the insets (iOS `safeAreaInsets`, Android system bars plus display cutout)
and `crates/outl-mobile/src/lib/safe-area.ts` applies them as `--safe-area-inset-top|right|bottom|left` on
`:root`, once, at boot.
`styles.css` declares the same four properties from `env(safe-area-inset-*, 0px)` as the fallback for a browser
or a platform that never reports.
**Components read the variable, never `env()`**, and the fallback always carries a length: a unitless one makes
`max(var(...), 12px)` invalid and drops the whole declaration.
Never hard-code a device's status-bar height; the value is whatever the system reports for that device and
orientation.

Every edge-anchored surface reserves its inset, with a floor so it is never flush on a device that has none.
The canvas and the header background still run edge-to-edge: the inset is padding on the chrome, not a margin.

```tsx
style={{ bottom: "max(var(--safe-area-inset-bottom), 16px)" }}   // SelectionToolbar.tsx
style="padding-top: max(var(--safe-area-inset-top), 12px);"      // JournalChrome.tsx
```

## Elevation & Depth

**There is exactly one elevation step.** `bg` is the canvas; `bg_elev` is everything that floats.
A third level would need a field every one of the eleven presets (including `nord`, `monokai`,
`solarized`) has to answer honestly, and a terminal has no answer for "two steps above the canvas".

Depth is carried by **border + shadow + translucency**, never by a second background hue:

```tsx
// SuggestPopups.tsx (desktop) — one shell for all four autocomplete dropdowns
class={`absolute top-full left-0 z-30 mt-1 max-h-56 overflow-y-auto rounded-pop
        border border-(--color-outl-border)/60 bg-(--color-outl-bg-elev) p-1 text-[13px]
        shadow-pop ${props.widthClass}`}
```

Width is the only thing the four differ on, passed as a Tailwind literal so the JIT scanner still sees it:
`w-72` (288px) for page refs, emoji and slash commands, `w-96` (384px) for block search, which shows a
block's text and needs the room. `max-h-56` (224px) is shared. Everything else about the surface — radius,
border, elevation, row size, active-row treatment — is declared once, because four near-identical copies
inside `BlockRow.tsx` is what it used to be, and a fix applied to one had to be re-applied to the other
three by hand.

Translucent chrome derives from `fg`, not from a dedicated token: `bg-(--color-outl-fg)/10`,
`border-(--color-outl-fg)/15`, `active:bg-(--color-outl-fg)/20`. That is why chrome inverts correctly on a
light preset with no `dark:` variant anywhere.

Desktop has one more, for the popover:

```css
--shadow-pop:
  0 1px 2px color-mix(in srgb, var(--color-outl-fg) 6%, transparent),
  0 8px 24px color-mix(in srgb, var(--color-outl-fg) 10%, transparent);
```

Mobile declares three non-colour chrome tokens in its `@theme` block:

```css
--radius-capsule: 9999px;
--shadow-capsule: 0 4px 16px color-mix(in srgb, var(--color-outl-fg) 10%, transparent);
--blur-chrome: 24px;
```

`--shadow-capsule` composes the active `fg` rather than a frozen `rgba(0,0,0,…)`. A hardcoded black shadow
would be invisible on `outl` (dark canvas) and heavy-handed on `outl-light`. Eleven mobile components read it.

The other two are **declared and consumed by nobody.** `--radius-capsule` has no reference outside its
own declaration — every capsule spells `rounded-full`, which is the same 9999px, so the visual result is
right and the token is not the owner. `--blur-chrome: 24px` likewise: all 39 blurred surfaces in the mobile client (`backdrop-blur` in its non-test `.tsx`) use
Tailwind's own `backdrop-blur-sm` / `-md` / `-xl` / `-2xl`, plus one `backdrop-blur-[2px]` on the `ConfirmDialog` scrim. Neither is enforced by anything, because
`the_theme_tokens_match_the_palette` only reverse-maps `--color-outl-*` names. Listed here so the next
person to read the `@theme` block does not infer a system that is not wired up.

Mobile's bottom sheets come in three shapes, all **one** step above the canvas — the difference is how
much they admit about what is under them, not how high they float:

| Shape | Treatment | Who |
|---|---|---|
| Edge-to-edge, translucent | `rounded-t-2xl bg-(--color-outl-bg)/85` (or `/90`), `backdrop-blur-2xl backdrop-saturate-150`, `shadow-2xl` | `Calendar`, `DevicesSheet`, `HistorySheet`, `PageSwitcher`, `TasksSheet` — full-height browsing surfaces, where the blurred outline behind says "you are still on that page" |
| Edge-to-edge, opaque | `rounded-t-2xl bg-(--color-outl-bg-elev)` | `CaptureSheet`, `PluginSheet` — you are typing into this, so nothing behind it should move |
| Inset card | `mx-3 mb-2 rounded-2xl bg-(--color-outl-bg-elev)/95 shadow-[var(--shadow-capsule)] backdrop-blur-2xl` | `TemplateSheet`, `RemindersSheet`, `PropertiesSheet` — short lists; the 12px side gutter is what makes a card read as a card instead of a truncated sheet |

The inset-card container string is byte-identical across its three, and each pairs with a detached
`mx-3 rounded-2xl` action row below it, iOS action-sheet style.

A fourth shape is not a sheet at all: the **full-screen page**, `fixed inset-0 z-[55] flex flex-col bg-(--color-outl-bg)` with `outl-fade-in` (`SettingsSheet.tsx:242`).
It is opaque, has no radius and no shadow, and covers the header and the bottom bar, because it is a destination and not a detour.
Only `SettingsSheet` uses it, since it is the one surface holding preferences rather than workspace content.
Its subpages (Background Sync, Journal Title, Diagrams) push inside it with `outl-slide-in` rather than stacking another sheet.

**Every shape is bounded by the screen, and its rows scroll.**
A sheet is `position: fixed` against `bottom-0`, so its height is its content's and nothing scrolls it.
Content taller than the viewport therefore puts the top of the card above the top edge, unreachable, and
takes the grab handle with it, so the sheet cannot even be dragged shut.
*How* it is bounded follows from where the shape puts the card.
An inset card sits inside a transparent positioned wrapper, so the wrapper takes `max-h-dvh` plus a top
safe-area padding, which costs nothing while the sheet is short.
An edge-to-edge sheet *is* the card, so it takes `max-height: calc(100dvh - max(var(--safe-area-inset-top),
12px))` instead: a padding there would open a gap above the handle on every portrait phone, where nothing
was wrong.
A sheet pinned by both `top` and `bottom-0` is already bounded by the gap between them.
`crates/outl-mobile/src/components/sheets.bounded.test.ts` holds the per-sheet table and fails on a new
sheet that declares none of the three.

Landscape is what makes this certain rather than marginal, since both platforms allow it, and it is also
where a width-driven height bites.
`Calendar`'s day cells are `aspect-square` in seven columns, so width drives height: a landscape iPhone
made the columns ~101pt and the grid alone 627pt inside a 402pt viewport.
Hence `max-w-[28rem]` on the grid, which is above every portrait phone's width, so a date cell stays a
date cell without portrait changing at all.

### Case: deleting a hardcoded colour is not the same as restoring a working one

RFC 0022 deleted a `prefers-color-scheme` block that carried the skeleton shimmer's two raw rgba values.
That left the shimmer with **no colour at all** — the shimmer had to be re-derived:

```css
.outl-skeleton {
  background: linear-gradient(90deg,
    color-mix(in srgb, var(--color-outl-border) 40%, transparent) 0%,
    color-mix(in srgb, var(--color-outl-border) 70%, transparent) 50%,
    color-mix(in srgb, var(--color-outl-border) 40%, transparent) 100%);
  background-size: 200% 100%;
  animation: outl-skeleton-shimmer 1400ms ease-in-out infinite;
}
```

`color-mix()` over a palette token is the sanctioned way to express an alpha. `Palette` deliberately does
**not** carry rgba values: an alpha is a webview concept, and the terminal that also reads this struct has
no answer for it.

## Shapes

| Token | Value | Applied to |
|---|---|---|
| `rounded` / `rounded-sm` | 0.25rem | inline code, small chips, ghost buttons, the desktop block row itself (both spellings are 0.25rem in Tailwind v4) |
| `rounded-md` | 0.375rem | ref chips, rows inside a popover |
| `rounded-pop` | 0.5rem | desktop popovers: autocomplete, the property editor, the quick switcher (`Picker`), quick capture. Paired with `shadow-pop`, both in `crates/outl-desktop/src/styles.css`. The active row is `bg-(--color-outl-accent)/15` on `fg` text, not a solid accent fill, so the accent stays a highlight and never becomes a background |
| `rounded-lg` | 0.5rem | the desktop `ErrorToast`, and rows inside a mobile sheet |
| `rounded-2xl` / `rounded-t-2xl` | 1rem | mobile sheets — all four corners on an inset card, top two on an edge-to-edge sheet |
| `rounded-[0.2em]` | em-relative | the `<mark>` highlight — scales with the text it wraps, so a highlight in a 13px popover is not visually rounder than one in 17px body |
| `rounded-full` | 9999px | mobile floating capsules (header actions, edit toolbar), the `Toast` pill, the selection rail. `--radius-capsule` declares the same value and nothing reads it |
| 28px | absolute | the barcode scan frame, an overlay drawn on a live camera feed and not on a themed surface |

The `rounded` tokens in the front matter add four names to that table.
`pop` is `--radius-pop` (`crates/outl-desktop/src/styles.css:58`).
`xl`, `2xl` and `3xl` are Tailwind v4's own `--radius-xl` 0.75rem, `--radius-2xl` 1rem and `--radius-3xl` 1.5rem; neither client's `@theme` overrides them, and they appear only in mobile components (`WeekStrip.tsx` `rounded-xl`, the sheets `rounded-2xl`, the multi-line `Toast.tsx:118` `rounded-3xl`).
`bottom-bar` is the 22px radius of `BottomBar.tsx:60`.

Borders are **hairlines**: `1px` at reduced opacity against a palette token
(`border-(--color-outl-border)/20` for indent guides, full `border-(--color-outl-border)` for popovers).
outl never draws a heavy divider; separation comes from whitespace first, hairline second, shadow third.

### Motion

Three ease curves. Two are mobile's own sheet physics, in `crates/outl-mobile/src/styles.css`:

```css
--ease-spring-out: cubic-bezier(0.16, 1.08, 0.38, 1); /* sheets arriving — overshoots a hair */
--ease-spring-in: cubic-bezier(0.32, 0.72, 0, 1);     /* settles to rest, no bounce */
```

The third is shared by both GUI clients, in `@outl/shared/polish/styles.css`, with its two durations:

```css
--outl-motion-fast: 120ms;
--outl-motion-base: 180ms;
--outl-ease-out: cubic-bezier(0.2, 0.8, 0.2, 1);
```

Everything in that file is under 200ms and touches only `opacity` and `transform`, so no reveal, unfold or
drop-target highlight can reflow the outline. That is the rule the shared curve exists to encode; mobile's
two springs are allowed to overshoot because a sheet is a surface arriving, not text moving.

`.outl-slide-in` (`crates/outl-mobile/src/styles.css:111-124`) sits beside `.outl-sheet-up` and is the subpage push of the Settings page: `translateX(24%)` to `0` with opacity `0` to `1`, 360ms on `--ease-spring-out`.
It moves only `transform` and `opacity`, and `prefers-reduced-motion` sets `animation: none` on it, so a subpage simply appears.

Durations, measured: press 80ms transform / 120ms opacity, row-chrome fade and drop-target 120ms, unfold
and focus-mode fade 180ms, fade-in 200ms, sheet drag-release 220ms, toast 320ms, sheet 360ms, saved-mark
400ms, sync-dot settle 420ms, skeleton loop 1400ms.
Press feedback is `scale(0.96)` + `opacity 0.7` — the smallest transform that still reads as a tap.

**One exception to the 200ms rule: the landing flash.**
A block reached from a backlink's breadcrumb is tinted `accent/[0.14]`, held 1200ms (`landedMarks`, a `createSavedMarks(1200)`) and faded over 400ms.
Only its opacity moves, on an `aria-hidden` `pointer-events-none` span inside the row, so nothing reflows; under `prefers-reduced-motion` it is a static tint for the same hold.
It lives in each client's `BlockRow.tsx` rather than in `polish/styles.css`, because it is longer than anything that file allows.
It is a place marker, not an interaction response, and it is the only motion here that outlasts a second: do not cite it for a new one.
The terminal has no flash; the selection is the marker there.

## Native feel

outl ships in a webview, and nothing on screen should say so.
`@outl/shared/native/styles` is the one owner of the rules below, imported by both GUI clients right after `tailwindcss` and kept inside `@layer base` so a utility can still override it.
`native.test.ts` beside it pins the import, the layer and the two bans at the end of this section.

**Chrome is not text.**
`html` is `user-select: none`, so a drag across the sidebar, the page header, a toolbar, a dialog or a toast selects nothing, and a long-press on a phone opens the app's menu instead of the iOS loupe.
Text that is the user's content opts back in with `.outl-selectable`: a desktop block in read mode, a code fence, a table, the error toast's message, the About window's version line.
Every field (`textarea`, `input`, `[contenteditable]`) opts back in unconditionally, because WebKit can refuse typing into a field that inherits `none`.
Mobile does not mark read-mode blocks selectable: long-press there is the block menu, and "Copy text" is in it.

**The pointer is an arrow.**
A button, a bullet, a chevron and a row are controls, and a native control does not turn the pointer into a hand.
The pointing hand is for what reads as a link in text: a `[[ref]]`, a `#tag`, a URL, an embed title, a backlink's breadcrumb, a code fence's template name.
A block in read mode shows the I-beam, since a click there starts editing.

**Nothing drags a ghost of itself.**
Images and icons are `-webkit-user-drag: none`, and inline `<img>` is `draggable={false}`.
Dropping a file onto the app is untouched: that is `@outl/shared/drag-drop`, not a DOM drag.

**The window does not bounce.**
`overscroll-behavior: none` on `html`, and on the desktop `overflow: hidden` too, so a flick past the end of the outline does not rubber-band the whole window.
The scrollers inside keep their own elastic edge, which is what a native scroll view does.

**One text rendering everywhere.**
Font smoothing and `text-rendering` sit on `html`, not only on the outline column, so the sidebar and a dialog no longer render a different weight from the text beside them.

**On macOS the window is the material, not a frame around a page.**
The title bar is an overlay, the traffic lights sit in the sidebar's top row beside the chrome capsule, and the sidebar shows the system Sidebar material through a tint of `--color-outl-bg`.
The tint is not decoration: the material follows the OS appearance, not the outl theme, and without it a dark theme on a light Mac puts light text on a light sidebar.
The outline column stays the opaque theme background.
The page goes transparent only while the shell's sidebar is mounted: the loading screen, the workspace picker and onboarding have no tinted region, so they keep the opaque theme background.
All of it keys on `<html data-window-chrome="mac-vibrant">`, which only a macOS Tauri webview sets (`lib/window-chrome.ts`), so Linux, Windows and a browser keep the opaque page.
The window drags from the empty strip above the sidebar and the page header, never from a control or the title.

**A button does not light up under the pointer.**
A native button shows a press, not a hover, so desktop chrome uses `active:bg-*` where it used `hover:bg-*`.
A hover background is kept only on a row that is a list item picked by pointing: the autocomplete popup's rows, the palette's create row, and a backlink's body, which a click opens for editing.
Nothing a hover changes may change a row's height.

**Selected is the theme accent.**
The open page in the sidebar, the highlighted row of a list, the day being viewed and, on desktop, a toggle that is on all paint with `--color-selected` / `--color-selected-fg`.
Mobile's `IosToggle` is the exception, because an iOS switch is the system's own shape and paints `accent`.
They are aliases of the theme's `accent` / `accent_fg` and resolve to nothing else.
The system `AccentColor` is refused on purpose: WKWebView knows it and WebView2 and WebKitGTK may not, so one name would paint two colours across platforms and the theme would stop deciding what selected looks like (invariant 13).
A list row takes a 20% wash of it and keeps its text colours.
A single cell, like a calendar day or a toggle, takes the solid fill and the paired text colour.

**A tooltip names an icon, nothing else.**
`title=` becomes a native AppKit tooltip on the desktop, so it stays only on a control with no words of its own, spelled as the action and its chord: "Add a property (Cmd/Ctrl+Shift+P)".
A control never explains how to click it, a link never repeats its URL on hover, and an `aria-hidden` mark carries no tooltip at all.
`tooltip.test.ts` beside the baseline refuses `title="Click to …"`, `title={…href}` and a title on an `aria-hidden` element.

**A link is coloured, and underlined only under the pointer.**
A `[[ref]]`, a `#tag` and a URL in block text are drawn in their link colour with no underline at rest, and the underline appears on hover, the way a native text view draws a link.
Tailwind's `hover:` only applies where the device can hover, so on a phone the colour alone carries it, which is the same rule and not a second one.

**An empty block is an empty line.**
No grey "Click to add text…": a placeholder in every empty row reads as a form field.
The property `+` on a block row appears only on the selected or focused row, anchored at the end of its first line, so it never takes a line of its own and nothing moves when it shows.

**Right-click menus are the OS's.**
The desktop opens every context menu through `lib/native-menu.ts`, and `lib/context-menu-guard.ts` is the one place allowed to cancel a `contextmenu`.
A text field keeps the webview's own menu, because spelling and Paste are what a field needs.

**Haptics follow the platform's meaning, not a strength scale.**
`selection` is for a value changing under the finger (a picker, a segmented control, a day in the calendar).
`light` / `medium` / `heavy` are impacts, for something landing or snapping into place.
`success` / `warning` report the outcome of an action.
An ordinary button press gets no haptic on iOS, so neither does ours.

**Do** reach for `.outl-selectable` when a piece of chrome holds text the user will paste somewhere else.
**Don't** add `select-none`: chrome already is, and the test refuses the utility.
**Don't** add `cursor-pointer` to a control. The test holds an allowlist of the files that render links, and a new file in it needs that argument.
**Don't** add `hover:bg-*` to a desktop control. `chrome-native.test.ts` lists the rows allowed to keep one, each with its reason.

## Components

The component surface is deliberately unequal across clients, and that inequality is a recorded fact,
not an accident: `outl_shortcuts::support` and `outl_shortcuts::capability_support` are two exhaustive
`match`es, so a new `Action` or `Capability` does not compile until all three clients declare a verdict,
and [`docs/client-parity.md`](docs/client-parity.md) is generated from them.

What each verdict promises the user, how the nudge is worded, and why the wording lives in the catalog
rather than in a client are [`UX.md` → When a client cannot do the thing](UX.md#when-a-client-cannot-do-the-thing).
What follows here is only what those components look like.

### Shared — `@outl/shared` (`crates/outl-frontend-shared/src/`)

Pure, stateless, identical on both GUI clients. Chrome stays in the client.

`MarkdownInline.tsx` is the single owner of inline token painting. It takes a `variant` prop with two
values, `"inline"` (both clients' block text: coloured text, underlined only on hover) and `"pill"` (the default: filled chips
sized for a fingertip, kept for compact read-only contexts; no client renders block text with it). Same tokens, two treatments, one component:

| Token | `inline` | `pill` |
|---|---|---|
| `[[ref]]` | `text-(--color-outl-ref-link-fg) decoration-(--color-outl-ref-link-fg)/60 underline-offset-2 hover:underline`. No underline at rest: the colour says it is a link, and hover draws the underline ([Native feel](#native-feel)) | `rounded-md bg-(--color-outl-accent)/12 px-1.5 py-0.5 text-[15px] font-medium text-(--color-outl-accent) active:opacity-60` |
| `#tag` | same pattern on `--color-outl-tag-link-fg` | `text-(--color-outl-accent) active:opacity-60` |
| `[text](url)` | same pattern on `--color-outl-md-link-fg` | `text-(--color-outl-accent) underline active:opacity-60` |
| `` `code` `` | `rounded bg-(--color-outl-border)/30 px-1 py-0.5 font-mono text-[14px]` | identical |
| `==highlight==` | `<mark class="rounded-[0.2em] bg-(--color-outl-highlight-bg) px-[0.15em] text-(--color-outl-highlight-fg)">` | identical |
| `**bold**` | `font-semibold` — weight only, no colour override | identical |
| `*italic*` | `italic` | identical |
| `~~strike~~` | `line-through opacity-70` | identical |
| `((block-ref))`, resolved | `text-(--color-outl-ref-link-fg)`, the `[[ref]]` colour without the hover underline and without a click handler, since there is nowhere to go | `rounded-md bg-(--color-outl-accent)/12 px-1.5 py-0.5 text-[15px] font-medium text-(--color-outl-accent)`, the ref chip minus `active:opacity-60` for the same reason |
| `((block-ref))`, orphaned | `rounded bg-(--color-outl-border)/30 px-1 font-mono text-[13px] text-(--color-outl-fg-dim)` | identical |
| `!((embed))`, unresolved | `rounded bg-(--color-outl-accent)/12 px-1 font-mono text-[13px] text-(--color-outl-accent)` | identical |

An unresolvable reference drops to **mono** in both variants, which is the one place the monospace role
doubles as a state: a `((uid))` that resolved reads as prose, and one that did not reads as the literal it
has become.

Two more things this table admits. Inline code is tinted by its background only — `code_fg` exists in `Palette`
and in both `@theme` blocks, and `MarkdownInline` does not read it (the TUI does).
And TODO state is **not** painted here: `MarkdownInline` prefixes a bare glyph (`✓ `, `◐ `, `☐ `), while the
hue comes from each client's own `BlockRow` — desktop maps `▣` / `▨` / `▢` to `todo_done_fg` / `todo_open_fg`
and strikes the DONE body with `line-through opacity-60`.

Tailwind only emits these classes because both clients declare
`@source "../../outl-frontend-shared/src/**/*.{ts,tsx}"` in `styles.css`. Without that glob the scanner never
reads the shared component and silently drops every one of its utilities.

Also shared: `ParseWarningsBanner` / `PageAheadOfLogBanner` (invariant 8's refusal must reach the user —
a client that swallows it into a log line ships a page that silently stopped syncing), `PairingQR`,
`PeerList`, `SyncProgressView`, the namespace rows (`NestedPages`, `NamespaceMentions`), the trust surfaces
(`DeviceActivityList`, `MergedEditsList`, `DiffText`, `ExportCard`), `PluginSettings`, the line-icon set, and
the toolbar action catalog with its most-frequently-used ordering.

Eight of those directories ship their own `styles.css` (`diagram`, `highlight`, `native`, `peers`, `plugins`, `polish`, `trust`,
`warnings`) because a shared component cannot rely on a client's stylesheet existing. `polish` is the one
that carries cross-client **design** rather than one component's chrome: the motion curve, the reading
rhythm (`--outl-read-leading: 1.6`, `--outl-read-measure: 68ch`), the block leading, the focus-mode
treatment, and the first-run tips card. Treat a `--outl-*` name there the way you treat a `--color-outl-*`
name: one owner, one meaning, both clients.

#### Transclusion — one rail, not a glyph per row

`EmbeddedSubtree.tsx` draws what `!((blk-XXXXXX))` and `![[page]]` pull in. The region carries a single
continuous `border-l-[3px] border-(--color-outl-accent)/25` with `pl-[10px]`, drawn **only by the
outermost call**; rows inside step at the standard 22px and open with a `·` in `fg_dimmer`.

It replaced a `↳` on every row. That glyph is the TUI's answer and the right one there — a terminal has
no hairline to draw — but in a webview it repeated "this row is nested", which the indentation already
says, while nothing carried the fact a reader cannot infer: that the rows came from another page. One
rail says that once, for the region it is true of.

**The 25 % is the whole reason it reads as a region and not as a cursor.** The selected block's rail is
solid `accent` at 3px (see "The two odd numbers"), and the hue is shared on purpose — both mean "outl is
marking this". What tells them apart is weight and length: a cursor is one row and solid, a transclusion
is many rows and faint. A solid rail here makes a page with an embed look permanently selected.

No fill, no card, no shadow. `bg_elev` is the only elevation colour in the product and it belongs to
things that float; an embed sits *in* the page, so it gets a margin and a line.

The title above the rail is weight plus `ref_link_fg`, with **no marker glyph**. An icon was tried: an
`<svg>` is an atomic inline box whose height enters the line box, and that line swaps content a round
trip after first paint, inside a block the user may be typing in. `PageEmbed.test.tsx` refuses any such
box there.

### Desktop (`crates/outl-desktop/src/components/`)

Three-pane chrome, mouse + keyboard. `AppShell` (the grid), `Sidebar` (page list + month calendar),
`OutlineView` (the outline itself) under `PageHeader` (eyebrow, zoom path, the `<h1>` title via `PageTitle`, the attach, history and graph buttons), `PageProperties` (the page property band, which scrolls with the outline), `BlockRow` / `BlockBody` / `BlockEditor`
(gutter, fold chevron, indent guides, autocomplete via `SuggestPopups`, property editor, code fences via
`CodeFenceView`), `PageSections` (namespace rows), `InlineBacklinks` under `BacklinksHeader` (the section's fold header, count, `BacklinkFilterChips`, the filter button with its `BacklinkFilterPopover`, and the order toggle), `PropertyEditor`, `BatchToolbar`,
`FindBar` (find in page: the `BatchToolbar` shell at the same spot, the two never on screen together; both are `FloatingBar`, so the shell is written once).

**Section fold header.**
Backlinks, Nested pages and Mentions each start with `FoldHeader` (`@outl/shared/section-fold`): a `<button>` carrying `▸` / `▾` and `{title} · {count}` in `font-semibold uppercase tracking-wide opacity-60`, `hover:opacity-100`, with `aria-expanded`.
A folded header keeps its count.
Trailing controls sit outside the button, so the toggle is one target.
The mobile Nested pages and Mentions toggles pass `min-h-11` ([Touch Targets](#touch-targets)).

**Backlinks filter.**
The filter button sits in the Backlinks header beside the order toggle and opens `BacklinkFilterPopover` under it, in the same shell as the autocomplete popups (`POPUP_SHELL_CLASS`, `lib/chrome-classes.ts`).
The popover's candidate rows show the label with its count at the right, and the journal glyph where one applies.
Active clauses show as chips in the header.
When the list is filtered the count reads `N of M refs`, and a filter that matches nothing keeps the header and chips and shows one muted line under them.
The phone shows the same chips and count (`FilterChips`, `@outl/shared/backlink-filter`) with a × on each chip, but no popover: it removes a clause and cannot add one.

Floating and full-pane surfaces: `Picker` (the quick switcher), `QuickCapture`, `HelpOverlay`,
`SettingsModal`, `TimelinePanel` (page history), `RemindersPanel`, `TasksPanel` (the open-task
list beside it), `PluginMarketplace`, `PluginEffectLayer`, `WorkspacePicker`, `Onboarding`,
`TrustSection`, and `GraphPanel`, the graph view.
`GraphPanel` is a full-pane `bg_elev` surface (`rounded-lg`, `border`, `shadow-2xl`) holding a filter row of chips, a canvas drawn by `graph/draw.ts` and a list that mirrors it; a node's fill is `graph_page_fg`, `graph_journal_fg` or `graph_tag_fg`, edges are `fg_dimmer`, and the current page's ring is `accent`.
Status and transient: `ErrorToast`, `NoticeToast` (what an operation *did*, never a failure),
`SyncPanel` / `SyncIndicator`, `ChromeToggleBar`.

**There is no status bar.**
`StatusBar.tsx` exists and has never been mounted — not dropped from the shell, never in it — so its vim-mode badge, its hint strip and its own copy of the error row are not on screen.
The chords are `<HelpOverlay />`'s (`?`) and the error row is `ErrorToast`'s, which is why mounting it now would be a second owner of a surface that already has one.
Its only caller is `lib/shortcuts.mode.test.tsx`, which renders it as the sole probe for `detectMode`.

`SettingsModal` is a two-pane preferences window, not a dialog card.
It is 880 by 620, bounded by the viewport (the width exception is recorded under the dialog widths in [Responsive](#responsive-behavior)), and splits into a 260px sidebar (`settings/SettingsNav.tsx`) and a pane.
The sidebar opens with a caps `SETTINGS` label in `chrome-tertiary` and lists Appearance, Editor, Journal & Calendar, Reminders, Workspace, Sync and Privacy, then a hairline and a Plugins row that hands off to the plugin screen, then Close with its `Esc` hint.
The current section is `bg-selected/20` with `aria-current="page"`, and the Sync row carries an `N online` pill that is **hidden at zero** and while the count is unknown.
Each pane opens with its section title and a one-line subtitle (`settings/sections.ts`, the single list), then `SettingsCard`s of `SettingsRow`s: label and hint left, control right.
The controls are `Toggle`, `Segmented` (Auto / Monday / Sunday for the week start), text fields and, for the journal title format, preset chips that show the chosen preset in `selected` beside a live preview.
The footer is fixed: the `config.toml` path in mono on the left, **Cancel** and **Save changes** on the right, the latter an `accent` button.
Every control lives in `settings/controls.tsx`, so a pane never spells its own toggle.

`SettingsModal` owns the entire `[theme]` triple — mode selector plus a picker per side — and each change
reinstalls the draft pair through `installTheme`, so the preview is the real thing rather than an approximation.
Cancel reinstalls the configuration captured when the modal opened.

### Mobile (`crates/outl-mobile/src/components/`)

Single pane, touch. `Journal` is the primary surface — journal-first is the product — with `JournalChrome`,
`JournalHeader`, `WeekStrip` (the seven-day scrubber under the title), `JournalZoomBar`, `JournalEmpty`,
`BottomBar` (an accent capsule for the primary action), and `PageSections` for namespace rows.
A row is `BlockRow` wrapping `SwipeRow` around `BlockBody`, which owns the glyphs (`BlockMarkers`) and the
edit textarea (`BlockTextarea`); `BlockContextMenu`, `PullToRefresh` and `SkeletonOutline` sit around them.

Keyboard-adjacent: `KeyboardToolbar`, `KeyboardAccessory`, `SuggesterStrip`, `SelectionToolbar`.
Bottom sheets, each reserving the safe-area inset: `CaptureSheet`, `TasksSheet`, `PageSwitcher`,
`HistorySheet`, `DevicesSheet`, `RemindersSheet`, `PropertiesSheet`, `TemplateSheet`, `PluginSheet`, and
`SettingsSheet`, which is no longer a bottom sheet but the full-screen page described under the sheet shapes: the only surface holding preferences rather than workspace content, which is why it has navigation rows (`Devices & Sync` handing off to `DevicesSheet`, and pushed subpages).
Its parts live in `components/settings/`, and `ios-list.tsx` is the one owner of the iOS Settings primitives: `InsetGroup` (an inset grouped list with an optional caps header), `GroupHeader` (that caps header alone, over content that is not a card), `GroupFooter` (a short `caption1` explanation under a group), `NavRow` (label, current value and a chevron), `ActionRow` (accent text, or destructive red when it throws something away, no chevron), `CheckRow` (a picker choice with a check), `SegmentedControl` (a few short choices as `aria-pressed` buttons), `IosToggle` and `SwitchRow` (the 51 by 31 switch and the row that owns its `role="switch"`), `DoneButton` (top right, accent, semibold) and `SubpageHeader` (a back chevron, a centred title and Done).
The page title is `text-large-title`, the groups are Sync & Workspace, Journal & Editor and Privacy & Help, and rows are 44px minimum with a label left and a value or switch right.
Background Sync (`BackgroundSyncSection`, whose row shows the last run), Journal Title (`JournalTitlePage`), Diagrams (`DiagramsPage`) and Keyboard Toolbar (`ToolbarSettingsPage`, with `ToolbarPreview`, `ToolbarItemRow` and `ToolbarCommandPicker`) are subpages.
Plus `Calendar`, `Onboarding`, `ConfirmDialog` / `JournalDeleteDialogs`, `Toast`, `SyncDot`,
`BacklinksSection`, `PluginFence` / `PluginViewOverlay`.

The `Journal.*.ts` siblings beside `Journal.tsx` are extracted behaviour, not components — what they do
belongs to [`UX.md`](UX.md), and nothing in them paints.

### Buttons, inputs, navigation, chips

These four groups are the ones a design file normally documents.
outl has the equivalents, but no shared component behind any of them.

**Buttons.**
There is no `Button` component in the desktop, the mobile app or `@outl/shared`: no exported `Button`, `Input`, `Chip` or `Field` exists, and every button spells its classes inline.
The patterns that repeat are these.

- Desktop dialog button: `rounded-md px-3 py-1.5 text-chrome font-medium`, filled with `accent` / `accent_fg` (primary) or `destructive` / `destructive_fg` (a delete), plus a text-only cancel in `fg_dim` (`ConfirmDialog.tsx:97-110`).
- Desktop floating-bar button: `rounded-md px-2 py-1 text-chrome`, pressed with a 12% accent wash, with a `danger` variant in `destructive` text (`FloatingBar.tsx:59-61`).
- Desktop chrome capsule button: `h-8 w-8 rounded-full`, accent text at rest and `bg-selected` when on (`ChromeToggleBar.tsx:117-120`).
- Mobile text button: accent text with `active:opacity-60`, as in the header chevrons and the calendar navigation.
- Mobile primary action: the 44px accent circle in `BottomBar.tsx` (`h-11 w-11`, `accent` / `accent_fg`).
- Mobile confirm: text only, in `destructive`, with a `border-r` between the two halves (`ConfirmDialog.tsx:67-77`); there is no filled confirm button and no non-destructive confirm.
- Shared widgets that carry their own CSS class (`.outl-plugin-settings__btn`, `.outl-export-btn`, `.outl-peer-list__remove`) are the only buttons with `:hover` and `:focus-visible` rules written in a stylesheet.

**Inputs and forms.**
There is no `Input` component either.
The fields are the quick switcher's input (`Picker.tsx:234`, 15px, `bg-transparent`), the find bar's (`FindBar.tsx:195`), the graph filter (`GraphPanel.tsx:301`), the settings and sync fields, mobile's `DeviceNameRow` and the search field of the page switcher sheet (`rounded-xl bg-(--color-outl-bg-elev) px-3 py-2`, `PageSwitcher.tsx:419`).
Their focus treatment differs field by field, and that is recorded in [Known Gaps](#known-gaps) rather than papered over here.
A form row on mobile is a `min-h-[44px]` row with a 104px label column (`PropertyFieldList.tsx:73-79`).

**Navigation.**
Desktop: `Sidebar` (a page list with a section label in 10px caps, and a month calendar) and `ChromeToggleBar` (a capsule fixed at the top right, `bg-(--color-outl-bg-elev)/80 shadow-lg backdrop-blur-xl`, `ChromeToggleBar.tsx:219`).
Mobile: `BottomBar` (`<nav aria-label="Main">`, `rounded-[22px]`, tabs `min-h-12`, the active tab `aria-current="page"` in accent and the others in `fg_dim`) and the `PageSwitcher` sheet.
Terminal: the sidebar column, 24 columns wide and toggled with `\` (`view/sidebar.rs:22`).

**Chips and badges.**
- Reference and tag chips are the `pill` variant of `MarkdownInline` (`rounded-md`, accent at 12%, 15px, weight 500), used for compact read-only contexts and not for block text.
- Property chips: `rounded bg-(--color-outl-fg)/8 px-1.5 py-0.5 text-xs opacity-70 hover:opacity-100` on a block (`BlockBody.tsx:179`), with `text-chrome-secondary` in the page property band (`PageProperties.tsx:38`).
- Filter chips: `rounded-full px-2.5 py-0.5`, owned by `filterChipClass` in `@outl/shared/backlink-filter` (the desktop re-exports it from `lib/chrome-classes.ts`) and used by the graph panel and the backlinks filter, on both clients.
  `on` is solid `--color-outl-accent` with `--color-outl-accent-fg` (the desktop-only `bg-selected` alias resolves to the same tokens, but the phone does not declare it), and `off` is `opacity-70` rising to full on hover.
  The backlinks filter's include chip is `on`.
  Its exclude chip is `exclude`: neutral, with a `border` in `--color-outl-border` and a leading "not " in the text, so polarity does not ride on colour alone.
  **`destructive` is not used for an exclude.** That role means "cannot be undone", and an exclude is undone with one ×, and on the phone the removal comes with an Undo toast.
- Sync state pills and dots are CSS in `@outl/shared/peers/styles.css`, with raw `rgb()` values listed in [the live exceptions](#the-live-exceptions-named).
- The terminal's mode badges (`status_normal`, `status_insert`, `status_visual`) are the only true badges, and the desktop does not mount them (see Accessibility).

### States

Only states the code paints are listed.
Paths are relative to `crates/outl-desktop/src/components/` (desktop), `crates/outl-mobile/src/components/` (mobile) or `crates/outl-frontend-shared/src/` (shared) unless a directory is given.
Alpha washes are here because the front matter cannot write them.

| Component | State | Rule | File |
|---|---|---|---|
| Desktop block row | hover | `hover:bg-(--color-outl-bg-elev)/30` | `BlockRow.tsx:169` |
| | selected | `bg-(--color-outl-accent)/[0.06]`, the 3px rail, `data-selected` | `BlockRow.tsx:168,182` |
| | visual range | `bg-(--color-outl-accent)/[0.18]`, wins over selected, `data-visual` | `BlockRow.tsx:166` |
| | editing | no paint of its own, `data-editing` only reveals the fold chevron | `BlockRow.tsx:174` |
| | file drag over | `ring-2 ring-inset ring-(--color-outl-accent)` | `BlockRow.tsx:163` |
| | pending cut | `opacity-50` | `BlockRow.tsx:161` |
| | landed | accent at `/[0.14]` overlay, 400ms fade, static under reduced motion | `BlockRow.tsx:191` |
| | DONE body | `line-through opacity-60` | `BlockRow.tsx:94` |
| Fold chevron | rest, revealed | `.outl-row-chrome`: opacity 0, then 1 on hover, `:focus-within`, selected, visual and editing | `styles.css:182-193` |
| Desktop button, link, `[role=button]`, `[tabindex]` | focus-visible | `outline: 2px solid var(--color-outl-accent)`, offset 2px; inputs and textareas are not in the selector | `styles.css:214-217` |
| Section fold header (`FoldHeader`) | rest, hover | `opacity-60`, then `opacity-100`; `aria-expanded` follows the fold | `@outl/shared/section-fold/FoldHeader.tsx` |
| Backlinks filter chip | include, exclude | `on` = `bg-(--color-outl-accent) text-(--color-outl-accent-fg)`; exclude = `border` in `--color-outl-border` plus "not ", never `destructive` | `@outl/shared/backlink-filter` (`filterChipClass`) |
| Backlinks filter button | closed, open | `aria-expanded` follows the popover, `aria-haspopup="dialog"` | `BacklinksHeader.tsx` |
| Sidebar row | rest, hover | text `fg_dim`, then `fg` | `Sidebar.tsx:275` |
| | open page | `bg-selected/20`, `aria-current="page"`, text `fg` | `Sidebar.tsx:276` |
| | row actions | `opacity-0`, revealed on `group-hover` and `focus-within`; delete turns `destructive` on hover | `Sidebar.tsx:292,330` |
| Sidebar calendar cell | selected | `bg-selected font-semibold text-selected-fg` | `Sidebar.tsx:445` |
| | today | `font-semibold ring-1 ring-(--color-outl-accent)/50` | `Sidebar.tsx:448` |
| | pressed | `active:bg-(--color-outl-bg-elev)/40` | `Sidebar.tsx:451` |
| Autocomplete popup row | active | `bg-selected/20`, `aria-selected`; hover is `hover:bg-(--color-outl-fg)/5` and moves the active row | `SuggestPopups.tsx:44-55` |
| Quick switcher row | active | `bg-selected/20`, set on mouse move, so hover and active are one state | `Picker.tsx:249-252` |
| | create row | `hover:bg-(--color-outl-fg)/5` | `Picker.tsx:269` |
| Quick switcher and find bar input | focus | `outline-none`, no replacement style | `Picker.tsx:234`, `FindBar.tsx:195` |
| Graph chip | on, off | `bg-selected text-selected-fg` with `aria-pressed`; off is `opacity-70 hover:opacity-100` | `GraphPanel.tsx:214-215` |
| | disabled | `disabled:opacity-30` (the Local chip) | `GraphPanel.tsx:249` |
| Graph filter input | focus | `focus:border-(--color-outl-accent)` | `GraphPanel.tsx:301` |
| Graph list row | selected, pressed | `aria-selected:bg-selected aria-selected:text-selected-fg`; `active:bg-(--color-outl-border)/40` | `GraphPanel.tsx:372-374` |
| Graph canvas | current, selected, pinned node | ring in `accent` 2.5px, `accent` 1.5px, `fg_dim` 1px | `graph/draw.ts:271-273` |
| | hover | the hovered node and its neighbours are lit; their edges are `accent` at 1.5px, the rest `fg_dimmer` at 1px | `graph/draw.ts:169-171` |
| Desktop dialog | cancel, confirm | cancel `active:bg-(--color-outl-fg)/10 hover:text-(--color-outl-fg)`; confirm `hover:opacity-90`; focus starts on Cancel | `ConfirmDialog.tsx:44,97-110` |
| Floating bar button | pressed, danger | `active:bg-(--color-outl-accent)/[0.12]`; danger is `destructive` text with a `/[0.12]` wash | `FloatingBar.tsx:59,61` |
| Chrome toggle | on, off | `bg-selected text-selected-fg`; off is accent text with `active:bg-(--color-outl-border)/40` | `ChromeToggleBar.tsx:117-120` |
| | disabled | `disabled:opacity-50` (the plugin button) | `ChromeToggleBar.tsx:175` |
| Inline link (`inline`) | hover | underline appears on hover only; `[[ref]]`, `#tag` and `[text](url)` share it | `MarkdownInline.tsx:312,446,479` |
| Chip (`pill`) | pressed | `active:opacity-60` | `MarkdownInline.tsx:432,465` |
| Property chip | hover | `opacity-70`, then `hover:opacity-100` | `BlockBody.tsx:179`, `PageProperties.tsx:38` |
| Mobile `.outl-press` | pressed | `scale(0.96)` and `opacity: 0.7`; under reduced motion only the opacity remains. Used by `BottomBar` alone | `crates/outl-mobile/src/styles.css:147-173` |
| Mobile rows and text buttons | pressed | no `hover:` anywhere; `active:opacity-50` to `-70`, `active:bg-(--color-outl-border)/20` to `/40` | `settings/ios-list.tsx:26`, `Calendar.tsx:176`, `JournalChrome.tsx:137` |
| Bottom bar tab | current | `aria-current="page"` with accent text, others `fg_dim` | `BottomBar.tsx:44-50` |
| Toggle (`IosToggle`) | on, off | track `accent` with the knob at 22px; track `border` with the knob at 2px | `settings/ios-list.tsx:186-203` |
| Desktop toggle (`Toggle`) | on, off | track `--color-selected` with a `selected_fg` knob at 18px; track `fg/20` with an `fg/70` knob at 2px, so on desktop a toggle that is on paints the selection colour (`role="switch"`), while mobile's `IosToggle` keeps `accent`, iOS's own switch | `settings/controls.tsx:69-100` |
| Desktop segmented control (`Segmented`) | selected | `bg-(--color-selected)/25` on the chosen segment | `settings/controls.tsx:103-133` |
| Week strip day | selected, today | selected is `accent` fill with `accent_fg` text; today is an accent number with no ring | `WeekStrip.tsx:85-116` |
| Mobile calendar day | selected, today | `accent` fill, `accent_fg`, `font-semibold`; today is accent text plus a dot | `Calendar.tsx:235-262` |
| Toast | error, success | `destructive/95` with `destructive_fg`; `accent/95` with `accent_fg`. There is no info tone | `Toast.tsx:14,119-122` |
| Swipe row | revealed | a `destructive` panel with `destructive_fg` text under the row | `SwipeRow.tsx:103-114` |
| Mobile confirm | pressed | `active:bg-(--color-outl-border)/20` | `ConfirmDialog.tsx:67,77` |

What the code does not paint, said plainly:

- **No error state on a field.** `aria-invalid` appears nowhere, and no input takes a `destructive` border.
  The only destructive wash on a surface that reports a failure is the marketplace's error row (`PluginMarketplace.tsx:122`).
- **No consistent disabled opacity.** `disabled:opacity-30` (graph Local chip, `RemindSheet.tsx:326`), `-40` (mobile `CaptureSheet`, `PropertiesSheet`, `RemindersSheet`), `-50` (most desktop buttons and mobile rows) and a CSS `0.6` (`.outl-export-btn:disabled`, `trust/styles.css:58`) all mean disabled.
- **No block drag state.** A block has no dragging paint; mouse range selection writes the visual range instead.
- **No desktop `disabled` on the dialog buttons and no mobile focus ring.** Mobile has no global `:focus-visible` rule, and the one `focus:border` is `DeviceNameRow.tsx:79`.
- **Hover is narrow on purpose.** Desktop allows a background on hover only for the rows `chrome-native.test.ts` lists (`HOVER_EXCEPTIONS`); mobile has no `hover:` at all.

### Component tokens in the front matter

Each `components` entry names a token set that real code paints.
Where the code uses an alpha, the front matter keeps the token and this table keeps the alpha.

| Entry | Painted by | File |
|---|---|---|
| `canvas` | `html`, `body` and `#root` paint `bg` and `fg` | `crates/outl-desktop/src/styles.css:140-166`, `crates/outl-mobile/src/styles.css:316-322`, `App.tsx:107` |
| `block-row`, `block-row-selected-rail`, `indent-guide`, `bullet-selected` | the outline row, documented under Layout. `indent-guide` is `border` at 20% (desktop) and 35% (mobile). `bullet-selected` is terminal-only, kept under its old name (`crates/outl-tui/src/view/outline.rs:150`, `view/backlinks.rs:310`) | `BlockRow.tsx` |
| `ref-link`, `tag-link`, `md-link` | the `inline` variant, text only | `MarkdownInline.tsx:446,479,312` |
| `ref-chip` | the `pill` variant. Its background is `accent` at 12%, which the front matter cannot write, so the entry has no `backgroundColor` | `MarkdownInline.tsx:432` |
| `code-inline` | `rounded bg-(--color-outl-border)/30 px-1 py-0.5 font-mono text-[14px]`; the entry shows the token, the code uses 30% of it | `MarkdownInline.tsx` |
| `todo-marker-open`, `todo-marker-done` | the desktop bullet glyph, and the mobile checkbox border and fill | `BlockRow.tsx:79-90`, `BlockMarkers.tsx:111-123` |
| `floating-bar`, `floating-bar-button`, `floating-bar-button-danger` | the shell shared by find and batch actions | `FloatingBar.tsx:22,59,61` |
| `modal-card` | the shell of every desktop dialog, `mt-24 w-[520px] max-w-[90vw]` | `ModalCard.tsx:72` |
| `command-palette`, `palette-input` | the quick switcher | `Picker.tsx:224,234` |
| `button-primary`, `button-destructive`, `button-cancel`, `button-cancel-hover` | the desktop dialog buttons; the confirm takes `destructive` or `accent` by tone | `ConfirmDialog.tsx:97-110` |
| `confirm-dialog-mobile` | `w-full max-w-[280px] rounded-2xl bg-(--color-outl-bg-elev)/95`, with `destructive` confirm text | `ConfirmDialog.tsx:48-77` (mobile) |
| `sidebar-row`, `sidebar-row-hover`, `sidebar-section-label` | the page list; the row is `px-3 py-[3px] pl-4` | `Sidebar.tsx:275,342` |
| `calendar-day-selected` | the solid selected cell, through the `--color-selected` alias. Mobile's day is `rounded-full` | `Sidebar.tsx:445`, `Calendar.tsx:238` (mobile) |
| `graph-panel`, `graph-chip-selected` | the graph view shell and its on chip | `GraphPanel.tsx:227,214` |
| `graph-node-page`, `graph-node-journal`, `graph-node-tag` | the list dot, `h-2 w-2` (8px). The canvas node radius is `3 + 1.6 * sqrt(degree)` world units and takes the same three colours | `GraphPanel.tsx:82-84,385`, `graph/draw.ts:77-79,203` |
| `sync-dot-online`, `sync-dot-offline` | the sync dot, `h-2.5 w-2.5` (10px): online `accent_alt`, offline `warn` | `peers/status.ts:112-117`, `peers/SyncDot.tsx:38` |
| `device-share-segment` | the second of three colours in the Devices share bar | `devices/devices-model.ts:176-180` (mobile) |
| `help-title` | the section titles of the help overlay | `HelpOverlay.tsx:89` |
| `bottom-bar` | the mobile tab capsule, `rounded-[22px]`, `bg-(--color-outl-bg-elev)/90` | `BottomBar.tsx:60` (mobile) |
| `error-toast`, `popover`, `sheet`, `highlight-mark`, `status-badge-*` | as described under Elevation, Shapes and Colors | |
| `tui-*` | the terminal only, built in `crates/outl-tui/src/theme.rs`. Cursor: `view/edit_line.rs:85-87`. List selection: `view/sidebar.rs:192,252`. Heading: `view/backlinks.rs:182,212`. Hint: `icons.rs:104`, `view/outline.rs:109,392`. Dim, property, bold, italic, strike, inline code, DONE body: `view/find.rs:22`, `view/outline.rs:55-56`, `view/inline.rs:132,197-208` | `crates/outl-tui/src/` |

`tui-bold` is also read by the diagram stylesheet, which maps `bold_fg` to a chart series colour (`@outl/shared/diagram/styles.css:22`).

## Do's and Don'ts

**Do** add the field to `Palette` and give all eleven presets a value.
**Don't** write a hex literal into a client stylesheet — that is a second definition of a colour.

The one exception is a client's `@theme` boot block, which exists so the first painted frame is branded
before the palette arrives over the wire. Both clients declare the same 22 boot tokens, byte-identical:
the same twenty-two names, the same twenty-two hexes, in the same order
(`awk '/^@theme *\{/{b=1;next} b&&/^\}/{b=0} b&&/^ *--color-outl-[a-z-]+:/'` over each `styles.css`).
Every name in it must reverse-map to a real `Palette` field; `the_theme_tokens_match_the_palette` enforces it.

**Do** derive translucency from a token with `color-mix()` or a Tailwind opacity suffix.
**Don't** put an rgba in `Palette`. The terminal reads that struct and has no answer for an alpha.

**Do** let one token mean one fact everywhere it appears.
**Don't** let a client-local prefix acquire a second meaning — that is the `ios` / `iosd` bug, and the OS
appearance setting is what ended up casting the deciding vote.

**Do** name a field for the surface it paints (`ref_link_fg`).
**Don't** invent compound names (`inner_bold_in_quote`). If two surfaces genuinely share a style, share the field.

**Do** honour `prefers-reduced-motion` — mobile kills every keyframe animation under it and keeps only the
press feedback, so a tap still confirms itself.
**Don't** reintroduce a `dark:` variant to express a colour. The OS selects *which preset*; it never
selects *which token name*.

**Do** count the elements a selector reaches before leaving a rule outside an `@layer`.
**Don't** put a property an element selector would hand to every button in the app there — a layered rule
loses to an unlayered one regardless of specificity, and the utility it beats fails by painting nothing.

Behavioural do's and don'ts — declaring which clients lack a capability, never shipping a chord with no
handler, where a refusal has to land — are [`UX.md` → Do's and don'ts](UX.md#dos-and-donts).

### The live exceptions, named

The rule above is the design. These are the places the shipped code does not yet meet it. They are listed
so nobody has to rediscover them, and so nobody cites one as precedent.

| Where | What | Standing |
|---|---|---|
| `@outl/shared/highlight/styles.css` | 11 hex literals plus 2 raw `rgba()` — a complete single-theme syntax palette | **Deliberate.** Code blocks read against the brand-dark canvas on every preset; the file says so. A syntax theme is its own vocabulary, not a `Palette` role. |
| `@outl/shared/peers/styles.css` | `#fff` on the pairing QR | **Deliberate.** The quiet zone must stay white or the code stops scanning. |
| mobile `styles.css` `.scan-*`, both `index.html` files | `#fff`, `#000`, raw `rgba()`, `#0c0814` / `#ffffff`, plus `theme-color` metas | **Deliberate.** The scan overlay sits on a live camera feed, not a themed surface; `index.html` values are the pre-JS boot frame, and the desktop's are `var()` *fallbacks* rather than overrides. |
| mobile `styles.css` `button, input, textarea` | `font-family` / `font-size: inherit`, unlayered | **Deliberate, with a cost.** They defeat `text-[16px]` on a button the same way the deleted `color: inherit` defeated every text colour. Changing them is a typography decision across the whole app; see the case above before "fixing" them. |
| `@outl/shared/trust/styles.css` | 6 hex literals, all as `var()` fallbacks (`var(--color-outl-accent, #3b82f6)`, `var(--color-outl-destructive, #c0392b)`) | Same shape as `index.html`, so the same standing; the fallback never wins while a client is themed. Worth noting the hexes are off-brand (Tailwind blue-500, a flat-UI red), so a surface that *did* fall through would not look like outl. |
| `@outl/shared/trust/styles.css` `.outl-merge-undo` | was `var(--outl-border, #ccc)`, now `var(--color-outl-border)` (line 84) | **Fixed, kept as a record of the gap.** `--outl-border` was defined nowhere, so the Undo button drew a `#ccc` border on every preset. It escaped both token guards because they only reverse-map `--color-outl-*`, and `--outl-border` was missing the `color-` segment; that blind spot is still there. |
| mobile `bg-white` | the two toggle knobs (`IosToggle` in `settings/ios-list.tsx:197`, `RemindersSheet.tsx:238`), the QR card in `DevicesSheet`, the `Toast` action button's `bg-white/20` | The QR card is the same quiet-zone rule as above. The knobs and the toast overlay are a named colour standing in for a role — `accent_fg` is what a knob on an accent track wants, and the toast already paints `destructive_fg` next to its white button. |
| `ErrorToast.tsx` | uses `--color-outl-status-message-fg`, absent from both `@theme` blocks | The utility resolves; only the first painted frame is unstyled. Same shape as the `ref-link` incident above. |
| `@outl/shared/plugins/styles.css` | 13 lines of raw `rgb()`: red, slate and green status washes, blue (`rgb(59 130 246 / …)`) hover and focus, black hairlines | **Not deliberate, not yet moved.** A plugin's settings panel paints its error box, badges and button hover in the same fixed hues on every preset, where `destructive` and `accent` are the roles they stand in for. |
| `@outl/shared/peers/styles.css` | 21 lines of raw `rgb()` besides the QR's `#fff`: the slate, green and red status dots, the teal, green, red and amber sync-state pills, red remove hover, black hairlines | **Not deliberate, not yet moved.** The peer list's online and offline dots are green and red, where `status.ts` paints the same two states `accent_alt` and `warn`, so one fact has two colours. |
| `@outl/shared/warnings/styles.css` | 16 lines of raw `rgb()` (amber and red banners, black and white washes) and **three `@media (prefers-color-scheme: dark)` blocks** | **The one place the OS still votes.** The parse-warning and ahead-of-log banners pick light or dark from the OS appearance, not from the preset, which is the `ios` / `iosd` mechanism the case above describes. It is the banner invariant 8 depends on reaching the user, so a dark preset on a light OS shows its light amber tint. |

## Responsive Behavior

outl has no breakpoint system.
A search of the desktop, mobile and shared `.ts`, `.tsx`, `.css` and `.html` finds no `sm:` / `md:` / `lg:` / `xl:` / `2xl:` prefix, no `min-*:` or `max-*:` variant, no `@container` and no width or height `@media`.
The only `@media` rules test `prefers-reduced-motion` (`crates/outl-desktop/src/styles.css:199`, `crates/outl-mobile/src/styles.css:161`, `@outl/shared/polish/styles.css:265`, `@outl/shared/trust/styles.css:40`) and `prefers-color-scheme` (`@outl/shared/warnings/styles.css`, a [live exception](#the-live-exceptions-named)).
The three `matchMedia` calls ask the same two questions: colour scheme (`SettingsModal.tsx:94`, `@outl/shared/theme/install.ts:58`) and reduced motion (`graph/GraphCanvas.tsx:79`).
Nothing asks for a width or an orientation.

What exists instead is fluid sizing, and the effective breakpoint is *which client is running*.

### Breakpoints

| Name | Width | What changes | Source |
|---|---|---|---|
| Terminal | the terminal's columns | the sidebar is a fixed `Length(24)` column shown only when toggled with `\`; the body takes `Min(20)`; a toast is `min(50, width - 4)` wide and is not drawn below 12 columns; banners collapse to height 0 when there is nothing to show | `crates/outl-tui/src/view.rs:177-190`, `view/sidebar.rs:22`, `view/toasts.rs:36-39` |
| Desktop | 1280 by 800 on open, minimum 800 by 600, resizable | the sidebar is a grid column of `minmax(0, 220px)` or `0`, toggled and never dragged; the page column is `max-w-3xl` and centred; dialogs keep a fixed width capped by `vw` | `crates/outl-desktop/src-tauri/tauri.conf.json:15-21`, `AppShell.tsx:483-492`, `OutlineView.tsx:552` |
| Mobile | 390 by 844 on open, no minimum declared | one column; panels are bottom sheets bounded by `dvh`; all four orientations on iPhone and iPad (`TARGETED_DEVICE_FAMILY = "1,2"`); Android declares no `screenOrientation` | `crates/outl-mobile/src-tauri/tauri.conf.json:15-17`, `crates/outl-mobile/src-tauri/gen/apple/outl-mobile_iOS/Info.plist:65-70`, `crates/outl-mobile/src-tauri/gen/android/app/src/main/AndroidManifest.xml:18` |

Desktop dialog widths, all with a viewport cap: the shell, quick switcher and quick capture are `w-[520px] max-w-[90vw]`, the plugin marketplace `w-[620px] max-w-[92vw]`, the reminders, trash, tasks and history panels `w-[680px] max-w-[92vw]` and the help overlay `w-[720px] max-w-[92vw]`.
The **settings window is the named exception**: `h-[620px] w-[880px]` bounded by `max-h-[calc(100vh-2rem)]` and `max-w-[calc(100vw-2rem)]` (`SettingsModal.tsx:53`), because it holds a 260px sidebar beside a pane and no longer a single column, and it shrinks inside the 800 by 600 minimum window instead of overflowing it.
At the 800px minimum the widest of the others, 720px, is under its 92vw cap of 736px, so no dialog shrinks.
A toast is `max-w-sm` and onboarding `max-w-md`.
The find bar sits one row below the top-right buttons so that a narrow window never covers them (`docs/desktop-ux.md:351`).
The sidebar width appears only as that `220px` literal and its comment; neither `docs/desktop-ux.md` nor `docs/mobile-ux.md` states it.

The sidebar columns use `minmax(0, …)` on purpose: a bare `1fr` lets a long unbreakable token push the column past the window, and `overflow: hidden` on `body` then clips it.
Scroll ownership and the mobile insets are not repeated here: see [Viewport and scroll ownership](#viewport-and-scroll-ownership) and [Safe areas (mobile only)](#safe-areas-mobile-only).

### Touch Targets

The floor is 44pt, and it is declared one component at a time.
There is no global rule, no spacing token consumed by a lint, and no test that sweeps every control.

- Declared at 44px: the property rows (`PropertyFieldList.tsx:73,120`, `min-h-[44px]`), the checkbox in `BlockMarkers.tsx:106` (the comment above it cites the Apple HIG), the bottom bar's primary action (`BottomBar.tsx:69`, `h-11 w-11`) and its tabs (`min-h-12`, 48px), the image viewer's close button (`ImageViewer.tsx:174`, `h-11 w-11`) and the `min-h-11` rows in the page switcher, trash, capture, reminder and Devices sheets.
- A reference link keeps a 44px hit area without drawing a chip: `.outl-ref::after` is an invisible 44px-tall box centred on the text (`crates/outl-mobile/src/styles.css:365-379`).
- The journal title grows its hit area with `py-1 -my-1` so the header does not get taller (`JournalChrome.tsx:209`).
- The mobile backlinks filter chip × keeps its compact chip size and gets its hit area from an invisible `after:` box (`relative after:absolute after:-inset-y-3 after:-inset-x-2 after:content-['']`, passed as `removeClass` by `BacklinksSection.header.tsx`), the same trick as `.outl-ref::after`.
  The chips sit on their own row under the header, so the extended box overlaps no neighbour, and `BacklinksSection.header.test.tsx` pins the classes.
- The mobile Nested pages and Mentions fold toggles pass `min-h-11` through `FoldHeader`'s `buttonClass` (`PageSections.tsx`), pinned by `PageSections.test.tsx`.
- Not at 44px: the bullet (`h-[30px] w-[26px]`) and the fold chevron (`h-[30px] w-[18px]`) in `BlockMarkers.tsx:40,83`, and the comment at `:58` still says the area is about 36 by 30.
- Pinned by tests: `PropertiesSheet.test.tsx:442-445` (`min-h-[44px]`), `JournalChrome.title-tap.test.tsx:139-149` (`py-1`, `-my-1`), `PageSwitcher.test.tsx:388` and `BacklinksSection.crumb.test.tsx:88-93` (`min-h-11`).
- Global touch CSS: `touch-action: manipulation` on `html` removes double-tap zoom (`crates/outl-mobile/src/styles.css:313`), and the viewport meta locks page zoom (`maximum-scale=1, user-scalable=no`, `crates/outl-mobile/index.html:14-15`) because text follows the system text size instead.
  Pinch lives only in the image viewer.
- The desktop declares no minimum target: its controls are sized for a pointer (a 32px capsule button, `h-8 w-8`).

### Collapsing Strategy

**Desktop.**
Only the sidebar collapses, and only by the user's toggle: the grid column goes from `minmax(0, 220px)` to `0`.
There is no drag handle, no auto-hide at a width and no second collapse.
The page column does not grow past `max-w-3xl` on a wide window; the extra width is margin.

**Mobile.**
One column of content, with every other surface a sheet that is bounded by the screen.
`lib/sheet-bounds.ts` (`keyboardAwareMaxHeight`) caps a sheet at a share of `dvh` plus the keyboard inset, never taller than `100dvh` minus the top safe area and 12px.
`sheets.bounded.test.ts` fails on a sheet that declares no bound, because jsdom has no layout and a landscape phone is where an unbounded sheet loses its handle.
The keyboard is read through `visualViewport` (`lib/viewport.ts`) and `interactive-widget=resizes-content`, where the inset reads 0 and `dvh` already holds the smaller height.
The calendar grid is capped at `max-w-[28rem]` so a landscape phone's width does not drive its height (`Calendar.tsx:221,225`).
There is no `max-w` for an iPad's content column and no landscape layout: a wide screen stretches the single column.

**Terminal.**
The sidebar, the banners and the toasts above are the whole story.
A parse-warning banner is 3 rows and an ahead-of-log banner 4, each 0 when there is nothing to say, and the outline body keeps `Min(5)`.
No code checks for a minimum terminal size.

### Image and Asset Behavior

- Inline images are `my-1 block h-auto max-h-96 max-w-full rounded-lg` with `loading="lazy"` (`MarkdownInline.tsx:349-350,374`).
  Remote images load over http and https only, and a local `assets/` file comes back from the backend as a `data:` URL.
- The mobile image viewer is `max-h-full max-w-full object-contain`, moves with a `translate` and `scale` transform, zooms by pinch, and puts a 44px close button inside the top safe area (`ImageViewer.tsx:167,174-176`).
- The graph canvas scales its backing store by `devicePixelRatio`, falling back to 1 (`graph/GraphCanvas.tsx:225`).
- There is no `srcset`, no `<picture>` and no image lightbox on the desktop.
- The app icon is not a runtime asset: it is generated per platform by `scripts/gen-icons.py`, see [App icon](#app-icon).

## Theming — light, dark, and who resolves it

`[theme]` takes three keys, owned by [`docs/theming.md`](docs/theming.md):

```toml
[theme]
preset = "outl-light"    # the light side
preset_dark = "outl"     # the dark side; falls back to `preset` when absent
mode = "auto"            # light | dark | auto (default)
```

`mode` names **which side of the pair to use**, not a colour.
Backwards compatibility comes from `preset_dark` defaulting to `preset`, not from the `mode` default:
a config carrying only `preset = "dracula"` resolves dracula on both sides, so `auto` alternates between
dracula and dracula — today's behaviour byte for byte.

Both GUI clients call the shared `get_theme_config` command, hold **both** `Palette` objects in memory, and
repaint locally on a `prefers-color-scheme` flip. The in-memory requirement is part of the design, not an
optimisation: a backend round-trip mid-repaint is a visible stall at the exact moment the user is watching.

`applyPaletteToRoot` also flips `color-scheme` from the palette's BT.601 luminance over `bg`, so native
scrollbars and `<select>` popups follow the preset.

**`mode = "auto"` resolves to the dark side on the TUI, always.** A terminal has no API for the OS
appearance setting; probing (OSC 11, `COLORFGBG`) is wrong under tmux and unimplemented in several emulators.
The TUI declares the gap rather than guessing — a permanent behaviour, recorded in `docs/client-parity.md`.

## App icon

The source is the geometry of the outl mark: `MARK_BODY` and `MARK_TIP` on a 91x128 grid in `scripts/gen-icons.py`.
Every master is drawn from it as SVG and rasterised with resvg: `assets/source-icon.png`, `assets/logo.png`,
`assets/app-store-icon-1024.png`, `assets/macos-icon-1024.png` and `assets/icon-mono-1024.png`.
`assets/brand/` exports the same geometry as plain SVG for use outside the repo.
The site keeps the same numbers in `src/lib/brand.js` of outlmd/outl-site.

The platforms do not want the same picture, which is the reason a generator exists rather than a copy.
macOS draws app icons on a 1024 canvas where the tile occupies 824 and the rest is transparent margin, so
every icon in the Dock shares a silhouette and an optical size.
An icon that fills its canvas edge to edge is not bigger by mistake, it is drawn at the size its
neighbours reserve for margin, and outl shipped exactly that until a user said so.
Windows and Linux apply no mask and reserve no margin, where the same padding would make outl *smaller*
than its neighbours, so the margin goes on the `.icns` alone and the `.ico` and loose PNGs stay full
bleed.
iOS and the App Store take an opaque square with no alpha channel at all, because the OS applies its own
mask and an icon that arrives pre-rounded gets rounded twice.

Android takes an adaptive icon: a gradient background layer and the white mark as the foreground layer.
The mark is sized to stay inside the 66dp guaranteed area of the 108dp canvas.
A monochrome layer is added, which Android 13+ tints for themed icons.
The legacy `ic_launcher` and `ic_launcher_round` bitmaps remain for launchers older than Android 8.
All of it, including the XML layers, is written by the generator.

To regenerate, run `uv run --with pillow --with resvg-py scripts/gen-icons.py`, then `python3 scripts/check-icons.py`.

**The generated sets stay inside the client that ships them**, and the duplication is deliberate rather
than unresolved.
The two Tauri sets are byte-identical and `scripts/check-icons.py` fails in CI if they stop being, which
is the guard the drift actually needed: before the generator, both crates carried the same sixteen
filenames from different runs and all sixteen differed byte for byte, with nothing able to notice.
A shared crate was considered and is the wrong scope — `outl-tauri-shared` is the *Tauri* backend, while
these files are consumed by Xcode (`Assets.xcassets`), Gradle (`mipmap-*`), a web manifest
(`outl-mobile/public/`) and the README, none of which can reference a Rust crate's directory.
The masters already live one level broader than that, at the repo root, which is the scope that covers
every consumer.
Two copies of a generated artifact with a check on them is not two sources of truth; the mark's geometry is, and
there is one.

## Platform divergence, and why each one exists

Visual divergence only.
Divergence in *what a client does* — no chords on mobile, no character cursor on the desktop, no automatic
backups on iOS — is [`UX.md` → What each client can do](UX.md#what-each-client-can-do).

| Divergence | Why |
|---|---|
| `ansi` and `ansi-light` bypass the RGB path and build on ANSI named colours (`Color::Reset`, `Color::DarkGray`) | So the user's own terminal palette shows through. That is the point of those two presets, not a gap. |
| GUI clients reference 32 of the 48 colour fields | The other 16 (`hint`, `code_fg`, `italic_fg`, `strike_fg`, `todo_done_body_fg`, `property_key_fg`, `property_value_fg`, `heading_fg`, `dim_fg`, `selected_bullet_bg` / `_fg`, `cursor_block_bg` / `_fg`, `cursor_caret_fg`, `list_selected_bg` / `_fg`) are consumed by the TUI only. The GUI expresses those distinctions with weight (`font-semibold`), style (`italic`), opacity (`line-through opacity-70`) and the native caret. The fields stay in `Palette` because the TUI is a first-class client, not a fallback. Measured as the distinct `--color-outl-*` names in the non-test `.ts` / `.tsx` / `.css` of the three client packages, ignoring the `@theme` boot declarations: `code_fg` appears only as a boot value in the two `@theme` blocks and is painted by nothing, and `bold_fg` left the list because `@outl/shared/diagram/styles.css` maps it to a chart series colour. Six of the 32, the `status_*` pairs, are read only by the unmounted `StatusBar.tsx`. |
| Only the desktop resolves keystrokes through `outl_shortcuts::lookup()` | The TUI still dispatches Normal mode from its own `match` in `input/normal.rs`. Finishing that migration is open work, not a settled decision. |

## Accessibility

- **Reduced motion** is honoured in all three stylesheets that animate, not just mobile's. Mobile sets
  `animation: none` on `.outl-fade-in`, `.outl-sheet-up`, `.outl-slide-in`, `.outl-toast-in` and `.outl-skeleton`, drops the
  press `transform`, and keeps an 80ms opacity transition so a tap still confirms itself. The desktop drops
  the `.outl-row-chrome` fade but keeps the reveal, because the chevron still has to appear. `@outl/shared/polish`
  drops `.outl-unfold`, `.outl-sync-settle` and the tips-card entrance, plus every focus-mode transition.
  The pattern across all three: **the end state is never the thing removed.**
- **A keyboard focus ring exists and is branded**, on the desktop:
  `:where(button, a[href], [role="button"], [role="toolbar"] *, [tabindex]):focus-visible` gets
  `outline: 2px solid var(--color-outl-accent)` with a 2px offset. `:focus-visible` rather than `:focus`,
  so a mouse click never paints it and Tab, the arrow keys and F6 always do.
- **Whether an affordance can be reached at all** — labelling, hidden-but-keyboard-reachable chrome, touch
  targets — is the behavioural half: [`UX.md` → Accessibility is a reach question](UX.md#accessibility-is-a-reach-question).
  269 `aria-*` attributes across the two GUI clients' non-test components today (`rg -o 'aria-[a-z]+'` over their non-test `.tsx`: 96 desktop, 173 mobile).
- **Contrast is a preset-author obligation.** `outl-light` darkens the brand violet from `#a78bfa` to
  `#6d28d9` (violet-700, 7.1:1 on its white canvas) and replaces the lemon `#d6ff47` with `#4d7c0f`
  (lime-700, 4.99:1 on the canvas), dark enough that insert mode's white label clears AA. Most hues in that
  preset carry their measured ratio in a trailing comment, which is the form a preset's contrast argument
  should take: a number next to the hex, not a claim in a doc. Reusing the dark palette's hues on a light
  canvas is the most common preset mistake.
- **Selection is never colour-only.** The selected block gets both an accent rail and a background change.
  In the TUI vim mode is both a hue and the word (`NORMAL` / `INSERT` / `VISUAL`), in `outl-tui`'s `view::chrome`.
  **The desktop has neither**, so the rule is unmet there rather than met colour-only: `StatusBar.tsx` is the
  only thing that would print the word or read `--color-outl-status-{normal,insert,visual}-*`, and no shell
  mounts it, which leaves those six palette fields with no desktop reader at all.
  A gap, not an exception — the mode a keystroke will land in is invisible, and closing it is a layout
  decision about the bottom chrome the top-right capsule replaced. Do not cite it for a colour-only state.
- **Caret and selection are branded**, which is also a legibility choice: `caret-color: var(--color-outl-accent)`
  and `::selection { background: color-mix(in srgb, var(--color-outl-accent) 25%, transparent) }` — the
  default iOS blue caret on a deep-purple canvas is low contrast.

## Adding a token or a preset, end to end

**A new colour role:**

1. Add the field to `Palette` (`crates/outl-theme/src/palette.rs`) with a doc comment saying what the
   surface *is*.
2. Add it to `Palette::fields()`. Three Rust guards walk that list — `every_palette_field_is_hex`,
   `the_theme_tokens_match_the_palette`, `every_token_a_component_uses_has_a_palette_field` — so a field
   left out of it is a field nothing checks. The GUI installer does *not* read it; `applyPaletteToRoot`
   walks `Object.entries(palette)` on the TypeScript side instead.
3. Fill it in all eleven presets, in the `crates/outl-theme/themes/*.toml` files (eight files: `outl` and
   `ansi` are outl's own, the rest are ports). The theme parser refuses a preset with a missing field, so a field
   cannot be left out silently; `every_preset_defines_destructive` is the pattern for forcing it to *mean* something rather than be `""`.
   If the field is a foreground meant to sit on a fill, add the pair to `fill_pairs()` in
   `crates/outl-theme/tests/contrast.rs` — that is the only test that knows which two fields land on top
   of each other, and a field can be a valid hex with a real token and still be unreadable.
4. Map it in `crates/outl-tui/src/theme.rs` if the TUI paints it.
5. GUI clients need **no change** — `applyPaletteToRoot` walks every field. Reference it as
   `bg-(--color-outl-<kebab-name>)`.
6. Add a boot value to both `@theme` blocks only if the token must be right on the very first painted frame.
7. Run `/check`. The Rust half and the TypeScript half are both required: invariants 12 and 13 are enforced
   partly by TS parity tests.

**A new preset:**

1. Write `crates/outl-theme/themes/<family>.toml` with a `[dark]` section, a `[light]` section, or both, and open it with
   a comment citing where the hex values came from. The first side needs every field as `#rrggbb`; the second only its delta.
   The preset names come from the file name and the section (`<family>` and `<family>-light`), never from a `name` key
   (`crates/outl-theme/src/spec.rs`).
2. Add one line to `BUILTIN` in `crates/outl-theme/src/registry.rs`, in picker position. Lookup is case- and
   separator-insensitive (`Solarized Dark`, `solarized_dark`, `SOLARIZED-DARK` all resolve) and is `Registry::by_name`'s job, not a match arm.
3. The TUI needs nothing: `crates/outl-tui/src/theme.rs` derives a `Theme` from any palette through `theme_from_palette`,
   and only the two ANSI presets are hand-built (they use named colours so the terminal's own palette shows through).
4. The CLI, the desktop Settings picker and mobile pick it up automatically — there is no second list.
   There used to be: the TUI kept its own `PRESETS`, so `outl theme list` advertised eight presets while the
   desktop offered nine and told users `outl-light` did not exist while `outl --theme outl-light` resolved it
   anyway. That const was deleted; `outl-tui` now re-exports `outl_theme::preset_names`.
   The docs that list presets (`docs/theming.md`, `docs/config.md`) are the only other places to touch;
   `crates/outl-theme/CLAUDE.md` → "Adding a preset" owns the full sequence.
5. If the preset is meant as one half of a pair, check `Palette::is_light()` agrees —
   `outl doctor` validates that a configured pair has one light side and one dark side.

## Iteration Guide

Rules for whoever edits a surface, human or coding agent.
Each one exists because the opposite shipped once.

1. **Start at `Palette`, not at a stylesheet.**
   A colour is a field in `crates/outl-theme/src/palette.rs` and a value in each `crates/outl-theme/themes/*.toml`; [Adding a token or a preset](#adding-a-token-or-a-preset-end-to-end) is the sequence.
2. **Reference the token by name.**
   In a stylesheet or a class that is `--color-outl-<kebab(field)>`, and in this file's front matter it is `{colors.<name>}`.
   Never type a hex outside a client's `@theme` boot block.
3. **Write translucency over a token.**
   `color-mix(in srgb, var(--color-outl-fg) 10%, transparent)` or an opacity suffix such as `/20`.
   An `rgba()` in a stylesheet is a second colour, and `Palette` carries no alpha because the terminal has no answer for one.
4. **A new fill gets a paired foreground, and the pair goes in `fill_pairs()`.**
   `crates/outl-theme/tests/contrast.rs` is the only test that knows which two fields land on each other.
   Text on an accent fill is `accent_fg`, never `bg`.
5. **A variant is a new front matter entry.**
   Add `-hover`, `-selected` or `-danger` as its own entry only when the state swaps a token; a state made with opacity goes in the [States](#states) table with its file.
6. **Keep the accent scarce and the lemon for signal.**
   `accent` is selection, active state and links; `accent_alt` is code, DONE, insert mode and an online peer.
   A third use of either needs a reason written next to it.
7. **Never use `dark:` or `prefers-color-scheme` to choose a colour.**
   The OS selects which preset; it does not select which token name.
   On the desktop a control does not light up under the pointer either (`active:bg-*`, not `hover:bg-*`).
8. **Change one component at a time, and verify after each.**
   Run `npx @google/design.md lint DESIGN.md` (it passes with no errors and no warnings today) and `/check`, whose Rust and TypeScript halves are both required.
   A capability that only some clients can do gets its verdict in `outl_shortcuts::support` before it gets a button.
9. **When you cite a number, cite the command or the file with it.**
   A count with no method is how this file went stale: the preset, icon and call-site counts all drifted unnoticed.

## Known Gaps

What the code does not define, and what this file could not verify.
The places where the shipped code does not meet its own rules are [the live exceptions, named](#the-live-exceptions-named), and are not repeated here.

**What the front matter cannot say.**
- It has no alpha and no `color-mix`.
  `ref-chip` is `accent` at 12% over whatever is behind it, a selected list row is `selected` at 20%, a find-in-page hit is `accent` at 28%, a hovered block row is `bg_elev` at 30%, and `code-inline` is `border` at 30%.
  The entries carry the token and the alpha lives in the prose, which is why `ref-chip` has no `backgroundColor`.
  Giving it one would make the linter report `accent` on `accent` at 1.00:1, which is not what the code paints.
- `primary` is a design.md alias of `accent` and not a `Palette` field.
- Sixteen of the 48 fields have no GUI reader and exist for the terminal ([Platform divergence](#platform-divergence-and-why-each-one-exists)), so the `tui-*` entries and `bullet-selected` are the terminal's alone.
  Six of the 32 the GUIs do read, the `status_*` pairs, are read only by a `StatusBar` that no shell mounts.
- A mobile size in the front matter is the value at `--outl-type-scale: 1`; the real size follows the system text size.

**Typography and fonts.**
- `DesktopSettings.font_size` (default 15) is stored and editable but no stylesheet reads it, so a desktop block renders at the webview's default size.
- SF Pro is proprietary and ships only on Apple platforms.
  Elsewhere the stack resolves at `system-ui`, whatever the OS defines, so the desktop on Windows and Linux does not look like the front matter's family name.
- `crates/outl-desktop/index.html:30-31` carries a different stack from `--font-sans` (it adds "Segoe UI" and drops "SF Pro Display", "Helvetica Neue", Helvetica and Arial); it paints the boot frame only.
- There is no monospace variable.
  Code uses Tailwind's `font-mono`, and four stylesheets in `@outl/shared` spell their own stack (`diagram`, `highlight`, `peers`, `warnings`).
- The terminal's font is the user's terminal font and is outside this file.

**Responsive and touch.**
- No breakpoints, no width-driven layout, no landscape or iPad layout, and no `max-w` on mobile content ([Responsive Behavior](#responsive-behavior)).
- No minimum terminal size is checked.
- No global 44pt touch floor: it is declared per component, and the bullet and fold chevron in `BlockMarkers.tsx` are 30px tall.
- Mobile declares no minimum window size, and the desktop's sidebar width is documented only by a code comment.
- No `srcset` and no desktop image lightbox.

**Component states** ([States](#states)).
- No error state on a field, no consistent disabled opacity (0.3, 0.4, 0.5 and 0.6 are all in use), and no block drag state.
- Focus is not designed as a system: the desktop has a global ring for buttons and links but none for inputs, the quick switcher and find bar remove their outline, other fields use a border colour that differs per file, and mobile has no focus rule at all.
- There is no `Button` or `Input` component, so every treatment above exists as a copy.

**The desktop status bar.**
`StatusBar.tsx` is not mounted, so the vim mode badge and its six `status_*` fields have no desktop reader ([Accessibility](#accessibility)).

**The site and the brand violet.**
The marketing site, outl.app, lives in the separate outlmd/outl-site repository, and only its brand colours enter this file, through `src/lib/brand.js` ([App icon](#app-icon)).
That repository was not read for this file.
The icon violet `#7c3aed` (`VIOLET` in `scripts/gen-icons.py:129`) is not a `Palette` field and not the accent of either outl preset (`#a78bfa` dark, `#6d28d9` light).
It does appear as a preset *value*: `outl-light` uses it for `accent_soft`, `italic_fg`, `property_value_fg`, `cursor_caret_fg` and `help_title_fg` (`crates/outl-theme/themes/outl.toml:78-113`), recovered from the mobile client's pre-RFC 0022 accent.

**What was not measured.**
Every value here was read from source.
Nothing was measured in a running app, because a webview and a screen are not available where this file was revised; contrast ratios other than the ones the Rust tests and comments quote are not recomputed.

### Journal stream day heading

A stream day is a page, not a label.
On the desktop each day carries its own inline `PageHeader` (same title size, weight and date line as the single journal page; `placement` `first` / `next` only changes the top room), and an unfocused day's is `readOnly`.
Mobile draws no heading in the stream: a title and date line per day cost a sixth of a phone screen, and `JournalHeader` already names a day.
There the header (and the week strip under it) names the day whose section covers the top of the scroller (`streamReading`), so the chrome is the heading; a day is its rows, a hairline and an `aria-label`.
The separator between days uses a palette token in both `StreamDay` components, never a client-local colour (invariant 13).

On the desktop, the heading of the day being read is pinned to the top of the scroller, and the next (older) day's heading pushes it off.
The pinned unit is the meta line and the title, nothing else: the property band and the "+ prop" affordance stay in the flow.
It is `.outl-stream-pin` (`polish/styles.css`): `position: sticky; top: 0` inside its own day section, background `--color-outl-bg` so rows never show through, `z-index: 15` (over rows, gutters and the property affordance at 10, under the chrome toggle bar at 20, popovers at 30, and modals and the error toast at 50).
It takes no space of its own, so no row moves; the desktop unit carries the capsule clearance (`pt-11`) that the header's top padding used to, and the day's section carries the rest, so the flow height is unchanged.

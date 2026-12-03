/**
 * The id, label, section and glyph of every row a context menu offers,
 * on every client.
 *
 * Mobile draws these in its long-press menu, the desktop in a native OS
 * menu, and each client wires its own `onSelect`. What they cannot do is
 * spell one action two ways: "Copy block ref" on the phone and "Copy
 * reference" on the desktop reads as two actions, and the user has no
 * way to tell which one they meant. The same goes for where a row sits:
 * the grouping is decided here once, by {@link layoutContextMenu}, not
 * by each menu that draws it.
 *
 * A row lives here once any client draws it, not only once every client
 * does: the inline rows below are the desktop's right-click alone, and
 * the gap on the other clients is `Capability::CopyInlineTarget`.
 *
 * `symbol` is an SF Symbol name, because iOS's `UIMenu` is the one menu
 * that draws a glyph from a name. It stays a plain string so Android can
 * map it later; the desktop's native menu draws none. The HTML fallback
 * sheet on mobile keeps its own SVG paths, which are client chrome.
 */

/**
 * The bands a menu is drawn in, top to bottom. A native menu puts a
 * separator between two of them; `danger` is last so a destructive row
 * is never the one under the thumb when the menu opens.
 */
export const CONTEXT_SECTIONS = [
  "mark",
  "insert",
  "clipboard",
  "structure",
  "page",
  "inline",
  "other",
  "danger",
] as const;

export type ContextSection = (typeof CONTEXT_SECTIONS)[number];

/** Rows drawn as one submenu inside their section. */
export const CONTEXT_GROUPS = {
  copy: { label: "Copy", symbol: "doc.on.doc" },
} as const;

export type ContextGroupId = keyof typeof CONTEXT_GROUPS;

/** One row's wording, where it sits, and whether it destroys something. */
export interface ContextActionSpec {
  label: string;
  section: ContextSection;
  /** SF Symbol name (see the module doc). */
  symbol: string;
  /** Drawn inside this submenu when it has company there. */
  group?: ContextGroupId;
  /** Mobile paints it red; the desktop puts it last, after a separator,
   *  because a native menu cannot colour a row. */
  destructive?: boolean;
}

export const CONTEXT_ACTIONS = {
  // ── A block ──────────────────────────────────────────────────
  toggleTodo: { label: "Toggle TODO", section: "mark", symbol: "checkmark.circle" },
  selectBlocks: { label: "Select blocks", section: "mark", symbol: "checklist" },
  reselectSelection: {
    label: "Reselect last selection",
    section: "mark",
    symbol: "arrow.counterclockwise",
  },
  copy: { label: "Copy text", section: "clipboard", symbol: "doc.plaintext", group: "copy" },
  cutBlock: { label: "Cut block", section: "clipboard", symbol: "scissors" },
  copyBlock: { label: "Copy block", section: "clipboard", symbol: "doc.on.doc", group: "copy" },
  pasteBlock: { label: "Paste block", section: "clipboard", symbol: "doc.on.clipboard" },
  copyBlockRef: { label: "Copy block ref", section: "clipboard", symbol: "link", group: "copy" },
  copyBlockEmbed: {
    label: "Copy block embed",
    section: "clipboard",
    symbol: "arrow.up.left.and.arrow.down.right",
    group: "copy",
  },
  newBlockAbove: { label: "New block above", section: "insert", symbol: "text.insert" },
  newBlockBelow: { label: "New block below", section: "insert", symbol: "text.append" },
  remindMe: { label: "Remind me…", section: "insert", symbol: "bell" },
  properties: { label: "Properties…", section: "insert", symbol: "tag" },
  insertTemplate: { label: "Insert template", section: "insert", symbol: "doc.badge.plus" },
  attachFile: { label: "Attach file", section: "insert", symbol: "paperclip" },
  indent: { label: "Indent", section: "structure", symbol: "increase.indent" },
  outdent: { label: "Outdent", section: "structure", symbol: "decrease.indent" },
  moveUp: { label: "Move up", section: "structure", symbol: "arrow.up" },
  moveDown: { label: "Move down", section: "structure", symbol: "arrow.down" },
  delete: { label: "Delete", section: "danger", symbol: "trash", destructive: true },

  // ── A range of blocks ────────────────────────────────────────
  /** The range as markdown on the OS clipboard (the desktop's `y`). */
  copyRange: { label: "Copy", section: "clipboard", symbol: "doc.on.doc" },

  // ── A page ───────────────────────────────────────────────────
  renamePage: { label: "Rename page...", section: "page", symbol: "pencil" },
  mergePage: { label: "Merge into...", section: "page", symbol: "arrow.triangle.merge" },
  deletePage: { label: "Delete page", section: "danger", symbol: "trash", destructive: true },

  // ── Something inline in a block (desktop only, see above) ────
  openLink: { label: "Open link", section: "inline", symbol: "safari" },
  copyLinkAddress: { label: "Copy link address", section: "inline", symbol: "link" },
  openRef: { label: "Open page", section: "inline", symbol: "doc.text" },
  copyRef: { label: "Copy page ref", section: "inline", symbol: "link" },
  openTag: { label: "Open tag", section: "inline", symbol: "number" },
  copyTag: { label: "Copy tag", section: "inline", symbol: "number" },
} as const satisfies Record<string, ContextActionSpec>;

export type ContextActionId = keyof typeof CONTEXT_ACTIONS;

export function contextActionLabel(id: ContextActionId): string {
  return CONTEXT_ACTIONS[id].label;
}

export function isDestructiveAction(id: ContextActionId): boolean {
  return (CONTEXT_ACTIONS[id] as ContextActionSpec).destructive === true;
}

/** The spec for `id`, or `undefined` for a row no menu shares (a
 *  client-only row such as mobile's "Run js"). */
export function contextActionSpec(id: string): ContextActionSpec | undefined {
  return Object.hasOwn(CONTEXT_ACTIONS, id)
    ? (CONTEXT_ACTIONS[id as ContextActionId] as ContextActionSpec)
    : undefined;
}

// ── How a menu is laid out ──────────────────────────────────────

/** What {@link layoutContextMenu} needs from a row. A row with no spec
 *  here says its own section; one that does not lands in `other`, or in
 *  `danger` when it is destructive. */
export interface ContextMenuRowLike {
  id: string;
  section?: ContextSection;
  destructive?: boolean;
}

export type ContextMenuItem<R> =
  | { kind: "row"; row: R }
  | { kind: "group"; group: ContextGroupId; label: string; symbol: string; rows: R[] };

export interface ContextMenuSection<R> {
  section: ContextSection;
  items: ContextMenuItem<R>[];
}

/**
 * `rows` as a menu draws them: one band per section in
 * {@link CONTEXT_SECTIONS} order, the caller's order inside a band, and
 * a group's rows folded into one submenu where the first of them stood.
 * A group with a single row present is drawn as that row, since a
 * submenu that opens onto one choice is a tap for nothing. Empty
 * sections are left out.
 */
export function layoutContextMenu<R extends ContextMenuRowLike>(
  rows: R[],
): ContextMenuSection<R>[] {
  const sectionOf = (r: R): ContextSection =>
    contextActionSpec(r.id)?.section ?? r.section ?? (r.destructive ? "danger" : "other");
  return CONTEXT_SECTIONS.flatMap((section) => {
    const band = rows.filter((r) => sectionOf(r) === section);
    const items: ContextMenuItem<R>[] = [];
    const placed = new Set<ContextGroupId>();
    for (const row of band) {
      const group = contextActionSpec(row.id)?.group;
      if (!group) {
        items.push({ kind: "row", row });
        continue;
      }
      if (placed.has(group)) continue;
      placed.add(group);
      const members = band.filter((r) => contextActionSpec(r.id)?.group === group);
      items.push(
        members.length > 1
          ? { kind: "group", group, ...CONTEXT_GROUPS[group], rows: members }
          : { kind: "row", row },
      );
    }
    return items.length > 0 ? [{ section, items }] : [];
  });
}

// ── What sits under the pointer ─────────────────────────────────

/**
 * The attributes `<MarkdownInline />` stamps on a link, a `[[ref]]` and a
 * `#tag`, so a context menu can ask what was right-clicked without
 * guessing from a class name or a colour.
 *
 * The renderer spells them as JSX literals, because a computed-key spread
 * on every token turns each of its attributes dynamic. `index.test.tsx`
 * renders `<MarkdownInline />` and reads it back through
 * {@link inlineTargetAt}, so a rename on either side fails there.
 */
export const INLINE_TARGET_ATTR = {
  link: "data-outl-link",
  ref: "data-outl-ref",
  tag: "data-outl-tag",
} as const;

export type InlineTarget =
  | { kind: "link"; href: string }
  | { kind: "ref"; target: string }
  | { kind: "tag"; tag: string };

/**
 * The inline link, ref or tag the event target sits in, or `null`.
 *
 * Walks up from a text node too, which is what a right-click on a word
 * reports in some engines.
 */
export function inlineTargetAt(target: EventTarget | null): InlineTarget | null {
  const start =
    target instanceof Element
      ? target
      : target instanceof Node
        ? target.parentElement
        : null;
  if (!start) return null;
  const el = start.closest(
    `[${INLINE_TARGET_ATTR.link}],[${INLINE_TARGET_ATTR.ref}],[${INLINE_TARGET_ATTR.tag}]`,
  );
  if (!el) return null;
  const href = el.getAttribute(INLINE_TARGET_ATTR.link);
  if (href !== null) return { kind: "link", href };
  const ref = el.getAttribute(INLINE_TARGET_ATTR.ref);
  if (ref !== null) return { kind: "ref", target: ref };
  const tag = el.getAttribute(INLINE_TARGET_ATTR.tag);
  if (tag !== null) return { kind: "tag", tag };
  return null;
}

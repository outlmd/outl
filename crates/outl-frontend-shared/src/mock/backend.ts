import type { Backlink, BacklinkFilter, PageBacklinks, PageView, Palette, PageMeta, SectionFolds, TimelineEvent } from "../api/types";
import presets from "./presets.json";
import { matchesQuery, searchQuery } from "../search";
import { DEMO_CARD_TYPE, demoCardView } from "./page-view-demo";
import { readerCommandReply, readerView } from "./reader";
import { journalSlug, MockWorkspace, shiftDay } from "./workspace";

type Args = Record<string, unknown>;
type Handler = (args: Args) => unknown;

const palettes = presets as Palette[];

/** A stand-in for `outl_md::slug::slugify`: lowercase words joined by `-`. */
const slugify = (title: string) =>
  title
    .toLowerCase()
    .replace(/[^\p{L}\p{N}/]+/gu, "-")
    .replace(/^-+|-+$/g, "");

/**
 * A handful of the catalog's chrome bindings, so the palette and the
 * keyboard have something to work with. The real catalog is
 * `outl_shortcuts::default_bindings`; this is not a copy of it.
 */
const META = 0b1000;
const CTRL = 0b0001;
const SHIFT = 0b0100;
const BASE = [
  { key: "p", mode: "global", action: { kind: "OpenPicker" }, description: "Open quick switcher" },
  { key: "k", mode: "normal", action: { kind: "OpenCommandPalette" }, description: "Command palette" },
  { key: "j", mode: "global", action: { kind: "OpenToday" }, description: "Open today's journal" },
  { key: "\\", mode: "global", action: { kind: "ToggleSidebar" }, description: "Toggle sidebar" },
  { key: ",", mode: "global", action: { kind: "OpenSettings" }, description: "Open settings" },
];
// Cmd first, then its Ctrl twin, the order the real catalog uses.
const BINDINGS = [
  ...BASE.flatMap(({ key, ...rest }) =>
    [META, CTRL].map((mods) => ({ chord: [{ mods, key: { kind: "Char", value: key } }], ...rest })),
  ),
  // Quick capture is the one Shift+Space chord the palette needs to show.
  ...[META, CTRL].map((mods) => ({
    chord: [{ mods: mods | SHIFT, key: { kind: "Space" } }],
    mode: "global",
    action: { kind: "QuickCapture" },
    description: "Quick capture to today",
  })),
  // The task list, so `g t` and Cmd/Ctrl+Shift+L do what they do in the
  // app. The capture pipeline photographs that pane, and without these
  // two the keys land on nothing and the shot shows the journal.
  {
    chord: [
      { mods: 0, key: { kind: "Char", value: "g" } },
      { mods: 0, key: { kind: "Char", value: "t" } },
    ],
    mode: "normal",
    action: { kind: "OpenTaskList" },
    description: "Open the task list (chord)",
  },
  ...[META, CTRL].map((mods) => ({
    chord: [{ mods: mods | SHIFT, key: { kind: "Char", value: "l" } }],
    mode: "global",
    action: { kind: "OpenTaskList" },
    description: "Open the task list",
  })),
];
const palette = (name: unknown) =>
  palettes.find((p) => p.name === name) ?? palettes[0];

/**
 * Answers the Tauri commands the clients call, from a {@link MockWorkspace}.
 * Anything missing here resolves to `null` and logs once, so a new
 * command shows up in the console instead of breaking the page.
 */
export function createMockBackend(ws = new MockWorkspace(), today = new Date()) {
  let mockMerges = [
    {
      id: "m1",
      page_id: "p-inbox",
      page_title: "Inbox",
      block_id: "b1",
      ours: "Call the venue about Friday",
      merged: "Call the venue about Friday at 3pm",
      peer_actor: "01JQ00000000000000009F3A2C",
      at_ms: Date.now() - 6 * 60_000,
    },
  ];
  const todaySlug = journalSlug(today);
  // View state the real backend keeps in the workspace (RFC 0683), so it
  // lives here and not in `settings`, which is the config file's.
  const folds: SectionFolds = { backlinks: false, nested_pages: false, namespace_mentions: true };
  const savedFilters = new Map<string, BacklinkFilter>();
  let order: PageBacklinks["backlinks_order"] = "newest";
  const saved = (slug: string): BacklinkFilter => savedFilters.get(slug) ?? { clauses: [] };
  /** Only the open commands carry the prefs, as in the real backend. */
  const opened = (v: PageView): PageView => ({
    ...v,
    backlinks_order: order,
    section_folds: { ...folds },
    saved_backlinks_filter: saved(v.page.slug),
  });
  const settings = {
    last_workspace: "/mock/workspace",
    vim_mode: false,
    theme: "outl-light",
    theme_dark: "outl",
    theme_mode: "auto",
    font_size: 15,
    sync_transport: "iroh",
    backlinks_order: "newest",
    reminders_enabled: false,
    reminders_quiet_hours: "",
    diagrams: "pele",
    journal_title_format: "",
    week_start: "",
    timezone: "",
    config_path: "~/.config/outl/config.toml",
  };

  const page = (args: Args) => {
    const p = ws.byId(String(args.pageId));
    if (!p) throw new Error(`mock: no page ${String(args.pageId)}`);
    return p;
  };
  const open = (slug: string) => {
    const p = ws.bySlug(slug) ?? (/^\d{4}-\d{2}-\d{2}$/.test(slug) ? ws.ensureJournal(slug) : undefined);
    if (!p) throw new Error(`mock: no page ${slug}`);
    return opened(ws.view(p));
  };
  const countOf = (p: { props: Array<[string, string]> }) => {
    const n = Number.parseInt(p.props.find(([k]) => k === "count")?.[1] ?? "", 10);
    return Number.isFinite(n) && n > 0 ? n : 0;
  };
  /** The page-view demo's view of `slug`, or `null` for any page it does not draw. */
  const demoCard = (slug: unknown) => {
    const p = ws.bySlug(String(slug));
    if (!p || p.meta.page_type !== DEMO_CARD_TYPE) return null;
    return demoCardView({
      slug: p.meta.slug,
      title: p.meta.title,
      count: countOf(p),
      props: p.props,
      blocks: p.blocks.length,
    });
  };
  const metas = (): PageMeta[] => [...ws.pages.values()].map((p) => p.meta);
  const search = (query: unknown) => {
    const q = searchQuery(String(query ?? ""));
    if (!q) return metas();
    return metas().filter((m) =>
      matchesQuery(q, [m.title, m.slug, ...(m.aliases ?? [])]),
    );
  };

  const backlinks = (slug: string): Backlink[] => {
    const target = ws.bySlug(slug);
    if (!target) return [];
    const names = [target.meta.slug, target.meta.title.toLowerCase()];
    const out: Backlink[] = [];
    for (const [src, node, path] of ws.walk()) {
      if (src === target) continue;
      const hit = node.tokens.some((t) => (t.kind === "ref" || t.kind === "tag") && names.includes(t.value.toLowerCase()));
      if (!hit) continue;
      out.push({
        block_id: node.id,
        todo: node.todo,
        source_page: src.meta,
        ancestors: path.map((a) => ({ id: a.id, text: a.text, tokens: a.tokens })),
        source_block: node,
        source_block_path: [],
      });
    }
    return out;
  };

  /** Distinct blocks citing `target`, by `((blk-id))` ref or `!((blk-id))` embed. */
  const citersOf = (target: string) => {
    const handle = `blk-${target}`;
    const seen = new Set<string>();
    return [...ws.walk()].filter(([, node]) => {
      const cites = node.tokens.some((t) => (t.kind === "blockref" || t.kind === "embed") && t.value === handle);
      if (!cites || seen.has(node.id)) return false;
      seen.add(node.id);
      return true;
    });
  };

  const backlinksReply = (slug: string): PageBacklinks => {
    const hits = backlinks(slug);
    const filter = saved(slug);
    return {
      backlinks: hits,
      backlinks_order: order,
      backlinks_filter: filter,
      saved_backlinks_filter: filter,
      backlinks_total: hits.length,
      namespace_backlinks: [],
      namespace_backlinks_total: 0,
      namespace_children: [],
    };
  };

  /**
   * A stand-in for `graph_snapshot`, over the mock's own backlinks. The
   * real graph is `outl_actions::BacklinkIndex::page_graph`; this is not
   * a copy of it, only enough for the panel to draw something. `focus`,
   * `depth` and `journals` are ignored: the local graph is
   * `PageGraph::neighborhood` (after `PageGraph::without_journals`) and
   * has no second owner, even in a mock.
   */
  const graph = () => {
    const nodes = metas().sort((a, b) => a.slug.localeCompare(b.slug));
    const at = new Map(nodes.map((m, i) => [m.slug, i]));
    const links = new Map<string, { source: number; target: number; weight: number; tag_only: boolean }>();
    for (const [target_i, target] of nodes.entries()) {
      const names = [target.slug, target.title.toLowerCase()];
      for (const b of backlinks(target.slug)) {
        const source = b.source_page ? at.get(b.source_page.slug) : undefined;
        if (source === undefined) continue;
        const byRef = b.source_block.tokens.some((t) => t.kind === "ref" && names.includes(t.value.toLowerCase()));
        const key = `${source}:${target_i}`;
        const e = links.get(key) ?? { source, target: target_i, weight: 0, tag_only: true };
        e.weight += 1;
        e.tag_only &&= !byRef;
        links.set(key, e);
      }
    }
    const edges = [...links.values()].sort((a, b) => a.source - b.source || a.target - b.target);
    const near = nodes.map(() => new Set<number>());
    const inbound = nodes.map(() => ({ any: false, byRef: false }));
    for (const e of edges) {
      near[e.source].add(e.target);
      near[e.target].add(e.source);
      inbound[e.target].any = true;
      inbound[e.target].byRef ||= !e.tag_only;
    }
    return {
      nodes: nodes.map((m, i) => ({
        slug: m.slug,
        title: m.title,
        kind: m.kind,
        tag: inbound[i].any && !inbound[i].byRef,
        degree: near[i].size,
      })),
      edges,
    };
  };

  const handlers: Record<string, Handler> = {
    current_workspace: () => settings.last_workspace,
    workspace_stats: () => ({ blocks: [...ws.walk()].length, ops: 0, actor: "mock", storage_root: settings.last_workspace, ready: true, week_start: "monday", journal_title_format: "MMM do, yyyy" }),
    get_settings: () => settings,
    update_settings: (a) => Object.assign(settings, a.next, { config_path: settings.config_path }),
    get_theme_config: () => ({ preset: settings.theme, preset_dark: settings.theme_dark, mode: settings.theme_mode }),
    get_theme: (a) => palette(a.name ?? settings.theme),
    list_themes: () => palettes.map((p) => p.name),
    list_shortcut_bindings: () => BINDINGS,
    list_action_support: () => [],

    today_slug_cmd: () => todaySlug,
    previous_day: (a) => shiftDay(String(a.slug), -1),
    next_day: (a) => shiftDay(String(a.slug), 1),
    date_title: (a) => {
      const [y, m, d] = String(a.slug).split("-").map(Number);
      return new Date(y, m - 1, d).toLocaleDateString("en-US", { weekday: "long", month: "long", day: "numeric", year: "numeric" });
    },
    open_today_journal: () => open(todaySlug),
    open_journal_for: (a) => open(String(a.slug)),
    open_page_by_slug: (a) => open(String(a.slug)),
    open_existing_page: (a) => {
      const p = ws.bySlug(String(a.slug));
      if (!p) throw new Error(`page \`${String(a.slug)}\` not found`);
      return opened(ws.view(p));
    },
    open_ref: (a) => open(String(a.target)),
    resolve_ref: (a) => ws.bySlug(String(a.target))?.meta ?? null,
    list_all_pages: metas,
    search_pages: (a) => search(a.query),
    search_persons: (a) => search(a.query).filter((m) => m.slug === "ana"),
    search_blocks: (a) => {
      const q = searchQuery(String(a.query ?? ""));
      return [...ws.walk()]
        .filter(([, n]) => !q || matchesQuery(q, [n.text]))
        .slice(0, 25)
        .map(([p, n]) => ({ handle: `blk-${n.id}`, id: n.id, text: n.text, source_slug: p.meta.slug }));
    },
    list_open_tasks: () => {
      const strip = (t: string) => t.replace(/^(TODO|DOING|DONE) /, "");
      const tasks = [...ws.walk()]
        .filter(([, n]) => n.todo === "TODO" || n.todo === "DOING")
        .map(([p, n]) => {
          const marked = n.children.filter((c) => c.todo !== null);
          return {
            id: n.id,
            source_slug: p.meta.slug,
            status: n.todo === "DOING" ? "doing" : "todo",
            text: strip(n.text),
            // Same cap as `outl_actions::tasks::SUBTASK_LIMIT`; counts stay uncapped.
            children: n.children.slice(0, 50).map((c) => ({
              id: c.id,
              status: c.todo === null ? null : c.todo.toLowerCase(),
              text: strip(c.text),
            })),
            children_total: n.children.length,
            subtasks_total: marked.length,
            subtasks_done: marked.filter((c) => c.todo === "DONE").length,
          };
        });
      return { total: tasks.length, tasks };
    },
    journal_days_with_content: (a) =>
      [...ws.pages.values()]
        .filter((p) => p.meta.kind === "journal" && p.meta.slug >= String(a.from) && p.meta.slug <= String(a.to))
        .filter((p) => p.blocks.some((b) => b.text.trim() !== ""))
        .map((p) => p.meta.slug)
        .sort(),
    journal_spine: (a) =>
      [...ws.pages.values()]
        .filter((p) => p.meta.kind === "journal" && p.meta.slug < String(a.before))
        .map((p) => p.meta.slug)
        .sort()
        .reverse(),
    // Read-only like the real command: a day the mock has never seen is
    // `view: null`, never created.
    journal_stream_days: (a) =>
      (a.slugs as string[]).map((slug) => {
        const p = ws.bySlug(slug);
        return { slug, view: p && p.meta.kind === "journal" ? ws.view(p) : null, hidden_rows: 0 };
      }),
    page_backlinks: (a) => backlinksReply(String(a.slug)),
    block_ref_counts: (a) => {
      const counts: Record<string, number> = {};
      for (const id of a.ids as string[]) {
        const n = citersOf(id).length;
        if (n > 0) counts[id] = n;
      }
      return counts;
    },
    block_ref_backlinks: (a): Backlink[] =>
      citersOf(String(a.id)).map(([src, node, path]) => ({
        block_id: node.id,
        todo: node.todo,
        source_page: src.meta,
        ancestors: path.map((p) => ({ id: p.id, text: p.text, tokens: p.tokens })),
        source_block: node,
        source_block_path: [],
      })),
    // Stores the filter without narrowing: the mock has no facet matcher,
    // and no `base`: there is no second device to merge with.
    set_backlinks_filter: (a) => {
      savedFilters.set(String(a.slug), a.filter as BacklinkFilter);
      return backlinksReply(String(a.slug));
    },
    set_backlinks_order: (a) => {
      order = a.order === "oldest" ? "oldest" : "newest";
      return backlinksReply(String(a.slug));
    },
    set_section_folded: (a) => {
      const key = String(a.section).replace("-", "_") as keyof SectionFolds;
      folds[key] = Boolean(a.folded);
      return { ...folds };
    },
    backlink_facets: () => [],
    resolve_page_labels: (a) => (a.nodeIds as string[]).map(() => ""),
    resolve_embeds: (a) => {
      const out: Record<string, unknown> = {};
      for (const handle of a.handles as string[]) {
        const hit = ws.resolveHandle(handle);
        if (!hit) continue;
        const [p, n] = hit;
        out[handle] = {
          handle,
          text: n.text.replace(/^(TODO|DOING|DONE) /, ""),
          page_slug: p.meta.slug,
          block_id: n.id,
          status: n.todo ? n.todo.toLowerCase() : null,
          children: n.children,
        };
      }
      return out;
    },
    known_property_keys: () => [],
    list_templates_cmd: () => [],
    page_timeline: (a) => mockTimeline(page(a)),
    graph_snapshot: () => graph(),
    device_activity: () => ({
      complete: true,
      actors: [
        { actor: "01JQ0000000000000000LOCAL1", ops: 1284, last_at_ms: Date.now() - 20_000, is_local: true },
        { actor: "01JQ00000000000000009F3A2C", ops: 3071, last_at_ms: Date.now() - 4 * 60_000, is_local: false },
        { actor: "01JQ00000000000000007B11E0", ops: 212, last_at_ms: Date.now() - 3 * 86_400_000, is_local: false },
      ],
    }),
    merged_edits: () => mockMerges,
    drain_capture_inbox: () => ({ landed: 0, skipped: 0, page_ids: [] }),
    // A calendar app proposing a meeting block: the shots scene asks, the
    // answer lands on today's journal like the real command would.
    deep_link_append_status: (a) => ({
      state: "pending",
      nonce: String(a.nonce),
      date: todaySlug,
      source: "calblend",
      markdown: "- Weekly sync\n  - [[@Ana]]\n  - [[@Bruno]]",
    }),
    deep_link_append_confirm: () => ({ view: open(todaySlug), block_id: "mock-weekly-sync" }),
    deep_link_append_cancel: () => null,
    undo_merged_edit: (a) => {
      mockMerges = mockMerges.filter((m) => m.id !== a.id);
      return null;
    },
    export_markdown: (a) => ({
      dir: `${String(a.destDir ?? "~/Documents")}/outl-export-2026-10-12-171500`,
      pages: ws.pages.size,
      assets: 0,
    }),
    share_export: () => null,
    outl_emoji_search: () => [],
    outl_peer_list: () => [
      { node_id: "9f3a2c1d", alias: "MacBook", added_at: "2026-09-01T10:00:00Z" },
      { node_id: "7b11e0aa", alias: "iPhone", added_at: "2026-09-02T10:00:00Z" },
    ],
    outl_peer_status: () => [
      { node_id: "9f3a2c1d", alias: "MacBook", online: true, rtt_ms: 38, pending_ops: 0 },
      { node_id: "7b11e0aa", alias: "iPhone", online: false, rtt_ms: null, pending_ops: 4 },
    ],
    list_reminders: () => [],
    plugin_list: () => [],
    plugin_page_view: (a) => demoCard(a.slug) ?? readerView(a.slug),
    plugin_page_command: (a) => {
      const still = readerCommandReply(a.slug);
      if (still) return still;
      const p = ws.bySlug(String(a.slug));
      if (!p || !demoCard(a.slug) || a.command !== "bump") {
        throw new Error(`mock: no command ${String(a.command)} on ${String(a.slug)}`);
      }
      const entry: [string, string] = ["count", String(countOf(p) + 1)];
      const at = p.props.findIndex(([k]) => k === "count");
      if (at >= 0) p.props[at] = entry;
      else p.props.push(entry);
      return { run: { applied: 1, notifications: [], errors: [], views: [] }, view: demoCard(a.slug) };
    },
    plugin_toolbar: () => [],
    plugin_keybindings: () => [],
    plugin_transformers: () => [],
    reminder_action_catalog: () => [],
    reload_workspace: () => null,
    outl_sync_now: () => null,
    take_pending_deep_link: () => null,
    take_pending_open_file: () => null,

    rename_page: (a) => {
      const p = ws.byRef(String(a.page));
      if (!p) throw new Error(`mock: no page ${String(a.page)}`);
      if (p.meta.kind === "journal") throw new Error("journal pages cannot be renamed");
      const title = String(a.newName).trim();
      const slug = slugify(title);
      if (!slug) throw new Error("page name is empty");
      const taken = ws.pages.get(slug);
      if (taken && taken !== p) return { status: "exists", existing: taken.meta };
      const old = { slug: p.meta.slug, title: p.meta.title };
      ws.rename(p, slug, title);
      return {
        status: "renamed",
        view: ws.view(p),
        report: { old_slug: old.slug, old_title: old.title, rewritten_blocks: 0, skipped_namespace_refs: 0 },
      };
    },
    merge_pages: (a) => {
      const source = ws.byRef(String(a.source));
      const target = ws.byRef(String(a.target));
      if (!source || !target) throw new Error("mock: no such page");
      if (source === target) throw new Error("cannot merge a page into itself");
      if (source.meta.kind === "journal") throw new Error("journal pages cannot be merged");
      const moved = source.blocks.length;
      const report = {
        source_slug: source.meta.slug,
        source_title: source.meta.title,
        target_slug: target.meta.slug,
        target_title: target.meta.title,
        moved_blocks: moved,
        rewritten_blocks: 0,
        skipped_namespace_refs: 0,
        property_conflicts: [],
        aliases_added: [source.meta.title],
        already_merged: false,
      };
      ws.merge(source, target);
      return { view: ws.view(target), report };
    },
    edit_block: (a) => {
      const p = page(a);
      const at = ws.locate(p, String(a.id));
      if (at) ws.setText(at[0][at[1]], String(a.text));
      return ws.view(p);
    },
    create_block: (a) => {
      const p = page(a);
      const node = ws.insertAfter(p, (a.afterId as string | null) ?? null, (a.text as string | null) ?? "");
      return { view: ws.view(p), new_id: node.id };
    },
    split_block: (a) => {
      const p = page(a);
      const node = ws.insertAfter(p, String(a.id));
      return { view: ws.view(p), new_id: node.id };
    },
    toggle_todo: (a) => {
      const p = page(a);
      const at = ws.locate(p, String(a.id));
      if (at) {
        const n = at[0][at[1]];
        const body = n.text.replace(/^(TODO|DOING|DONE) /, "");
        ws.setText(n, n.todo === null ? `TODO ${body}` : n.todo === "DONE" ? body : `DONE ${body}`);
      }
      return ws.view(p);
    },
    delete_block: (a) => {
      const p = page(a);
      const at = ws.locate(p, String(a.id));
      if (at) at[0].splice(at[1], 1);
      return ws.view(p);
    },
    unfold_ancestors: (a) => {
      const p = page(a);
      // Open the folded blocks above `id`, never `id`'s own fold.
      const open = (nodes: typeof p.blocks): boolean =>
        nodes.some((n) => {
          if (n.id === String(a.id)) return true;
          const below = open(n.children);
          if (below) n.collapsed = false;
          return below;
        });
      open(p.blocks);
      return ws.view(p);
    },
    set_block_collapsed: (a) => {
      const p = page(a);
      const at = ws.locate(p, String(a.id));
      if (at) at[0][at[1]].collapsed = Boolean(a.collapsed);
      return ws.view(p);
    },
  };

  const missed = new Set<string>();
  return (cmd: string, args: Args = {}): unknown => {
    const h = handlers[cmd];
    if (h) return h(args);
    if (/^plugin:[a-z-]+\|/.test(cmd)) return null;
    if (!missed.has(cmd)) {
      missed.add(cmd);
      console.info(`[outl mock] no handler for "${cmd}", answering null`);
    }
    return null;
  };
}

/**
 * A believable history for whatever page is open, so the history panel
 * has edits, a deletion and a move to render under `?mock=1`. Newest
 * first, like the real command.
 */
function mockTimeline(p: { meta: PageMeta; blocks: { id: string; text: string }[] }) {
  const now = Date.now();
  const events: TimelineEvent[] = [];
  const base = { actor: "01JQ0000000000000000LOCAL1", block_deleted: false, text: null, key: null };
  p.blocks.slice(0, 3).forEach((b, i) => {
    const words = b.text.split(" ");
    const from = words.length > 2 ? [...words.slice(0, -1), "draft"].join(" ") : `${b.text} (draft)`;
    events.push({ ...base, at_ms: now - (i + 1) * 3_600_000, block: b.id, change: "edited", from, to: b.text });
  });
  events.push({
    ...base,
    actor: "01JQ00000000000000009F3A2C",
    at_ms: now - 26 * 3_600_000,
    block: "mock-deleted",
    block_deleted: true,
    change: "deleted",
    from: null,
    to: null,
    text: "Call the venue about the projector",
  });
  if (p.blocks[0]) {
    events.push({ ...base, at_ms: now - 50 * 3_600_000, block: p.blocks[0].id, change: "moved", from: null, to: null });
  }
  return { slug: p.meta.slug, total: events.length, truncated: false, events };
}

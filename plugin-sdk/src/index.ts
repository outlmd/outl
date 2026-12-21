/**
 * @outl/plugin-sdk — the JS-facing contract for outl plugins.
 *
 * This package is **types + one helper** and nothing else. It has zero runtime
 * dependencies and never talks to Tauri, the filesystem, or the network. The
 * real `PluginContext` is injected by the outl runtime (a Boa JS engine living
 * in the Rust `outl-plugins` crate) when it calls the plugin's `activate(ctx)`.
 *
 * Why types-only: a plugin written once must run identically on every client
 * (TUI, desktop, mobile, CLI). Pinning behavior to a host-provided context —
 * instead of importing anything client-specific — is what makes that possible.
 *
 * Mental model for authors: you think in **blocks and ops**, never in pixels,
 * CRDT internals, or `.md` files. Every mutation you trigger (`ctx.blocks.move`,
 * `ctx.blocks.edit`, ...) becomes a host call that routes through `outl-actions`
 * → `Workspace::apply` → the op log, stamped `plugin:<id>@<device>`. The op log
 * stays the single source of truth; the SDK just gives you a typed door to it.
 */

/**
 * The plugin API version this SDK describes (`major.minor.patch`).
 *
 * `1.1.0` adds page views, properties and read-later hooks on top of `1.0.0`;
 * `1.2.0` adds `ctx.writes`, the list of writes the host did not land.
 * Everything in an earlier minor behaves as before. A manifest asks for a
 * range with its `api` field (`^1.2` for a plugin that needs the 1.2 surface).
 */
export const HOST_API_VERSION = "1.2.0";

// ---------------------------------------------------------------------------
// Core identifiers and data shapes
// ---------------------------------------------------------------------------

/**
 * A block identifier. Opaque on the JS side — it is a `ULID` string under the
 * hood, but plugins must treat it as a token to pass back to the host, never
 * parse or construct it. IDs live only in the sidecar, never in the `.md`.
 */
export type BlockId = string;

/**
 * A page slug — a page's flat, filename-safe id (`pages/<slug>.md`). Pages are
 * **not** nested directories, so `/` is not a slug character; use a separator
 * like `-` (e.g. `ouraring-2025-11-29`). Daily notes use ISO `YYYY-MM-DD`.
 */
export type PageSlug = string;

/**
 * Task state of a block, when it has one.
 *
 * Mirrors `outl_actions::TodoState`. A plugin that only branches on
 * `"TODO"` and `"DONE"` silently drops every started block, so treat
 * a state you don't handle as "not finished" rather than "not a task".
 */
export type TodoState = "TODO" | "DOING" | "DONE";

/**
 * A single materialized block, as the host hands it to a plugin.
 *
 * This is a read projection, not a live handle: mutating these fields does
 * nothing. To change a block, call the `ctx.blocks.*` methods, which submit ops.
 */
export interface Block {
  /** Stable id; pass it back to `ctx.blocks.*` to act on this block. */
  id: BlockId;
  /** Raw markdown text of the block (clean — no inline IDs). */
  text: string;
  /** Parent block id, or `null` when the block is a top-level child of a page. */
  parent: BlockId | null;
  /** Slug of the page this block currently lives on. */
  page: PageSlug;
  /** TODO state, or `null` when the block is not a task. */
  todo: TodoState | null;
  /**
   * The block's properties (`key:: value`), minus the keys outl keeps for
   * itself. Absent when the block has none. API 1.1.
   */
  props?: Props;
}

/**
 * A property map as the host hands it out: key to single-line text value.
 * Structured (list) values and the keys outl reserves for itself are left out.
 * API 1.1.
 */
export type Props = Record<string, string>;

/**
 * What `ctx.page.setProp` / `ctx.blocks.setProp` write to. The SDK builds it
 * for you; it is exported so a host-side tool can name it. API 1.1.
 */
export type PropTarget = { page: PageSlug } | { block: BlockId };

/**
 * Filter passed to `ctx.blocks.query`. All present fields are ANDed together;
 * an empty filter matches every block in the workspace.
 *
 * Kept intentionally small for d0 — extend deliberately as real plugins need
 * more selectors, so the contract does not grow speculative surface.
 */
export interface BlockFilter {
  /** Restrict to blocks on this page. */
  page?: PageSlug;
  /** Restrict to blocks in this TODO state. */
  todo?: TodoState;
  /** Words the block text must contain: every word, any order, case-insensitive on the host. */
  textContains?: string;
}

/**
 * Where a block should move to. Exactly one variant is meaningful per call; the
 * host validates and rejects ambiguous or empty targets.
 *
 * `toPage` appends the block to the end of the target page's outline.
 * `toParent` reparents under a block (optionally inserting at `index`).
 */
export type MoveTarget =
  | { toPage: PageSlug; toParent?: never; index?: number }
  | { toParent: BlockId; toPage?: never; index?: number };

/**
 * A node in a tree passed to `appendTree`: its text plus optional children.
 * Recursive, so you describe a whole nested outline in one value.
 */
export interface TreeNode {
  /** Block text (include a `TODO `/`DONE ` prefix to set that state). */
  text: string;
  /** Child nodes, created under this one. Omit or empty for a leaf. */
  children?: TreeNode[];
  /**
   * Properties (`key:: value`) to set on the new block. The whole tree is
   * checked first, so one refused key writes nothing. Needs `write-page`.
   * API 1.1.
   */
  props?: Props;
}

/**
 * An op as it appears *after* being applied to the log — what `ctx.ops.onOp`
 * receives. This is the JS-facing projection of the Rust `Op`/log entry, not a
 * 1:1 mirror: it carries just what a hook needs to react.
 *
 * `kind` is the op variant. `node` is the block the op acted on. The remaining
 * fields are populated only for the variants that use them (e.g. `text` on a
 * text update, `target`/`parent` on a move), so they are all optional.
 */
export interface LogOp {
  /** Op variant, e.g. `"TextUpdate"`, `"Move"`, `"ToggleTodo"`, `"Insert"`. */
  kind: string;
  /** The block this op acted on. */
  node: BlockId;
  /** New text, for text-bearing ops. */
  text?: string;
  /** New parent, for move/insert ops. */
  parent?: BlockId | null;
  /** Move destination, for move ops. */
  target?: MoveTarget;
  /** TODO state after the op, for todo toggles. */
  todo?: TodoState | null;
  /**
   * Who produced the op. Plugin-originated ops are stamped
   * `plugin:<id>@<device>`, which lets hooks ignore their own writes and avoid
   * re-entrant loops.
   */
  actor?: string;
}

// ---------------------------------------------------------------------------
// Host API namespaces (the typed `ctx`)
// ---------------------------------------------------------------------------

/** Options for `ctx.net.fetch`. `timeoutMs` is **required** — the host refuses
 * unbounded network calls, so the type bakes that in rather than defaulting. */
export interface FetchOptions {
  /** HTTP method. Defaults to `"GET"` on the host when omitted. */
  method?: "GET" | "POST" | "PUT" | "PATCH" | "DELETE" | "HEAD";
  /** Request headers. */
  headers?: Record<string, string>;
  /** Request body for write methods. */
  body?: string;
  /** Hard timeout in milliseconds. Required: no unbounded fetches. */
  timeoutMs: number;
  /**
   * How the **response** body is handed back. Defaults to `"text"`.
   *
   * A body crosses into JS inside a JSON string, so bytes that are not valid
   * UTF-8 cannot survive as text — a text read replaces each one with U+FFFD,
   * irreversibly. `"base64"` is therefore the only way to read a binary
   * response (a cipher text, an image, a compressed stream): `text()` then
   * returns the base64, which you decode yourself.
   *
   * The response-size cap is measured on the raw bytes, before encoding, so
   * this cannot be used to pull a bigger body through. The string that holds
   * it is a third longer, which is the cost of reading bytes at all.
   */
  encoding?: "text" | "base64";
}

/** A minimal response shape returned by `ctx.net.fetch`. */
export interface FetchResponse {
  status: number;
  ok: boolean;
  headers: Record<string, string>;
  /** Resolve the body as text — the base64 string when `encoding: "base64"`. */
  text(): Promise<string>;
  /** Resolve and parse the body as JSON. */
  json<T = unknown>(): Promise<T>;
}

/**
 * Op-log hook namespace. Gated by the `read-op-log` permission.
 */
export interface OpsApi {
  /**
   * Register a callback fired for every op applied to the log — local edits and
   * ops arriving from sync alike. Filter on `op.actor` to skip your own writes.
   * Hooks run with a host-enforced timeout and re-entrancy depth limit.
   */
  onOp(cb: (op: LogOp) => void): void;
}

/**
 * Block read/write namespace. Reads need `read-page`; writes need `write-page`
 * and `submit-op`.
 *
 * Execution is **describe → apply**: reads (`query` / `get`) see a snapshot
 * taken at the start of the turn, and writes are buffered and applied by the
 * host *after* your handler returns. So a block you `edit`/`create` this turn is
 * NOT visible to a later `query` in the same turn — collect what you need first,
 * then mutate. The methods are async-typed for forward-compatibility; today they
 * resolve synchronously, so `await` is harmless but not required.
 */
export interface BlocksApi {
  /** Find blocks matching `filter`. */
  query(filter: BlockFilter): Promise<Block[]>;
  /** Fetch one block by id, or `null` if it no longer exists. */
  get(id: BlockId): Promise<Block | null>;
  /** Replace a block's markdown text (include the `TODO `/`DONE ` prefix to set state). */
  edit(id: BlockId, text: string): Promise<void>;
  /**
   * Create a new block as the last child of `parent`. Does not resolve to the
   * new id: under describe→apply the id does not exist until the host applies
   * the intent, after this turn.
   */
  create(parent: BlockId, text: string): Promise<void>;
  /** Create a new block as the sibling right after `after`. */
  createAfter(after: BlockId, text: string): Promise<void>;
  /** Move a block to a new page (`{ toPage }`) or under another block (`{ toParent }`). */
  move(id: BlockId, target: MoveTarget): Promise<void>;
  /** Cycle a block's task state (None → TODO → DOING → DONE → None). */
  toggleTodo(id: BlockId): Promise<void>;
  /** Delete a block (moved to trash; the op stays in the log). */
  delete(id: BlockId): Promise<void>;
  /**
   * Append a nested tree of blocks under `parent`, all in one turn. The host
   * threads the new ids through internally, so — unlike `create` — you don't
   * need any child's id in hand. Use it to build fresh nested content under a
   * block you already have. To seed a page that has no blocks yet, use
   * `ctx.page.appendTree(slug, tree)` instead.
   */
  appendTree(parent: BlockId, tree: TreeNode[]): Promise<void>;
  /**
   * Set (`value` a string) or clear (`value` `null`) one property on a block.
   * Needs `write-page`. Same key and value rules as `ctx.page.setProp`.
   * API 1.1.
   */
  setProp(id: BlockId, key: string, value: string | null): Promise<void>;
}

/**
 * Page namespace. Reads need `read-page`; `create` needs `write-page`.
 */
export interface PageApi {
  /** List every page in the workspace. */
  list(): Promise<Page[]>;
  /** Create a page (idempotent on slug). */
  create(slug: PageSlug): Promise<void>;
  /**
   * Append a nested tree of blocks to a page (created if missing), all in one
   * turn. This is the way to give a **brand-new page** its first blocks:
   * `create` needs a parent block id that a fresh page has no way to hand you
   * mid-turn (describe→apply), and `appendTree` sidesteps that — the host
   * resolves the page's root and threads child ids through as it builds.
   */
  appendTree(slug: PageSlug, tree: TreeNode[]): Promise<void>;
  /**
   * @roadmap Not wired yet — calling this throws at runtime in the current
   * outl version. Open a page in the active client view.
   */
  open(slug: PageSlug): Promise<void>;
  /**
   * Set (`value` a string) or clear (`value` `null`) one property on a page.
   * Needs `write-page`. Like every write it is buffered and applied after your
   * handler returns, so a read in the same turn does not see it.
   *
   * The key is one token (no `::`, no whitespace) and the value one line.
   * Keys outl keeps for itself (`page-*`, `outl-backlinks-*`,
   * `outl-section-fold-*`, `from-template`, `source-hash`) are refused with a
   * recorded error. API 1.1.
   */
  setProp(slug: PageSlug, key: string, value: string | null): Promise<void>;
  /**
   * Slug of today's journal page (ISO `YYYY-MM-DD`, the user's calendar
   * timezone). Answered from the turn snapshot, so it is a plain string and
   * costs nothing. API 1.1.
   */
  today(): PageSlug;
}

/**
 * A page as the host hands it to a plugin (read projection).
 */
export interface Page {
  /** Stable slug. */
  slug: PageSlug;
  /** Human title. */
  title: string;
  /** `"page"` or `"journal"`. */
  kind: "page" | "journal";
  /**
   * The page's properties (`key:: value`), minus the keys outl keeps for
   * itself. Absent when the page has none. API 1.1.
   */
  props?: Props;
}

/**
 * Template namespace. `list` needs `read-page`; `instantiate` needs `write-page`.
 * See [Templates](../docs/templates.md) for the full guide.
 */
export interface TemplateApi {
  /** List every template in the workspace. */
  list(): Promise<Template[]>;
  /** Instantiate a structural template under a target block. */
  instantiate(name: string, targetBlockId: BlockId): Promise<void>;
}

/** A template as the host hands it to a plugin (read projection). */
export interface Template {
  /** Invocation name (the value of `template::`). */
  name: string;
  /** Page slug. */
  slug: PageSlug;
  /** Declared parameter names (empty for structural templates). */
  params?: string[];
}

/**
 * Command namespace. No permission gate — commands are declared up front in
 * `plugin.json` under `contributes.commands`, and the id passed here must match
 * one of them. The handler is fired by a slash menu or a keybinding.
 */
export interface CommandsApi {
  /**
   * Register the handler for a declared command.
   *
   * `args` is `undefined` when the command comes from the palette, the slash
   * menu or `outl plugin run`, and the JSON object the view sent when it comes
   * from a page view's bridge (see {@link ViewsApi}). Treat it as untrusted
   * input. API 1.1 (a handler that takes no parameter is unchanged).
   */
  register(
    id: string,
    handler: (args?: Record<string, unknown>) => void | Promise<void>,
  ): void;
}

/**
 * Config namespace. No permission gate. Returns the user's config for this
 * plugin, already validated against `configSchema` by the host, so the value is
 * safe to trust as `T`.
 */
export interface ConfigApi {
  get<T>(): T;
}

/** Read-only access to the workspace's read-later assets. Gated by `read-page`. */
export interface AssetsApi {
  /**
   * Read a read-later article from the workspace. Needs `read-page`.
   *
   * `path` is the `assets/<64 hex>.md` path a `ReadLaterEvent` carries (and a
   * page keeps in its `asset::` property); any other path is refused with a
   * thrown error, as are symlinks and files over 2 MiB. Resolves to `null`
   * when the file is not on this device yet (a peer has not shipped it).
   * Synchronous so a page view can call it. API 1.1.
   */
  readText(path: string): string | null;
}

/**
 * Per-plugin key/value storage. Gated by `storage:local`.
 *
 * Persisted to `.outl/plugins/<id>/storage.json`. Reads see what you wrote in
 * an earlier turn; a write this turn is flushed after your handler returns.
 *
 * **Local-only: this does NOT converge across devices.** It is kept out of the
 * op log on purpose (so it can't inflate the log). If a value ever needs to
 * sync, model it as an Op instead — do not lean on this for shared state.
 */
export interface StorageApi {
  get<T = unknown>(key: string): Promise<T | null>;
  set<T = unknown>(key: string, value: T): Promise<void>;
  delete(key: string): Promise<void>;
}

/**
 * Network namespace. Gated by `network:<domain>` — every request host is
 * checked against the approved domain rules. A host not covered by an approved
 * permission is refused with `{ ok: false, error }` (not thrown), so handle it.
 * The call is blocking under the hood (on the plugin's own thread); keep
 * `timeoutMs` tight.
 */
export interface NetApi {
  fetch(url: string, opts: FetchOptions): Promise<FetchResponse>;
}

/**
 * Read-only access to the plugin's own secrets. Gated by the `secrets`
 * permission.
 *
 * Unlike `ctx.config` (plaintext in the lockfile) and `ctx.storage` (plaintext
 * on disk, local-only), secrets live in the **OS keychain** — macOS Keychain,
 * Windows Credential Manager, Linux Secret Service — and never touch the
 * workspace on disk. They are namespaced per plugin, so a plugin can only ever
 * read its own.
 *
 * The plugin only **reads**. The value is set out-of-band by the user, through
 * `outl plugin secret set <id> <key>` or a client's plugin settings. Use this
 * for API tokens and anything you would not want synced or committed with the
 * workspace.
 */
export interface SecretsApi {
  /**
   * Read a secret by key, resolving to `null` when it was never set (so the
   * plugin can prompt the user to configure it). Async-typed for
   * forward-compatibility; the runtime resolves it synchronously today.
   */
  get(key: string): Promise<string | null>;
}

/** Structured logging — surfaces in the client's plugin log, prefixed by id. */
export interface LogApi {
  info(msg: string): void;
  warn(msg: string): void;
  error(msg: string): void;
}

/** Lightweight user-facing notifications (toast / status line per client). */
export interface UiApi {
  /** Show a short message (toast / status line, per client). */
  notify(msg: string): void;
  /**
   * Render ephemeral author-written HTML/JS in a sandboxed iframe overlay.
   * Needs the `ui-render` capability and only runs on GUI clients (desktop,
   * mobile) — the TUI/CLI ignore it.
   *
   * The host never interprets the markup: it runs your string in an iframe with
   * `sandbox="allow-scripts"` (no same-origin, no access to the app DOM,
   * cookies, or workspace), positioned as a full-screen, click-through overlay,
   * and torn down shortly after. Write whatever you want — a confetti burst, a
   * toast, an SVG. It is YOUR creativity, not a fixed catalog of effects.
   *
   * Keep it self-contained: the iframe has no network and no imports, so inline
   * everything (a `<canvas>` + a little JS is plenty for confetti).
   */
  render(html: string): void;
}

/**
 * The full host API handed to `activate`. Each namespace is gated by the
 * permission noted in its doc; calling into a namespace you did not request (or
 * the user did not approve) rejects at the host boundary, it does not silently
 * no-op.
 */
export interface PluginContext {
  /**
   * The writes the host did not land. Absent on a host older than API 1.2:
   * test `typeof ctx.writes?.rejected === "function"` before using it.
   */
  writes?: WritesApi;
  assets: AssetsApi;
  ops: OpsApi;
  blocks: BlocksApi;
  page: PageApi;
  template: TemplateApi;
  commands: CommandsApi;
  config: ConfigApi;
  content: ContentApi;
  sync: SyncApi;
  storage: StorageApi;
  secrets: SecretsApi;
  net: NetApi;
  log: LogApi;
  ui: UiApi;
  views: ViewsApi;
  capture: CaptureApi;
}

/**
 * The kind of a write: what `ctx.blocks.*` and `ctx.page.*` emit. API 1.2.
 */
export type WriteKind =
  | "edit-text"
  | "create-under"
  | "create-after"
  | "move"
  | "toggle-todo"
  | "delete"
  | "ensure-page"
  | "instantiate-template"
  | "append-tree"
  | "set-prop";

/**
 * Why a write did not land. API 1.2.
 *
 * - `stale`: the user changed the target while the plugin ran.
 * - `denied`: the approved permissions did not cover it.
 * - `failed`: the action returned an error, or the write was malformed.
 *   An `append-tree` can fail partway, so its tree may be partly there.
 * - `abandoned`: the run was abandoned (the workspace changed under it), so
 *   every write of the run was dropped.
 * - `overflow`: the host keeps at most 10000 entries per plugin. This entry
 *   stands for the older ones it dropped, so treat every write of an earlier
 *   run as rejected. Its `seq` is the highest dropped.
 */
export type RejectReason = "stale" | "denied" | "failed" | "abandoned" | "overflow";

/**
 * One write that did not land. API 1.2.
 *
 * `kind` is a `WriteKind`, except `"unknown"`, which only an `overflow` entry
 * and a malformed write with an unrecognized `op` carry: neither names one
 * write the plugin made.
 */
export interface RejectedWrite {
  /** Grows with every entry, never reused, even after the ledger is emptied. */
  seq: number;
  /** The `ctx.writes.tag` in force when the write was made, or `null`. */
  tag: string | null;
  kind: WriteKind | "unknown";
  /** The block the write addressed, when it addressed one. */
  block?: BlockId;
  /** The page it addressed by slug, when it did. */
  page?: PageSlug;
  /** The property key, for `set-prop`. */
  key?: string;
  reason: RejectReason;
  /** Human text for a log; do not parse it. */
  message: string;
}

/**
 * `ctx.writes` (API 1.2): learn which writes the host did not land.
 *
 * Plugin code runs while the user keeps typing, so the host skips a write whose
 * target changed meanwhile. The plugin cannot see that in the same turn: its
 * writes are applied after the handler returns. This is how it learns, on a
 * later turn.
 *
 * ```ts
 * ctx.writes?.tag(runId);                  // stamp this turn's writes
 * ctx.blocks.edit(id, text);
 * // ...next run:
 * for (const w of ctx.writes?.rejected() ?? []) {
 *   if (w.tag === lastRunId && w.kind === "edit-text") redo(w.block);
 * }
 * ctx.writes?.ack(lastSeq);                // forget what was handled
 * ```
 *
 * Using any of the three methods in a turn opts that turn in: a turn that never
 * touches `ctx.writes` records nothing, and a plugin that never does behaves as
 * before. A turn that throws drops all its writes, records nothing and acks
 * nothing. If the whole batch fails to flush, that is only a line in the run's
 * errors, not an entry. An `ack` in a page view or a transformer is ignored.
 */
export interface WritesApi {
  /**
   * Stamp the writes this turn makes after this call. `null` clears it. The tag
   * resets at the start of every turn and is cut to 256 characters.
   */
  tag(label: string | null): void;
  /**
   * What the host did not land, oldest first, as of the start of the turn:
   * the same list however many times you call it in one turn.
   */
  rejected(): RejectedWrite[];
  /**
   * Forget every entry with `seq <= upToSeq`. Committed when the turn is
   * applied, and never past the newest entry this turn could see, so it cannot
   * remove an entry its own writes earned. Not a number of at least 1 (`NaN`,
   * negative, zero) is ignored.
   */
  ack(upToSeq: number): void;
}

/**
 * A sync transport the plugin provides (capability `sync-transport`). You only
 * **transport bytes** — the host hands you the JSONL of locally-authored ops to
 * ship in `push`, and applies whatever JSONL you return from `pull` through the
 * CRDT itself (it never trusts your bytes into the tree raw). Talk to your
 * backend with `ctx.net`. The client drives the cadence (push after local
 * edits, pull on a timer).
 */
export interface SyncTransport {
  /** Ship this JSONL of local ops to your backend. */
  push(opsJsonl: string): void;
  /** Return JSONL of remote ops to apply, or `null` if none. */
  pull(): string | null;
}

/** Register the plugin's sync transport (capability `sync-transport`). */
export interface SyncApi {
  register(transport: SyncTransport): void;
}

/** Descriptor a content transformer returns for a block. */
export interface TransformResult {
  /**
   * `"text"` — `content` is text/markdown rendered on every client.
   * `"rich"` — `content` is HTML run in a sandboxed iframe (GUI clients only).
   */
  kind: "text" | "rich";
  /** The rendered content (text or HTML, per `kind`). */
  content: string;
}

/**
 * Content transformers. Register a function for a code-fence language; when a
 * client renders a ```<lang> fence it asks the host, which runs your function
 * with the fence body and renders the descriptor you return.
 *
 * Declare the same `lang` (and `kind`) under `contributes.transformers` in
 * `plugin.json` so clients can skip languages no plugin handles. Needs
 * capability `content-transformer:text` (for `kind: "text"`) or
 * `content-transformer:rich` (HTML in a sandboxed iframe, GUI only).
 *
 * The transformer is a pure function — return the descriptor, don't mutate.
 */
export interface ContentApi {
  register(lang: string, fn: (body: string) => TransformResult | null): void;
}

/**
 * The page a view function is handed: the page itself plus every block under
 * it. Scoped to that one page, never the whole graph. API 1.1.
 */
export interface PageViewPage {
  /** Page slug. */
  slug: PageSlug;
  /** Human title. */
  title: string;
  /** `"page"` or `"journal"`. */
  kind: "page" | "journal";
  /** The page's properties, as in {@link Page.props}. */
  props?: Props;
  /** Every block on the page, in document order, with `parent` for hierarchy. */
  blocks: Block[];
  /**
   * Which form the client will draw: `"rich"` on the GUI clients (desktop,
   * mobile), `"text"` on the TUI and `outl plugin view`. A view can skip
   * building HTML nobody will see. Absent from hosts older than this field.
   * API 1.1.
   */
  form?: "rich" | "text";
}

/**
 * What a page view returns.
 *
 * - `"rich"` — `html` runs in a persistent sandboxed iframe on the GUI clients
 *   (desktop, mobile). The document may post `{ type: "outl:command", command,
 *   args }` to its parent to run one of the plugin's declared commands.
 * - `"text"` — `content` is text/markdown every client can show. The TUI shows
 *   only this kind.
 * - `null` — decline: the client shows the normal outline.
 *
 * API 1.1.
 */
export type PageViewResult =
  | { kind: "rich"; html: string }
  | { kind: "text"; content: string }
  | null;

/**
 * Page views (capability `page-view`). Register a function for a page type;
 * a page whose `type::` property equals `pageType` (case-insensitive) opens as
 * your view instead of the outline.
 *
 * Declare the same type under `contributes.pageViews` in `plugin.json`.
 * Clients ask the manifest which plugin owns a type before they run any JS.
 *
 * **The bridge.** A rich view is an iframe with `sandbox="allow-scripts"`, so it
 * cannot call the host. It asks by posting
 * `parent.postMessage({ type: "outl:command", command: "bump", args: {} }, "*")`.
 * The host accepts the message only from that iframe's window, only for a
 * command the manifest declares in `contributes.commands`, with `args` a JSON
 * object of at most 16 KiB. It then runs your command handler with `args`,
 * applies its writes and re-renders the view. Anything else is dropped and
 * logged.
 *
 * The view function is pure: return the descriptor, do not mutate. API 1.1.
 */
export interface ViewsApi {
  register(pageType: string, fn: (page: PageViewPage) => PageViewResult): void;
}

/**
 * A read-later capture, after the **host** fetched the URL and extracted the
 * article. The plugin never chooses what is fetched and never touches the
 * network. API 1.1.
 *
 * On a fetch or extraction failure `error` is set, `url` is still the captured
 * one and the article fields are absent.
 */
export interface ReadLaterEvent {
  /**
   * Stable id of the capture. Delivery is at-least-once: a replay after a
   * failed delete of the capture file carries the same id, so dedupe on it.
   */
  captureId: string;
  /** The URL the user captured. */
  url: string;
  /** Article title. */
  title?: string;
  /** Article byline. */
  byline?: string;
  /** Site name. */
  siteName?: string;
  /** Short excerpt. */
  excerpt?: string;
  /** Words in the extracted text. */
  wordCount?: number;
  /**
   * Workspace-relative path of the content-addressed asset holding the
   * cleaned Markdown (`assets/<sha256>.md`).
   */
  assetPath?: string;
  /** When the capture was made, milliseconds since the epoch. */
  capturedAtMs: number;
  /** Slug of the journal page of the capture day. */
  journal: PageSlug;
  /** Why the fetch or the extraction failed, when it did. */
  error?: string;
}

/**
 * Read-later hook (capability `capture:read-later`). Grants no network access.
 *
 * If your callback throws (or an async one rejects) the host drops the writes
 * of that turn and falls back to the plain journal line, so the capture is
 * never lost. Without a registered hook the capture lands as that line too.
 * API 1.1.
 */
export interface CaptureApi {
  onReadLater(cb: (event: ReadLaterEvent) => void | Promise<void>): void;
}

// ---------------------------------------------------------------------------
// Plugin definition
// ---------------------------------------------------------------------------

/**
 * The object an author returns from `definePlugin`.
 *
 * Behavior only — all metadata (id, version, permissions, contributes, ...)
 * lives in `plugin.json`, never here, so there is exactly one source of truth
 * for each fact.
 */
export interface PluginDefinition {
  /**
   * Called once when the plugin is enabled. Wire up `ctx.ops.onOp` hooks and
   * `ctx.commands.register` handlers here. Throwing aborts activation and the
   * host surfaces the error; it never crashes the client.
   */
  activate(ctx: PluginContext): void;
  /**
   * Optional cleanup on disable/update/uninstall. The host already drops your
   * registered hooks and commands, so only release things the host can't see
   * (timers, in-flight work).
   */
  deactivate?(): void;
}

/**
 * Define a plugin. Validates the shape and returns it unchanged.
 *
 * This is deliberately thin: it exists so authoring is typed and so a malformed
 * default export fails loudly at module-eval time (a clearer error than the
 * host hitting `undefined.activate` later). It does no host work — the runtime
 * imports the returned object and calls `activate(ctx)` with the injected
 * context.
 *
 * @example
 * export default definePlugin({
 *   activate(ctx) {
 *     ctx.commands.register("my-command", () => ctx.ui.notify("hi"));
 *   },
 * });
 */
export function definePlugin(def: PluginDefinition): PluginDefinition {
  if (def === null || typeof def !== "object") {
    throw new TypeError("definePlugin: expected a plugin definition object");
  }
  if (typeof def.activate !== "function") {
    throw new TypeError("definePlugin: `activate` must be a function");
  }
  if (def.deactivate !== undefined && typeof def.deactivate !== "function") {
    throw new TypeError(
      "definePlugin: `deactivate` must be a function when provided",
    );
  }
  // Hand the definition to the host runtime. The outl engine injects
  // `globalThis.__outl_register` before evaluating the bundle, then calls
  // `activate(ctx)` with the real context. Absent in tooling/tests, so this is
  // a no-op there.
  const host = globalThis as {
    __outl_register?: (d: PluginDefinition) => void;
  };
  host.__outl_register?.(def);
  return def;
}

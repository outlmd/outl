# Page View Demo

An example outl plugin for plugin API 1.1: a page type with its own interactive view, a command that writes page properties, and a read-later hook.

It is the smallest demo of two capabilities:

- **`page-view`** — a page whose `type::` is `demo-card` opens as this plugin's view instead of the outline.
- **`capture:read-later`** — a link you saved to read later arrives already fetched and cleaned by the host, and the plugin files it as a page.

`slash-command` is declared too: the `bump` command is the thing the view's button runs, and it is also reachable from the palette.

## What it does

| Piece | What happens |
|---|---|
| View | A `demo-card` page shows its `count::`, its other properties and a **Bump** button. With `view:: text` on the page it returns the `text` kind instead, which is the only form the TUI and `outl plugin view` draw. |
| Button | The view posts `{ type: "outl:command", command: "bump", args: { page } }` to its parent. The host checks it, runs `bump`, applies the write and re-renders the view. |
| `bump` | Increments `count::` on a demo-card page with `ctx.page.setProp`. From the palette (no args) it picks the first demo-card page, from the view it uses `args.page`, and it only ever touches a page that really is a demo card. |
| `log-today` | Appends a line to today's journal with `ctx.page.appendTree(ctx.page.today(), …)`. The journal page exists once a client has opened it. |
| Read-later | Creates a `demo-card` page with `url::`, `title::`, `asset::` (the cleaned article under `assets/`) and `capture-id::`. If the fetch failed it still creates the page, with `url::` and an `error::` property. |

The read-later hook dedupes on `capture-id::` before it writes anything.
Delivery is at-least-once: if the host applies the writes and then fails to delete the capture file, the same capture arrives again, and the page must not be filed twice.

## Where it runs

`page-view` draws a sandboxed iframe on **desktop** and **mobile**, the `text` kind in the **TUI** (`g w`), and the `text` kind from `outl plugin view` on the CLI.
`capture:read-later` runs where the host fetches links: the desktop and mobile apps.
A build without the `read-later` cargo feature, such as the TUI, calls the hook with `error` set.

The plugin asks for no network permission and cannot make a request: the host does the fetch, and only for a link you captured.

## Layout

```
page-view-demo/
├── plugin.json     # manifest — commands, pageViews, capabilities
├── package.json    # build deps + SDK (not shipped)
├── tsconfig.json
├── src/index.ts    # entry — calls definePlugin(...)
├── index.js        # bundled output (IIFE)
└── README.md
```

## Build + install

```bash
bun install                                   # from the repo root, once
cd examples/page-view-demo && bun run build   # bundles src/index.ts → index.js (IIFE)

outl -w <workspace> plugin install ./examples/page-view-demo --yes
```

Then try it:

```bash
outl -w <workspace> page create my-card --content '[{"text":"first block"}]'
outl -w <workspace> page prop set my-card type=demo-card
outl -w <workspace> plugin run app.outl.examples.page-view-demo bump        # my-card: 1
outl -w <workspace> page prop set my-card view=text
outl -w <workspace> plugin view app.outl.examples.page-view-demo my-card    # the text view
outl -w <workspace> capture --read https://example.com/post                 # filed on the next drain
```

Open `my-card` in the desktop or mobile app to see the rich view and press **Bump**.

## License

MIT.

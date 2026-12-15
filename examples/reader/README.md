# Reader

An example outl plugin for plugin API 1.1: a read-later queue, a calm reader and highlights as blocks.

Articles you save with `outl capture --read <url>` become pages you read in a quiet column and mark up.
A highlight is an ordinary block (`> quote`, with an `at::` position), and a note is its child block.

The full page, with the data model, the commands and the keyboard, is [docs/plugin-examples/reader.md](../../docs/plugin-examples/reader.md).

## What it uses

| Capability                                      | For                                                                  |
| ----------------------------------------------- | -------------------------------------------------------------------- |
| `page-view`                                     | The reader (`type:: article`) and the queue (`type:: reading-queue`) |
| `capture:read-later`                            | Files the article the host fetched and cleaned                       |
| `slash-command`, `keybinding`, `toolbar-button` | The commands, `Ctrl+Shift+L` for `queue`, and a button               |

Permissions are `read-page`, `write-page`, `submit-op` and `storage:local`.
There is no network permission and no secret: the host does the fetch, and only for a link you saved.
The article text is read from its `assets/<sha256>.md` file with `ctx.assets.readText`.

## Layout

```
reader/
├── plugin.json         # manifest: commands, pageViews, keybinding, toolbar
├── package.json        # build deps + SDK (not shipped)
├── tsconfig.json
├── src/                # the plugin, one module per piece
├── test/               # tests (bun test)
├── scripts/gen-mock.ts # writes the reader views the ?mock=1 backend serves
├── demo-workspace/     # three fictional articles and a queue to try it on
├── index.js            # bundled output (IIFE)
└── README.md
```

## Build + install

```bash
bun install                           # from the repo root, once
cd examples/reader && bun run build   # bundles src/index.ts → index.js (IIFE)

outl -w <workspace> plugin install ./examples/reader --yes
```

## Try it

```bash
outl import logseq examples/reader/demo-workspace ~/reader-demo
outl -w ~/reader-demo plugin install ./examples/reader --yes
outl -w ~/reader-demo plugin view app.outl.examples.reader what-a-good-index-card-remembers
```

Open `~/reader-demo` in the desktop or mobile app, then open the **Reading queue** page.
To save a real link, run `outl -w ~/reader-demo capture --read https://example.com/post` and open the app.
See [demo-workspace/README.md](demo-workspace/README.md) for what the demo holds.

## Limits

- A view cannot open another page, so the queue shows each article's title and you open it from the sidebar or search.
- The reader's shortcuts live inside the view, not in `outl-shortcuts`.

## License

MIT.

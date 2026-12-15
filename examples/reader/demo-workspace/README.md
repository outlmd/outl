# Reader demo workspace

Three saved articles and a reading queue, so you can try the [Reader example](../../../docs/plugin-examples/reader.md) without saving a link first.
Every author, title and address in it is made up (`example.com`, `example.org`).

## What is in it

| File                                        | What it is                                                             |
| ------------------------------------------- | ---------------------------------------------------------------------- |
| `pages/reading-queue.md`                    | The queue page, `type:: reading-queue`                                 |
| `pages/a-small-case-for-slow-mail.md`       | An article nobody has opened, `reading:: unread`                       |
| `pages/notes-on-keeping-a-garden-ledger.md` | An article partly read, `reading:: reading` and `progress:: 40`        |
| `pages/what-a-good-index-card-remembers.md` | A finished article, `reading:: done`, with two highlights and one note |
| `journals/2026_12_14.md`                    | The one line the journal gets when an article is marked done           |
| `assets/<sha256>.md`                        | The article texts, each named by the SHA-256 of its own bytes          |

The article text lives only in `assets/`.
A page holds the properties and, for the finished one, the highlights: a `> quote` block with an `at::` position, and the note as its child block.
The first highlight (`at:: 3`) is paragraph 3 whole, and the second (`at:: 7:12-58`) is characters 12 to 58 of paragraph 7.

## Open it

The workspace is plain Markdown, the same shape as the one `scripts/screenshots` imports, so it goes in with the Logseq importer.
The first block of each article links its file as `../assets/<sha256>.md`, and the importer copies it to `assets/<sha256>.md`, which is the path `asset::` names.

```sh
outl import logseq examples/reader/demo-workspace ~/reader-demo
outl -w ~/reader-demo plugin install ./examples/reader --yes
outl -w ~/reader-demo plugin view app.outl.examples.reader what-a-good-index-card-remembers
```

Then open `~/reader-demo` in the desktop or mobile app and open **Reading queue**.

The file names in `assets/` are content hashes, so renaming or editing one breaks the `asset::` property that points at it.

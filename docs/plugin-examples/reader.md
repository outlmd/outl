# Reader

> **Capabilities:** `page-view`, `capture:read-later`, `slash-command`, `keybinding`, `toolbar-button` · [Source on GitHub](https://github.com/outlmd/outl/tree/main/examples/reader)

A read-later queue, a calm reader and highlights that are ordinary blocks.
A link you save becomes a page you read in a quiet column, and what you mark while reading stays in your outline.
It targets plugin API 1.1 (`"api": "^1.1"`) and is the larger companion of [Page View Demo](page-view-demo.md): use that one to learn each piece, and this one to see them hold together.

It needs a host from the same release as the rest of API 1.1, because it uses `ctx.assets.readText`, `TreeNode.props` and `PageViewPage.form` (no 1.1 tag exists yet).
On a host without `readText` the reader says so instead of failing: see [what the reader says when it cannot show an article](#when-the-article-cannot-be-shown).

## What it does

**Saves.**
`outl capture --read <url>` (or a share sheet that writes the record) saves a link.
The **host** fetches it and extracts the article, and the plugin's `ctx.capture.onReadLater` hook files an `article` page.
When the fetch failed the page is still created, with `url::` and `error::`, so the link is not lost.
The page body is one `[title](url)` line, written as a link only for an `http` or `https` URL; any other scheme writes the title alone.
The hook dedupes on `capture-id::`, because delivery is at-least-once (see [Plugin API → Read-later hook](../plugin-api.md#read-later-hook-api-11)).

**Reads.**
A page whose `type::` is `article` opens as a reader: the article laid out in a column with your theme, text size and width.
The text comes from the page's `asset::` file through `ctx.assets.readText` (see [Reading an asset](../plugin-api.md#reading-an-asset-api-11)), never from blocks.
If the file is not on this device yet, because a peer has not synced it, the view says so instead of showing an empty page.

### When the article cannot be shown

The reader tells three cases apart, each with its own calm line and never an error:

- **Not synced yet.**
  The file is absent, or the path was refused.
  The line says the article will show up once sync brings it over.
- **Could not be opened.**
  The file is here but over the 2 MiB cap or not UTF-8 text.
  The line suggests saving the link again.
- **Needs a newer outl.**
  The host has no `ctx.assets.readText`.
  The plugin checks `typeof ctx.assets?.readText === "function"` and asks the user to update outl.

**Highlights.**
Select a passage and press `h` to highlight it, and `n` to add a note to the highlight.
A highlight is a block on the article page whose text is `> quote` and that carries an `at::` position.
A note is a child block of the highlight.
They are ordinary blocks: they show in search, backlinks and the outline, and they converge between devices through the op log like any other edit.
The quote is the article's text, not yours, so outl markup inside it (`[[x]]`, `((blk-…))`, `#tag`, `![[page]]`, `!((blk-…))`, `[[@person]]`) is written inside a code span and never becomes a link, tag, reference or embed in your graph.
The dialect has no backslash escape, and a code span is the one form it leaves alone.
The reader shows the quote without the backticks, `at::` is measured on the original text, and a note you type keeps your markup.
Highlights saved before this are not rewritten.

**Queues.**
A page whose `type::` is `reading-queue` opens as the queue: every article grouped by `reading::`, with progress and an estimate of the minutes left.
The `queue` command (also `Ctrl+Shift+L` and the toolbar button) creates that page the first time and tells you where it is.

## Where it runs

| Client  | Reader and queue                                          | Save a link                                                                                                     |
| ------- | --------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------- |
| Desktop | Yes, a sandboxed iframe with a toggle back to the outline | Yes, the app drains the capture inbox                                                                           |
| Mobile  | Yes, the same iframe                                      | Yes, the app drains the inbox (the iOS share extension is a [follow-up](../mobile-capture.md#read-later-links)) |
| TUI     | The `text` form only (`g w`)                              | Yes, if the build has the `read-later` feature                                                                  |
| CLI     | `outl plugin view` prints the `text` form                 | `outl capture --read` only saves the link                                                                       |

The view is told which form the client wants through `PageViewPage.form`: `"rich"` on the GUI clients and `"text"` on the TUI and CLI.
See [Plugins → Capabilities per client](../plugins.md#capabilities-per-client) for the full matrix.

## The data model

An article is a page.
Its properties are the plugin's whole state about it.

| Property                        | Value                                                           | Written by                                 |
| ------------------------------- | --------------------------------------------------------------- | ------------------------------------------ |
| `type::`                        | `article`                                                       | the read-later hook                        |
| `reading::`                     | `unread`, `reading` or `done`. Never `status::`, which is yours | the hook (`unread`), `set-reading`, `done` |
| `url::`                         | the link you saved                                              | the hook                                   |
| `title::`, `author::`, `site::` | plain text from the extraction                                  | the hook                                   |
| `saved::`                       | journal slug of the day you saved it, such as `2026-12-08`      | the hook                                   |
| `asset::`                       | `assets/<sha256>.md`, the cleaned article                       | the hook                                   |
| `capture-id::`                  | the capture's ULID, the dedupe key                              | the hook                                   |
| `progress::`                    | `0` to `100`                                                    | the hook (`0`), `progress`                 |
| `words::`                       | word count, when the capture had one                            | the hook                                   |
| `error::`                       | why the fetch failed                                            | the hook                                   |

`progress::` is written at most every 10 points, and when you leave the article or finish it, so reading does not write an op for every scroll.

The article text stays in the content-addressed asset and never becomes blocks.
A 4,000-word article as blocks is tens of kilobytes of ops on every device, forever, and the log cannot forget them ([RFC 0723](../rfcs/0723-plugin-api-1-1.md)).

### A highlight

```markdown
- > the cards that survive are the ones that argue
  at:: 7:12-58
  - A good test for my own notes.
```

`at::` says where in the article the quote sits:

| `at::`      | Meaning                                 |
| ----------- | --------------------------------------- |
| `12`        | The whole of paragraph 12               |
| `12:40-118` | Characters 40 up to 118 of paragraph 12 |

Paragraphs are the block-level elements of the rendered Markdown, counted from 0 in order: headings, paragraphs, list items and code blocks, with a quote counted as the paragraphs inside it.
Offsets are UTF-16 code units of the paragraph's rendered text, the unit `String.slice` and a DOM selection use.
A value that does not parse is not a highlight and is ignored, never an error.

The journal gets one block when you mark an article done, and nothing before that: `Finished reading [[slug]] (2 highlights)`, with the link going to the article page.
Replaying the command, or going from done back to reading and to done again on the same day, does not add a second line.

## The commands

The view drives every one of these through the [bridge](../plugin-api.md#the-bridge), so each is declared in `contributes.commands`, and each is also in the palette.
A handler never trusts `args`: it validates the page, the state, the position and the text, and a refusal notifies and writes nothing.

| Command            | What it does                                                                                      |
| ------------------ | ------------------------------------------------------------------------------------------------- |
| `queue`            | Creates the `reading-queue` page if it does not exist and says where to find it                   |
| `read-later`       | Says how to save a link: Reader never fetches pages itself                                        |
| `set-reading`      | Sets `reading::` on an article (`unread`, `reading` or `done`)                                    |
| `progress`         | Records reading progress (`value`, and `final` when you leave or finish), at most every 10 points |
| `done`             | Marks an article done and adds the one journal line                                               |
| `highlight`        | Adds a highlight block with its `at::`                                                            |
| `note`             | Adds a note as a child block of a highlight                                                       |
| `remove-highlight` | Moves a highlight to the trash                                                                    |
| `prefs`            | Sets theme (`auto`, `light`, `dark`, `sepia`), text size and column width                         |

Preferences are device-local: they live in `ctx.storage` and never enter the op log, so a phone can read bigger than a desktop.

## Keyboard

The shortcuts are handled inside the view's frame, so they work while the reader has focus.
They are not in the `outl-shortcuts` catalog.

| Where    | Key                      | Action                                                             |
| -------- | ------------------------ | ------------------------------------------------------------------ |
| Reader   | `j` / `k`, or the arrows | Next or previous paragraph                                         |
| Reader   | `h`                      | Highlight the selection, or the paragraph when nothing is selected |
| Reader   | `n`                      | Add a note to the highlight                                        |
| Reader   | `d`                      | Mark done                                                          |
| Reader   | `u`                      | Mark unread                                                        |
| Reader   | `+` / `-`                | Larger or smaller text                                             |
| Reader   | `?`                      | Show this sheet                                                    |
| Queue    | `j` / `k`                | Move down or up                                                    |
| Queue    | `r`                      | Mark the row reading                                               |
| Queue    | `d`                      | Mark the row done                                                  |
| Queue    | `u`                      | Mark the row unread                                                |
| Anywhere | `Ctrl+Shift+L`           | Run `queue`                                                        |

## Try it

The repo ships a small workspace to try it on: three fictional articles (unread, half read and finished with two highlights and a note) and a queue page.
See [`examples/reader/demo-workspace`](https://github.com/outlmd/outl/tree/main/examples/reader/demo-workspace) for what is in it.

```sh
outl import logseq examples/reader/demo-workspace ~/reader-demo
outl -w ~/reader-demo plugin install ./examples/reader --yes
outl -w ~/reader-demo plugin view app.outl.examples.reader what-a-good-index-card-remembers
```

Open `~/reader-demo` in the desktop or mobile app, then open the **Reading queue** page or press `Ctrl+Shift+L`.
To save a real link, run `outl -w ~/reader-demo capture --read https://example.com/post` and open the app: the next drain files the page.

## Manifest

- **`api`**: `^1.1`.
- **`capabilities`**: `page-view`, `capture:read-later`, `slash-command`, `keybinding`, `toolbar-button`.
- **`permissions`**: `read-page`, `write-page`, `submit-op`, `storage:local`.
  `read-page` is also what gates `ctx.assets.readText`.
  There is no `network:` permission, and there is no `secrets`.
- **`contributes.pageViews`**: `article` and `reading-queue`.
- **`contributes.keybindings`**: `Ctrl+Shift+L` runs `queue`.

## Security notes

- **No network, no secrets.**
  The plugin cannot make a request.
  The host fetches the link you saved, under the address rules in [Plugins → What read-later fetches](../plugins.md#what-read-later-fetches).
- **The view is sandboxed.**
  It is an iframe with `sandbox="allow-scripts"` and no `allow-same-origin`, under a Content-Security-Policy that blocks every load.
  Everything the page asks for goes through the bridge, which runs only a command the manifest declares.
- **Everything saved is escaped.**
  A title, an author, a site and the article text come from a web page someone else wrote.
  They are escaped before they reach the document, and the article's Markdown is rendered by the plugin's own small renderer, which never passes raw HTML through.
- **`args` is untrusted input.**
  A message from the frame is validated like a request body, and a command only touches a page that really is an article.
- **One file can be read.**
  `ctx.assets.readText` accepts only `assets/<64 lowercase hex>.md`, refuses traversal and symlinks (the file is opened without following one) and anything but a regular file, and caps the size at 2 MiB.
  The plugin cannot read any other file.

## Open items

- **A view cannot open a page.**
  `ctx.page.open` and an `outl:open` bridge message are not part of API 1.1, so the queue shows each article's title as the place to open and says to open it from the sidebar or search.
  Adding navigation needs a per-client verdict ([invariant 12](https://github.com/outlmd/outl/blob/main/CLAUDE.md)) and a change to the desktop and mobile mounts.
- **Progress syncs only while the app runs.**
  There is no app-closed progress sync, and the reading position does not follow you between devices until the op reaches them.
- **There is no `reading` fence.**
  A content transformer runs against an empty read model, so a fence that lists the queue could never see a page.
  It needs the host to hand transformers a read model, and that costs a full read per fence render on every client, so it is left for its own issue.
- **The reader shortcuts live in the frame.**
  They are not in `outl-shortcuts`, so they cannot be rebound and are absent from the generated parity page.

The API behind each piece is in [Plugin API](../plugin-api.md), and the reasoning is in [RFC 0723](../rfcs/0723-plugin-api-1-1.md).

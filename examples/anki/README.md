# Anki

An example outl plugin that turns `#card` blocks into Anki notes.
outl is the source: you write cards as blocks, and a sync creates or updates the notes in the Anki desktop app through the [AnkiConnect](https://ankiweb.net/shared/info/2055492159) add-on.
A later sync updates the same note, so its review history stays.

How it is built, and why, is in [docs/plugin-examples/anki.md](../../docs/plugin-examples/anki.md).

## Before you start

- Anki desktop, open, on the same computer as outl.
- The AnkiConnect add-on: in Anki, **Tools → Add-ons → Get Add-ons**, code `2055492159`, then restart Anki.
- The names of your Basic and Cloze note types, when Anki does not call them that: most languages translate them, see [Settings](#settings).

## Install

```bash
bun install                         # from the repo root, once
cd examples/anki && bun run build   # bundles src/index.ts → index.js (IIFE)

outl -w <workspace> plugin install ./examples/anki --yes
```

`index.js` ships in the repo, so the build is only for a change to `src/`.

## Permissions

| Permission | For |
|---|---|
| `read-page` | Reading the `#card` blocks, their children and the page's `anki-deck::` |
| `write-page`, `submit-op` | Saving `anki-id::` on a card's block, and nothing else |
| `network:127.0.0.1` | AnkiConnect at `http://127.0.0.1:8765` on this computer. No other host is reachable |

## Write a card

```markdown
title:: Rust
anki-deck:: Lang::Rust

- What does `Vec<T>` own? #card
  - Its heap buffer
  - Its length and capacity
- The capital of {{c1::Korea}} is ==Seoul== #card
```

| In outl | In Anki |
|---|---|
| The block's text | The first field: Front, or Text on a cloze |
| Its children | The second field: Back, or Back Extra on a cloze |
| `{{c1::text}}` or `{{c1::text::hint}}` in the block | A cloze with that number |
| `==text==` in the block | A cloze with the next free number, counting up from the highest one you wrote |
| `anki-deck:: Lang::Rust` on the page | The deck, for every card on the page |
| `#card/lang/rust` | The deck `lang::rust`, when the page has no `anki-deck::` |
| Neither | The default deck, `outl` |

The card tag and the properties never reach the note.
A block with nothing but the tag is skipped, and so is every block on a [template](../../docs/templates.md) page.
Every note ends with a link to its page in outl (`outl://page/<slug>`).

## Sync

Run **Anki: sync cards** from the slash menu or the palette, or from a terminal:

```bash
outl -w <workspace> plugin run app.outl.examples.anki anki-sync
```

```text
[log] Anki: 2 added
Anki: 2 added
Applied 2 change(s).
```

The same command also runs every 15 minutes while outl is open.
The first sync writes `anki-id:: <note id>` on each block.
Keep that line: it is how the next sync finds the note.

A sync only creates notes and replaces their first two fields.
It never deletes a note, moves a card to another deck, or touches a schedule.
Tags and other fields you fill in Anki stay.

## Settings

| Setting | Default | Change it when |
|---|---|---|
| `defaultDeck` | `outl` | You want cards without a deck somewhere else |
| `basicNoteType` | `Basic` | Yours has another name. **Tools → Manage Note Types** lists it: `基本` in Japanese, `Einfach` in German, still `Basic` in Korean |
| `clozeNoteType` | `Cloze` | The same, for clozes |

```bash
outl -w <workspace> plugin config set app.outl.examples.anki basicNoteType 基本
outl -w <workspace> plugin config set app.outl.examples.anki clozeNoteType 穴埋め問題
```

## Troubleshooting

The desktop app shows only the summary of a sync.
Run it from a terminal to see a line per card.

| You see | Cause | Fix |
|---|---|---|
| Nothing, or `Anki is not reachable, sync skipped` in the terminal | Anki is closed, or AnkiConnect is not installed | Open Anki and sync again |
| `model was not found: Basic` | Your Anki has another name for the note type | Set `basicNoteType` or `clozeNoteType` |
| `note … is a "Basic" note and this card needs "Cloze"` | You added or removed a cloze after the first sync | In Anki, select the note and use **Notes → Change Note Type**, then sync |
| `note … is not in the open Anki profile` | The note was deleted, or another profile is open | Open the right profile, or remove `anki-id::` from the block to create the note again |
| `another block has the same anki-id` | A block was copied together with its property | Remove `anki-id::` from the copy |
| `cannot create note because it is a duplicate` | Another note of that type has the same first field | Reword one of them. If it is the old note of a card you typed again, put its id on the block as `anki-id::` |
| `valid api key must be provided` | AnkiConnect has an `apiKey` set | Not supported yet: clear the key in the add-on's config |

## Limits

- **The order of children is not guaranteed.**
  The plugin API does not tell a plugin where a block sits among its siblings, so children are sorted by block id.
  That is the page order for lines you typed one after the other.
  It can differ after you move, import or paste blocks.
- Markdown other than clozes, line breaks and fenced code is sent as you typed it: `**bold**` arrives with its asterisks, and an image is not uploaded.
- A new `==highlight==` before an old one takes its number, and the old one's review history with it.
  Write `{{c1::…}}` when you plan to add more.
- Changing the deck in outl does not move a card that Anki already has.
- A block that loses its `#card` tag keeps its note in Anki.
- A link to a page whose name is not ASCII (`outl://page/한국어`) may not open: outl does not decode it when the system hands it over percent-encoded.
- The phone is out of reach: there, `127.0.0.1` is the phone itself.
- A sync writes for 30 seconds at most and the next one goes on from there, so a first sync of many cards can take a few runs.
- A deck is created before its first card, so a card that Anki refuses can leave an empty deck.

## Check it against a real Anki

The tests use a fake AnkiConnect.
This checks the real one, in an empty outl workspace and an Anki folder of its own, so your collection is not involved.
It passed on Linux with Anki 26.11 and AnkiConnect 26.12.7.0 and 25.11.2.0, except step 6, which was not tried.

1. Quit Anki.
   Start it with a throwaway folder: `anki -b ~/anki-outl-test`.
   Anki's manual has the full path of `anki` per system, under [startup options](https://docs.ankiweb.net/files.html#startup-options).
   Check that the deck list is empty, then install AnkiConnect in it and start it the same way again.
2. Make a workspace with one card, and sync it:

   ```bash
   outl init ~/outl-anki-test
   outl -w ~/outl-anki-test plugin install ./examples/anki --yes
   outl -w ~/outl-anki-test page create anki-test \
     --content '[{"text":"Where does outl keep notes? #card","children":[{"text":"In a database"}]}]'
   outl -w ~/outl-anki-test plugin run app.outl.examples.anki anki-sync
   outl -w ~/outl-anki-test page render anki-test
   ```

   Expect `1 added`, and an `anki-id::` under the block.
3. In Anki, study the `outl` deck and answer the card with **Good**.
4. Save what Anki knows about it. `NOTE` is the number from `anki-id::`:

   ```bash
   NOTE=<anki-id>
   ask() { curl -s http://127.0.0.1:8765 -d "{\"action\":\"$1\",\"version\":6,\"params\":$2}"; echo; }
   snapshot() {
     ask findCards '{"query":"deck:*"}'
     CARDS=$(ask findCards "{\"query\":\"nid:$NOTE\"}" | sed 's/.*\[\(.*\)\].*/\1/')
     ask getReviewsOfCards "{\"cards\":[$CARDS]}"
     ask getIntervals "{\"cards\":[$CARDS]}"
   }
   snapshot > before.txt
   ```

5. Change the answer in outl and sync again:

   ```bash
   outl -w ~/outl-anki-test search "In a database" --in=blocks --json   # shows the block id
   outl -w ~/outl-anki-test block update <block-id> --text "In Markdown files"
   outl -w ~/outl-anki-test plugin run app.outl.examples.anki anki-sync
   snapshot > after.txt
   diff before.txt after.txt && echo "same cards, same reviews"
   ```

   Expect `1 updated`, no difference between the two files, the same `anki-id::`, and the new answer on the card in Anki.
6. Click the link at the bottom of the card and check that outl opens the page.
   That needs the installed desktop app, not a build from source.
7. Run the sync once more and expect `1 unchanged`.
   Quit Anki, run it again and expect `Anki is not reachable, sync skipped`.
8. Delete `~/anki-outl-test` and `~/outl-anki-test`.

## Layout

```
anki/
├── plugin.json         # manifest: the command, the timer, the permissions
├── config.schema.json  # default deck and note type names
├── package.json        # build deps + SDK (not shipped)
├── tsconfig.json
├── src/
│   ├── index.ts        # wiring, and the lock against overlapping runs
│   ├── props.ts        # property keys and config
│   ├── cards.ts        # workspace → cards: which blocks, which children, which deck
│   ├── markup.ts       # block text → field HTML: tags, clozes, escaping
│   ├── anki.ts         # the AnkiConnect client
│   └── sync.ts         # what to create, update, link again or report
├── test/               # bun test, with a fake host and a fake AnkiConnect
├── index.js            # bundled output (IIFE)
└── README.md
```

## License

MIT.

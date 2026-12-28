# Anki

> **Capabilities:** `slash-command` + `timer` + `config-schema`, with the `network:127.0.0.1` permission · [Source on GitHub](https://github.com/outlmd/outl/tree/main/examples/anki)

Turns `#card` blocks into notes in the Anki desktop app, through the AnkiConnect add-on.
outl is the source, and nothing comes back from Anki but the note's id.

[Its README](https://github.com/outlmd/outl/tree/main/examples/anki#readme) is the user-facing documentation: how to write a card, the settings, troubleshooting and the limits.
This page is why it is built the way it is.
Use it as the template for a plugin that keeps records in another app in step with blocks.

## What it demonstrates

**One command, two ways in.**
`contributes.timers` names the same `anki-sync` command the slash menu lists.
The handler gets no argument that tells the two apart, so it behaves the same for both.
It logs every line, and shows a toast only when a run changed something or needs the user, because the TUI shows the toasts of a timer run too.

**A write in two places, and either one can be lost.**
The plugin creates a note, then saves its id on the block with `ctx.blocks.setProp`.
Between the two, the reply can time out, the turn can be stopped, or the host can skip the write because the user edited the block.
A plugin that trusts `anki-id::` alone creates the note again on the next run.
So each side carries the other's id: the block has `anki-id::`, and the note's link to outl has the block id in a `data-outl-block` attribute.
Before it creates anything, a run asks Anki for the notes with that attribute and links the one it finds.
Nothing is kept in `ctx.storage`, so there is no third copy to disagree with the other two.

**When it is not sure, it stops.**
A note that is gone, two blocks with one id, two notes for one block, a note of the wrong type: each has a fix that throws away a review history if the guess is wrong.
Copy a card with its `anki-id::` and reword the copy: taking the note over would put one question's reviews on another.
The plugin changes neither side and says what to do.
A sync never deletes, and `test/fake-anki.ts` refuses every action the plugin does not need, so a change that starts using one fails the tests.

**A failure ends the run or ends the card.**
`ctx.net.fetch` returns a refusal instead of throwing, a success can be an HTTP error, and AnkiConnect answers HTTP 200 with an `error` inside.
`src/anki.ts` checks each layer and sorts them in two: nobody useful is listening, so the run stops after one request, or Anki refused one card, so the next card goes on.
Nothing is sent twice in a run. The next run is the retry.

**Send what the other side will store.**
Anki composes Unicode when it saves a note.
Text typed on a Mac can arrive decomposed (`한` as three characters), and comparing that with what Anki stored finds a difference on every sync, forever.
`storedForm` applies Anki's rules before the comparison.

**A long run gives the thread back.**
One thread runs every plugin, and the TUI waits for a command to end.
A run writes for 30 seconds at most and leaves the rest to the next one, well inside the host's [120-second budget](../plugin-api.md#limits).
The lock against overlapping runs is a safeguard, since today's host ends one turn before it starts the next.
It expires with that budget, because a turn the host stops never reaches its `finally`.

**`query` has no order.**
`ctx.blocks.query` returns blocks in no particular order, and a `Block` has no position.
The plugin sorts by id, so a card reads the same on every run, but that is not always the order on the page.
See the [limits](https://github.com/outlmd/outl/tree/main/examples/anki#limits).

## Where it runs

| Client | Verdict |
|---|---|
| Desktop | Works: the command and the timer. A manual run shows the summary, and the lines per card are not shown |
| TUI | Works: the command and the timer. The screen waits while a sync runs, and a timer run shows its toast |
| CLI | Works differently: `outl plugin run` runs the command and prints every line. There is no timer |
| Mobile | Not available: `127.0.0.1` is the phone, and AnkiConnect runs on the desktop. A run ends after one refused request |

## Try it

```sh
outl -w <workspace> plugin install ./examples/anki --yes
outl -w <workspace> plugin run app.outl.examples.anki anki-sync
```

With Anki closed, that prints one line and changes nothing:

```text
[log] Anki is not reachable, sync skipped (notesInfo: error sending request for url (http://127.0.0.1:8765/): client error (Connect): tcp connect error: Connection refused (os error 111))
Applied 0 change(s).
```

The tests use a fake host and a fake AnkiConnect.
The README has a [checklist for a real Anki](https://github.com/outlmd/outl/tree/main/examples/anki#check-it-against-a-real-anki) in a throwaway profile, and says which versions it passed on.

## Related

- [Plugin API → Bootstrap and timers](../plugin-api.md#bootstrap-and-timers)
- [Plugin API → Rejected writes](../plugin-api.md#rejected-writes-api-12), the host's own answer to a write that did not land
- [Excalidraw](excalidraw.md), for a network plugin with a secret and a cache

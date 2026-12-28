import { afterEach, describe, expect, setSystemTime, test } from "bun:test";
import type { Block } from "@outl/plugin-sdk";
import { RUN_BUDGET_MS } from "../src/sync";
import { FakeAnki } from "./fake-anki";
import { block, FakeHost, page, REFUSED, type Reply } from "./fake-ctx";

const card = (): Block[] => [
  block("a", "What is ownership? #card"),
  block("b", "One owner per value", { parent: "a" }),
];

function setup(blocks = card(), pages = [page("notes")]) {
  const anki = new FakeAnki();
  return { anki, host: new FakeHost(blocks, anki, pages) };
}

/** The requests that change the collection. */
const writes = (anki: FakeAnki) =>
  anki.requests
    .map((r) => r.action)
    .filter((a) => !["notesInfo", "findNotes", "modelFieldNames"].includes(a));

afterEach(() => void setSystemTime());

describe("one card over its life", () => {
  test("created once, untouched when nothing changed, updated in place after an edit", async () => {
    const { anki, host } = setup();

    await host.sync();
    const { id, cards } = anki.only();
    expect(anki.sent("addNote")).toHaveLength(1);
    expect(anki.sent("addNote")[0]!.note).toEqual({
      deckName: "outl",
      modelName: "Basic",
      fields: {
        Front: "What is ownership?",
        Back: `<div>One owner per value</div><div><a href="outl://page/notes" data-outl-block="a">notes</a></div>`,
      },
      options: { allowDuplicate: false },
    });
    expect(host.block("a").props).toEqual({ "anki-id": String(id) });
    expect(host.block("a").props?.["anki-id"]).not.toBe(String(cards[0]!.id));
    expect(host.notes).toEqual(["Anki: 1 added"]);

    // The user studies the card.
    Object.assign(anki.only().cards[0]!, { reps: 7, due: 42 });
    const studied = structuredClone(anki.only().cards);

    anki.requests = [];
    await host.sync();
    expect(anki.requests.map((r) => r.action)).toEqual(["notesInfo"]);
    expect(host.logs.at(-1)).toBe("Anki: 1 unchanged");
    expect(host.notes).toHaveLength(1);

    host.block("b").text = "Exactly one owner";
    anki.requests = [];
    await host.sync();
    expect(writes(anki)).toEqual(["updateNoteFields"]);
    expect(anki.sent("updateNoteFields")[0]!.note.id).toBe(id);
    expect(Object.keys(anki.sent("updateNoteFields")[0]!.note.fields)).toEqual(["Back"]);
    expect(anki.only()).toMatchObject({ id, cards: studied });
    expect(anki.only().fields.Back).toStartWith("<div>Exactly one owner</div>");
    expect(host.block("a").props).toEqual({ "anki-id": String(id) });
  });

  test("Hangul and Japanese typed decomposed do not look like an edit", async () => {
    const { anki, host } = setup([
      block("a", "한글 #card".normalize("NFD")),
      block("b", "が ぱ".normalize("NFD"), { parent: "a" }),
    ]);
    await host.sync();
    expect(anki.only().fields.Front).toBe("한글");
    anki.requests = [];
    await host.sync();
    expect(writes(anki)).toEqual([]);
  });

  test("fields the user keeps in Anki are left alone", async () => {
    const { anki, host } = setup();
    anki.models.set("Basic", ["Front", "Back", "Mnemonic"]);
    await host.sync();
    Object.assign(anki.only(), { tags: ["exam"] });
    anki.only().fields.Mnemonic = "mine";
    host.block("a").text = "Who owns a value? #card";
    await host.sync();
    expect(anki.only()).toMatchObject({
      tags: ["exam"],
      fields: { Front: "Who owns a value?", Mnemonic: "mine" },
    });
  });
});

describe("note types and decks", () => {
  test("a cloze goes to Text and Back Extra of Cloze", async () => {
    const { anki, host } = setup([
      block("a", "The capital of {{c1::Korea}} is ==Seoul== #card"),
      block("b", "since 1394", { parent: "a" }),
    ]);
    await host.sync();
    expect(anki.only().modelName).toBe("Cloze");
    expect(anki.only().fields.Text).toBe("The capital of {{c1::Korea}} is {{c2::Seoul}}");
    expect(anki.only().fields["Back Extra"]).toStartWith("<div>since 1394</div>");
  });

  test("a translated Anki works with the configured names", async () => {
    const { anki, host } = setup();
    anki.models = new Map([["基本", ["表面", "裏面"]]]);
    host.config = { basicNoteType: "基本", defaultDeck: "공부" };
    await host.sync();
    expect(anki.only()).toMatchObject({ modelName: "基本", deckName: "공부" });
    expect(anki.only().fields["表面"]).toBe("What is ownership?");
  });

  test("a blank or mistyped setting falls back to the default", async () => {
    const { anki, host } = setup();
    host.config = { basicNoteType: " ", defaultDeck: 3 };
    await host.sync();
    expect(anki.only()).toMatchObject({ modelName: "Basic", deckName: "outl" });
  });

  test("a note type is the same in any case, as it is in Anki", async () => {
    const { anki, host } = setup();
    host.config = { basicNoteType: "basic" };
    await host.sync();
    host.block("b").text = "edited";
    await host.sync();
    expect(host.notes).toEqual(["Anki: 1 added", "Anki: 1 updated"]);
    expect(anki.only().modelName).toBe("Basic");
  });

  test("a note type with one field cannot hold a card", async () => {
    const { anki, host } = setup();
    anki.models.set("Basic", ["Front"]);
    await host.sync();
    expect(writes(anki)).toEqual([]);
    expect(host.logs[0]).toContain('note type "Basic" needs two fields');
  });

  test("a missing note type is asked for once and every card is reported", async () => {
    const { anki, host } = setup([block("a", "one #card"), block("b", "two #card")]);
    anki.models.clear();
    await host.sync();
    expect(anki.sent("modelFieldNames")).toHaveLength(1);
    expect(writes(anki)).toEqual([]);
    expect(host.logs.filter((l) => l.includes("model was not found: Basic"))).toHaveLength(2);
  });

  test("each deck is created once, before its first note", async () => {
    const { anki, host } = setup(
      [
        block("a", "one #card/rust"),
        block("b", "two #card/rust"),
        block("c", "three #card/rust", { page: "work" }),
      ],
      [page("notes"), page("work", { "anki-deck": "Work::Rust" })],
    );
    await host.sync();
    expect(writes(anki)).toEqual(["createDeck", "addNote", "addNote", "createDeck", "addNote"]);
    expect([...anki.notes.values()].map((n) => n.deckName)).toEqual([
      "rust",
      "rust",
      "Work::Rust",
    ]);
  });
});

describe("the request", () => {
  test("a JSON POST to the one approved address, with a timeout", async () => {
    const { host } = setup();
    await host.sync();
    for (const { url, opts } of host.sent) {
      expect(url).toBe("http://127.0.0.1:8765");
      expect(opts).toMatchObject({
        method: "POST",
        headers: { "Content-Type": "application/json" },
        timeoutMs: 10_000,
      });
      expect(JSON.parse(opts.body!)).toMatchObject({ version: 6 });
    }
    expect(host.sent.length).toBeGreaterThan(0);
  });
});

describe("Anki is not there", () => {
  test.each<[string, Reply]>([
    ["connection refused", REFUSED],
    ["HTTP 500", { ok: false, status: 500 }],
    ["the reply is not JSON", { ok: true, status: 200, body: "<html>" }],
    ["the reply is not from AnkiConnect", { ok: true, status: 200, body: "[1]" }],
  ])("%s: one request, one log line, no toast", async (reason, reply) => {
    const { host } = setup([...card(), block("c", "another #card")]);
    host.net = () => reply;
    await host.sync();
    expect(host.sent).toHaveLength(1);
    expect(host.logs).toHaveLength(1);
    expect(host.logs[0]).toContain("Anki is not reachable");
    expect(host.logs[0]).toContain(reason);
    expect(host.notes).toEqual([]);
    expect(host.block("a").props).toBeUndefined();
  });

  test("no cards, no request", async () => {
    const { host } = setup([block("a", "just a note")]);
    await host.sync();
    expect(host.sent).toEqual([]);
  });

  test("it goes away in the middle: the run stops and keeps what it has", async () => {
    const { anki, host } = setup(["a", "b", "c"].map((id) => block(id, `${id} #card`)));
    host.net = (action, answer) =>
      action === "addNote" && anki.notes.size === 1 ? REFUSED : answer();
    await host.sync();
    expect(host.block("a").props).toEqual({ "anki-id": String(anki.only().id) });
    expect(host.sent).toHaveLength(anki.requests.length + 1);
    expect(host.logs.at(-1)).toBe("Anki: 1 added, 2 left for the next sync");

    host.net = (_, answer) => answer();
    await host.sync();
    expect(anki.notes.size).toBe(3);
  });

  test("a refusal inside HTTP 200 stops a read, and says why", async () => {
    const { host } = setup();
    host.net = () => ({
      ok: true,
      status: 200,
      body: JSON.stringify({ result: null, error: "valid api key must be provided" }),
    });
    await host.sync();
    expect(host.sent).toHaveLength(1);
    expect(host.notes).toEqual([
      "Anki refused the sync: findNotes: valid api key must be provided",
    ]);
  });
});

describe("a write that did not land", () => {
  test("the reply to addNote is lost: the next run links that note", async () => {
    const { anki, host } = setup();
    host.net = (action, answer) => {
      const reply = answer();
      return action === "addNote" ? { ok: false, status: 0, error: "timed out" } : reply;
    };
    await host.sync();
    expect(anki.notes.size).toBe(1);
    expect(host.block("a").props).toBeUndefined();

    host.net = (_, answer) => answer();
    await host.sync();
    expect(anki.sent("addNote")).toHaveLength(1);
    expect(host.block("a").props).toEqual({ "anki-id": String(anki.only().id) });
    expect(host.notes.at(-1)).toBe("Anki: 1 relinked");
  });

  test("the id is not saved on the block: the next run links the note, edits included", async () => {
    const { anki, host } = setup();
    host.skipWrites = true;
    await host.sync();
    expect(host.block("a").props).toBeUndefined();

    host.skipWrites = false;
    host.block("b").text = "edited meanwhile";
    await host.sync();
    expect(anki.sent("addNote")).toHaveLength(1);
    expect(anki.only().fields.Back).toStartWith("<div>edited meanwhile</div>");
    expect(host.block("a").props).toEqual({ "anki-id": String(anki.only().id) });
  });
});

describe("messages", () => {
  test("a long title is cut between characters", async () => {
    const { host } = setup([block("a", `${"🦀".repeat(60)} #card`, { props: { "anki-id": "7" } })]);
    await host.sync();
    expect(host.logs[0]).toContain(`"${"🦀".repeat(40)}…" on notes`);
  });
});

describe("left alone and reported", () => {
  async function reported(host: FakeHost, anki: FakeAnki, reason: string) {
    anki.requests = [];
    const before = structuredClone([...anki.notes]);
    const props = structuredClone(host.block("a").props);
    await host.sync();
    expect(writes(anki)).toEqual([]);
    expect([...anki.notes]).toEqual(before);
    expect(host.block("a").props).toEqual(props);
    expect(host.logs.join("\n")).toContain(reason);
    expect(host.notes.at(-1)).toContain("to check");
  }

  test("the note is gone from Anki, until the user removes the id", async () => {
    const { anki, host } = setup();
    await host.sync();
    anki.notes.clear();
    await reported(host, anki, "is not in the open Anki profile");

    host.block("a").props = {};
    await host.sync();
    expect(anki.notes.size).toBe(1);
  });

  test("a stale id whose note is there under another id is linked again", async () => {
    const { anki, host } = setup();
    await host.sync();
    host.block("a").props = { "anki-id": "1234567890123" };
    await host.sync();
    expect(anki.sent("addNote")).toHaveLength(1);
    expect(host.block("a").props).toEqual({ "anki-id": String(anki.only().id) });
  });

  test("an id that is not a number", async () => {
    const { anki, host } = setup([block("a", "q #card", { props: { "anki-id": "abc" } })]);
    await reported(host, anki, "note abc is not in");
  });

  test("the card became a cloze and the note is Basic", async () => {
    const { anki, host } = setup();
    await host.sync();
    host.block("a").text = "What is ==ownership==? #card";
    await reported(host, anki, 'is a "Basic" note and this card needs "Cloze"');
  });

  test("a copied block carries the id of the original", async () => {
    const { anki, host } = setup();
    await host.sync();
    host.blocks.push(block("z", "a copy #card", { props: { ...host.block("a").props } }));
    await reported(host, anki, "another block has the same anki-id");

    // The original keeps syncing.
    host.block("b").text = "still mine";
    await host.sync();
    expect(anki.only().fields.Back).toStartWith("<div>still mine</div>");
  });

  test("a block that came back with a new id keeps its note", async () => {
    // An external edit can turn a line into a new block with the old property.
    const { anki, host } = setup();
    await host.sync();
    const { id } = anki.only();
    host.blocks = [block("n", "What is ownership? #card", { props: host.block("a").props })];
    await host.sync();
    expect(anki.only().id).toBe(id);
    expect(anki.only().fields.Back).toContain('data-outl-block="n"');
  });

  test("an answer without a note id is not saved", async () => {
    const { host } = setup();
    host.net = (action, answer) =>
      action === "addNote"
        ? { ok: true, status: 200, body: JSON.stringify({ result: null, error: null }) }
        : answer();
    await host.sync();
    expect(host.block("a").props).toBeUndefined();
    expect(host.logs[0]).toContain("no note id in the reply");
  });

  test("a copy does not take the note over when the original stops being a card", async () => {
    const { anki, host } = setup();
    await host.sync();
    host.blocks.push(block("z", "a new question #card", { props: { ...host.block("a").props } }));
    host.block("a").text = "What is ownership?";
    anki.requests = [];
    await host.sync();
    expect(writes(anki)).toEqual([]);
    expect(anki.only().fields.Front).toBe("What is ownership?");
    expect(host.logs.join("\n")).toContain("another block has the same anki-id");
  });

  test.each([
    ["in the trash", ""],
    ["on a page that is gone", "old"],
  ])("a card moved by copy and paste keeps its note when the original is %s", async (_, where) => {
    const { anki, host } = setup();
    await host.sync();
    const { id } = anki.only();
    host.blocks.push(block("z", "What is ownership? #card", { props: { ...host.block("a").props } }));
    host.block("a").page = where;
    await host.sync();
    expect(anki.only().id).toBe(id);
    expect(anki.only().fields.Back).toContain('data-outl-block="z"');
  });

  test("two copies and no original: neither gets the note", async () => {
    const { anki, host } = setup();
    await host.sync();
    const { props } = host.block("a");
    host.blocks = ["a", "y", "z"].map((id) => block(id, `${id} #card`, { props: { ...props } }));
    host.block("a").page = "";
    await host.sync();
    expect(host.logs.filter((l) => l.includes("another block has the same anki-id"))).toHaveLength(2);
    expect(anki.only().fields.Front).toBe("What is ownership?");
  });

  test("moving the id by hand moves the note", async () => {
    const { anki, host } = setup();
    await host.sync();
    host.blocks.push(block("z", "a better question #card", { props: host.block("a").props }));
    Object.assign(host.block("a"), { text: "What is ownership?", props: {} });
    await host.sync();
    expect(anki.only().fields.Front).toBe("a better question");
  });

  test("two notes point at one block", async () => {
    const { anki, host } = setup();
    await host.sync();
    const note = anki.only();
    anki.notes.set(9, { ...structuredClone(note), id: 9 });
    host.block("a").props = {};
    await reported(host, anki, "2 notes in Anki come from this block");
  });

  test("Anki refuses one card and the others still sync", async () => {
    const { anki, host } = setup([
      block("a", "same #card"),
      block("b", "same #card"),
      block("c", "other #card"),
    ]);
    await host.sync();
    expect(anki.sent("addNote")).toHaveLength(3);
    expect(anki.notes.size).toBe(2);
    expect(host.block("b").props).toBeUndefined();
    expect(host.notes).toEqual([
      'Anki: 2 added, 1 to check. "same" on notes: addNote: cannot create note because it is a duplicate',
    ]);
  });
});

describe("runs that overlap or run long", () => {
  /** Hold every reply until `release` is called. */
  function hold(host: FakeHost) {
    let release = () => {};
    const gate = new Promise<void>((resolve) => (release = resolve));
    host.net = async (_, answer) => {
      await gate;
      return answer();
    };
    return () => release();
  }

  test("a timer tick during a manual run does nothing", async () => {
    const { anki, host } = setup();
    const release = hold(host);
    const manual = host.start();
    const timer = host.start();
    await timer;
    expect(host.logs).toEqual(["Anki: a sync is already running, skipped"]);
    release();
    await manual;
    host.apply();
    expect(anki.sent("addNote")).toHaveLength(1);

    await host.sync();
    expect(anki.sent("addNote")).toHaveLength(1);
    expect(host.logs.at(-1)).toBe("Anki: 1 unchanged");
  });

  test("a run the host killed does not block the plugin for good", async () => {
    const { anki, host } = setup();
    setSystemTime(new Date("2026-12-25T10:00:00Z"));
    hold(host);
    void host.start();
    host.net = (_, answer) => answer();
    setSystemTime(new Date("2026-12-25T10:02:01Z"));
    await host.sync();
    expect(anki.notes.size).toBe(1);
  });

  test("a long run stops on time and the next one goes on", async () => {
    const { anki, host } = setup(["a", "b", "c"].map((id) => block(id, `${id} #card`)));
    let now = Date.parse("2026-12-25T10:00:00Z");
    setSystemTime(new Date(now));
    host.net = (action, answer) => {
      if (action === "addNote") setSystemTime(new Date((now += RUN_BUDGET_MS * 0.6)));
      return answer();
    };
    await host.sync();
    expect(host.notes).toEqual(["Anki: 2 added, 1 left for the next sync"]);
    await host.sync();
    expect(anki.notes.size).toBe(3);
    expect(anki.sent("addNote")).toHaveLength(3);
  });

  test("a slow read leaves time to write", async () => {
    const { anki, host } = setup();
    let now = Date.parse("2026-12-25T10:00:00Z");
    setSystemTime(new Date(now));
    host.net = (action, answer) => {
      if (action === "findNotes") setSystemTime(new Date((now += RUN_BUDGET_MS * 2)));
      return answer();
    };
    await host.sync();
    expect(anki.notes.size).toBe(1);
  });

  test("many notes are read in pieces", async () => {
    const blocks = Array.from({ length: 250 }, (_, i) => block(`b${1000 + i}`, `q${i} #card`));
    const { anki, host } = setup(blocks);
    await host.sync();
    anki.requests = [];
    await host.sync();
    expect(anki.sent("notesInfo").map((p) => p.notes.length)).toEqual([100, 100, 50]);
    expect(writes(anki)).toEqual([]);
  });
});

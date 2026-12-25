/**
 * An AnkiConnect with a small collection behind it, in memory.
 *
 * It answers the way the add-on's source does: `{}` and no error for a missing
 * note, a refusal for a duplicate first field, text stored composed.
 * It knows only the six actions the plugin may use, so a test that reaches for
 * another one (a delete, a schedule change) fails as `unsupported action`.
 */

export interface FakeNote {
  id: number;
  modelName: string;
  deckName: string;
  fields: Record<string, string>;
  tags: string[];
  /** Ids and review state live on the card, and no action here touches them. */
  cards: Array<{ id: number; reps: number; due: number }>;
}

export interface Request {
  action: string;
  version: number;
  params: Record<string, any>;
}

export class FakeAnki {
  decks = new Set(["Default"]);
  models = new Map([
    ["Basic", ["Front", "Back"]],
    ["Cloze", ["Text", "Back Extra"]],
  ]);
  notes = new Map<number, FakeNote>();
  requests: Request[] = [];
  private nextId = 1_700_000_000_000;

  handle(request: Request): { result: unknown; error: string | null } {
    this.requests.push(request);
    try {
      return { result: this.act(request), error: null };
    } catch (e) {
      return { result: null, error: (e as Error).message };
    }
  }

  /** The parameters of every request for `action`. */
  sent(action: string): Array<Record<string, any>> {
    return this.requests.filter((r) => r.action === action).map((r) => r.params);
  }

  only(): FakeNote {
    if (this.notes.size !== 1) throw new Error(`expected one note, got ${this.notes.size}`);
    return [...this.notes.values()][0]!;
  }

  private act({ action, params }: Request): unknown {
    switch (action) {
      case "findNotes": {
        const text = /^"([^"]+)"$/.exec(params.query)?.[1];
        if (text === undefined) throw new Error(`unexpected query ${params.query}`);
        return [...this.notes.values()]
          .filter((n) => Object.values(n.fields).some((f) => f.includes(text)))
          .map((n) => n.id);
      }
      case "notesInfo":
        return params.notes.map((id: number) => this.info(id));
      case "modelFieldNames":
        return this.fieldsOf(params.modelName);
      case "createDeck":
        this.decks.add(params.deck);
        return 1;
      case "addNote":
        return this.add(params.note);
      case "updateNoteFields": {
        const note = this.notes.get(params.note.id);
        if (!note) throw new Error(`Note was not found: ${params.note.id}`);
        for (const [name, value] of Object.entries<string>(params.note.fields)) {
          if (name in note.fields) note.fields[name] = value.normalize("NFC");
        }
        return null;
      }
      default:
        throw new Error("unsupported action");
    }
  }

  /** Anki finds a note type by name in any case, and answers with the name it has. */
  private modelNamed(name: string): string {
    const found = [...this.models.keys()].find((m) => m.toLowerCase() === name.toLowerCase());
    if (found === undefined) throw new Error(`model was not found: ${name}`);
    return found;
  }

  private fieldsOf(model: string): string[] {
    return this.models.get(this.modelNamed(model))!;
  }

  private info(id: number): unknown {
    const note = this.notes.get(id);
    if (!note) return {};
    const names = this.fieldsOf(note.modelName);
    return {
      noteId: note.id,
      modelName: note.modelName,
      tags: note.tags,
      cards: note.cards.map((c) => c.id),
      // Backwards on purpose: only `order` says which field is first.
      fields: Object.fromEntries(
        names.map((name, order) => [name, { value: note.fields[name], order }]).reverse(),
      ),
    };
  }

  private add(input: Record<string, any>): number {
    const modelName = this.modelNamed(input.modelName);
    const [first, ...rest] = this.fieldsOf(modelName);
    if (!this.decks.has(input.deckName)) throw new Error(`deck was not found: ${input.deckName}`);
    const key = input.fields[first!].normalize("NFC");
    if (key.trim() === "") throw new Error("cannot create note because it is empty");
    const twin = [...this.notes.values()].some(
      (n) => n.modelName === modelName && n.fields[first!] === key,
    );
    if (twin && input.options?.allowDuplicate !== true) {
      throw new Error("cannot create note because it is a duplicate");
    }
    const id = this.nextId++;
    this.notes.set(id, {
      id,
      modelName,
      deckName: input.deckName,
      fields: Object.fromEntries(
        [first!, ...rest].map((name) => [name, (input.fields[name] ?? "").normalize("NFC")]),
      ),
      tags: [],
      cards: [{ id: id + 500, reps: 0, due: 0 }],
    });
    return id;
  }
}

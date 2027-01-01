import { describe, expect, it } from "vitest";

import { closeFence, indentCodeLine, outdentCodeLine } from "./fence-edit";

const text = "```js\nlet a;\n  b();\n```";
const at = (needle: string) => text.indexOf(needle);

describe("fence edits", () => {
  it("indents the caret's line and keeps the caret on its character", () => {
    const edit = indentCodeLine(text, at("a;"))!;
    expect(edit.text).toBe("```js\n  let a;\n  b();\n```");
    expect(edit.text.slice(edit.caret)).toMatch(/^a;/);
  });

  it("outdents up to two spaces, never past the line start", () => {
    expect(outdentCodeLine(text, at("b()"))).toEqual({
      text: "```js\nlet a;\nb();\n```",
      caret: at("b()") - 2,
    });
    expect(outdentCodeLine(text, at("  b()") + 1)!.caret).toBe(at("  b()"));
    expect(outdentCodeLine(text, at("let"))).toBeNull();
  });

  it("leaves delimiter lines and prose alone", () => {
    for (const caret of [0, 3, text.length]) {
      expect(indentCodeLine(text, caret)).toBeNull();
      expect(outdentCodeLine(text, caret)).toBeNull();
    }
    expect(indentCodeLine("plain", 2)).toBeNull();
    expect(closeFence("plain", 2)).toBeNull();
  });

  it("closes an open fence and lands at the end", () => {
    expect(closeFence("```js\nx", 7)).toEqual({ text: "```js\nx\n```", caret: 11 });
    expect(closeFence("~~~js\nx", 7)).toEqual({ text: "~~~js\nx\n~~~", caret: 11 });
    expect(closeFence("```js\n", 6)).toEqual({ text: "```js\n```", caret: 9 });
  });

  it("only moves the caret on a closed fence", () => {
    expect(closeFence(text, at("let"))).toEqual({ text, caret: text.length });
  });
});

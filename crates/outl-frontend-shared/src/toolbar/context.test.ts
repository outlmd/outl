import { describe, expect, it } from "vitest";
import { resolveToolbarContext } from "./context";

const at = (marked: string) =>
  resolveToolbarContext(marked.replace("^", ""), marked.indexOf("^"));

describe("resolveToolbarContext", () => {
  it.each([
    ["plain^ text", "text"],
    ["a | b^ prose", "text"],
    ["in^tro\n```js\nx\n```", "text"],
    ["```js\nlet x^\n```", "code"],
    ["```js^\nlet x\n```", "code"],
    ["```js\nlet x\n```^", "code"],
    ["```js\nlet x\n```\nafter^", "text"],
    ["```js\n^", "code"],
    ["```js\nstill typing^", "code"],
    ["```js^", "text"],
    ["~~~js\nx^", "code"],
    ["  ~~~md\n```\n| a^ |\n| - |\n~~~~", "code"],
    ["````js\nx\n````\nafter^", "text"],
    ["~~~js\nx\n~~~~\nafter^", "text"],
    ["a | b\n--- | ---\nstatus:: x^ | y", "text"],
    ["a | b^\n- | -", "text"],
    ["| a^ | b |\n| - | - |\n| 1 | 2 |", "table"],
    ["| a | b |\n| -^ | - |\n| 1 | 2 |", "table"],
    ["| a | b |\n| - | - |\n| 1 | 2^ |", "table"],
    ["a | b\n--- | ---\n1 | 2^", "table"],
    ["| a |\n| - |\n\nafter^", "text"],
    ["```\n| a |\n| - |^\n```", "code"],
    ["🎉🎉 ```\n^", "text"],
    ["🎉🎉\n```\n^x\n```", "code"],
    ["🎉^\n```\nx\n```", "text"],
  ])("%j is %s", (marked, context) => {
    expect(at(marked)).toBe(context);
  });
});

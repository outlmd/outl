import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { ARTICLE_SLUG, MOCK_JSON, QUEUE_SLUG, buildMock, renderJson } from "../scripts/gen-mock";

describe("mock fixture", () => {
  test("reader-views.json is what the plugin draws now", () => {
    const committed = readFileSync(MOCK_JSON, "utf8");
    if (committed !== renderJson(buildMock())) {
      throw new Error(
        "crates/outl-frontend-shared/src/mock/reader-views.json is stale: run `bun run gen-mock` in examples/reader and commit the result",
      );
    }
  });

  test("the generator is deterministic and covers the demo pages", () => {
    const first = buildMock();
    expect(renderJson(buildMock())).toBe(renderJson(first));
    expect(first.article.slug).toBe(ARTICLE_SLUG);
    expect(first.queue.slug).toBe(QUEUE_SLUG);
    expect(first.article.html.match(/<mark /g)?.length).toBe(2);
    expect(first.queue.html).toContain("2 highlights");
  });
});

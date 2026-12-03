/**
 * The app's viewport does not pinch-zoom. A native app scales its text
 * with the system setting, not with a gesture that also zooms the
 * chrome off screen, so text size belongs to Dynamic Type / Android
 * font scale (`lib/text-scale.ts`).
 *
 * Invariant 10: pinch was how a user read a small screenshot or chart.
 * That moved into `ImageViewer`, opened by tapping the image, so this
 * pins both halves together: a lock with no viewer is a lost feature.
 */
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

const root = join(import.meta.dirname, "..");
const html = readFileSync(join(root, "index.html"), "utf8");

function viewportContent(): string {
  const m = html.match(/<meta\s+name="viewport"\s+content="([^"]*)"/);
  expect(m, "index.html has a viewport meta").not.toBeNull();
  return m![1];
}

describe("viewport", () => {
  it("locks page zoom", () => {
    const parts = viewportContent().split(",").map((p) => p.trim());
    expect(parts).toContain("maximum-scale=1");
    expect(parts).toContain("user-scalable=no");
  });

  it("keeps the edge-to-edge and keyboard settings", () => {
    const parts = viewportContent().split(",").map((p) => p.trim());
    expect(parts).toContain("viewport-fit=cover");
    expect(parts).toContain("interactive-widget=resizes-content");
  });

  it("gives a block image somewhere to pinch", () => {
    const body = readFileSync(
      join(root, "src/components/BlockReadBody.tsx"),
      "utf8",
    );
    // The row opens it; the app-level host draws it, so a reload that
    // remounts the row does not close it (`lib/image-viewer.tsx`).
    expect(body).toContain("onImageOpen=");
    expect(body).toContain("openImageViewer");
    const host = readFileSync(join(root, "src/lib/image-viewer.tsx"), "utf8");
    expect(host).toContain("<ImageViewer");
  });
});

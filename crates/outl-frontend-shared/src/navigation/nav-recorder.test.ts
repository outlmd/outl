import { createEffect, createRoot, createSignal } from "solid-js";
import { describe, expect, it } from "vitest";
import {
  createNavRecorder,
  navLocationEq,
  type NavLocation,
} from "./nav-recorder";

const flush = () => new Promise<void>((r) => setTimeout(r, 0));
const loc = (
  kind: NavLocation["kind"],
  slug: string,
  focusBlockId: string | null = null,
): NavLocation => ({ kind, slug, focusBlockId });

function setup(missing: Set<string> = new Set()) {
  const [location, setLocation] = createSignal<NavLocation | null>(null);
  const opened: NavLocation[] = [];
  let dispose = () => {};
  const rec = createRoot((d) => {
    dispose = d;
    return createNavRecorder<NavLocation>({
      location,
      eq: navLocationEq,
      open: async (target) => {
        if (missing.has(target.slug)) return false;
        opened.push(target);
        setLocation(target);
        return true;
      },
    });
  });
  return { rec, location, setLocation, opened, dispose };
}

describe("createNavRecorder", () => {
  it("today -> zoom -> tag, back, back, forward, forward", async () => {
    const t = setup();
    const today = loc("journal", "2026-11-30");
    const zoom = loc("journal", "2026-11-30", "b1");
    const tag = loc("page", "tag");
    t.setLocation(today);
    await flush();
    t.setLocation(zoom);
    await flush();
    t.setLocation(tag);
    await flush();
    expect(t.rec.canBack()).toBe(true);
    expect(t.rec.canForward()).toBe(false);

    expect(await t.rec.back()).toBe(true);
    expect(t.location()).toEqual(zoom);
    expect(await t.rec.back()).toBe(true);
    expect(t.location()).toEqual(today);
    await flush();
    expect(t.rec.canBack()).toBe(false);
    expect(t.rec.canForward()).toBe(true);

    await t.rec.forward();
    expect(t.location()).toEqual(zoom);
    await t.rec.forward();
    expect(t.location()).toEqual(tag);
    await flush();
    expect(t.rec.canForward()).toBe(false);
    expect(t.opened).toEqual([zoom, today, zoom, tag]);
    t.dispose();
  });

  it("intermediate state within one tick does not create an entry", async () => {
    const t = setup();
    t.setLocation(loc("page", "old", "z"));
    await flush();
    t.setLocation(loc("page", "old", null));
    t.setLocation(loc("page", "new", null));
    await flush();
    await t.rec.back();
    expect(t.location()).toEqual(loc("page", "old", "z"));
    expect(t.rec.canBack()).toBe(false);
    t.dispose();
  });

  it("same-location reload does not record", async () => {
    const t = setup();
    t.setLocation(loc("page", "a"));
    await flush();
    t.setLocation(loc("page", "a"));
    await flush();
    expect(t.rec.canBack()).toBe(false);
    t.dispose();
  });

  it("null location never records", async () => {
    const t = setup();
    t.setLocation(loc("page", "a"));
    await flush();
    t.setLocation(null);
    await flush();
    t.setLocation(loc("page", "a"));
    await flush();
    expect(t.rec.canBack()).toBe(false);
    t.dispose();
  });

  it("a failed open drops the entry and continues", async () => {
    const t = setup(new Set(["gone"]));
    t.setLocation(loc("page", "a"));
    await flush();
    t.setLocation(loc("page", "gone"));
    await flush();
    t.setLocation(loc("page", "c"));
    await flush();
    expect(await t.rec.back()).toBe(true);
    expect(t.location()).toEqual(loc("page", "a"));
    expect(t.opened.map((o) => o.slug)).toEqual(["a"]);
    await flush();
    expect(t.rec.canBack()).toBe(false);
    // "c" must still be reachable going forward, with no phantom entry.
    await t.rec.forward();
    expect(t.location()).toEqual(loc("page", "c"));
    t.dispose();
  });

  it("returns false when every entry fails", async () => {
    const t = setup(new Set(["a"]));
    t.setLocation(loc("page", "a"));
    await flush();
    t.setLocation(loc("page", "b"));
    await flush();
    expect(await t.rec.back()).toBe(false);
    expect(t.rec.canBack()).toBe(false);
    expect(t.rec.canForward()).toBe(false);
    t.dispose();
  });

  it("suppress adopts the change without an entry", async () => {
    const t = setup();
    t.setLocation(loc("page", "a", "z"));
    await flush();
    t.rec.suppress(() => t.setLocation(loc("page", "a", null)));
    await flush();
    expect(t.rec.canBack()).toBe(false);
    t.dispose();
  });

  it("suppress called from inside an effect records nothing", async () => {
    const t = setup();
    t.setLocation(loc("page", "a", "z"));
    await flush();
    const [stale, setStale] = createSignal(false);
    const disposeHeal = createRoot((d) => {
      createEffect(() => {
        if (stale()) t.rec.suppress(() => t.setLocation(loc("page", "a", null)));
      });
      return d;
    });
    setStale(true);
    await flush();
    expect(t.rec.canBack()).toBe(false);
    t.setLocation(loc("page", "b"));
    await flush();
    await t.rec.back();
    expect(t.location()).toEqual(loc("page", "a", null));
    disposeHeal();
    t.dispose();
  });

  it("clear resets the trail and adopts the current location", async () => {
    const t = setup();
    t.setLocation(loc("page", "a"));
    await flush();
    t.setLocation(loc("page", "b"));
    await flush();
    t.rec.clear();
    await flush();
    expect(t.rec.canBack()).toBe(false);
    t.setLocation(loc("page", "c"));
    await flush();
    await t.rec.back();
    expect(t.location()).toEqual(loc("page", "b"));
    t.dispose();
  });
});

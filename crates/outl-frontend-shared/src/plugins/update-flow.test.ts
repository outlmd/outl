import { describe, expect, it, vi } from "vitest";

const api = vi.hoisted(() => ({ pluginUpdate: vi.fn() }));
vi.mock("../api/commands-plugins", () => api);

import { createUpdateFlow } from "./update-flow";

const run = (_id: string, fn: () => Promise<unknown>) => fn().then(() => undefined);
const yes = vi.fn(async () => true);
const req = { id: "p", name: "P", from: "1", to: "2" };

describe("createUpdateFlow", () => {
  it("asks first with what the user needs to decide, and does nothing on no", async () => {
    api.pluginUpdate.mockReset();
    const no = vi.fn(async () => false);
    const flow = createUpdateFlow(run, no);
    await flow.start(req);
    expect(no).toHaveBeenCalledWith(req);
    expect(api.pluginUpdate).not.toHaveBeenCalled();
    expect(flow.pending()).toBeNull();
  });

  it("does not ask again for the permission step", async () => {
    api.pluginUpdate.mockReset();
    const ask = vi.fn(async () => true);
    api.pluginUpdate
      .mockResolvedValueOnce({ status: "needs_approval", name: "P", version: "2", permissions: ["x"] })
      .mockResolvedValueOnce({ status: "updated", name: "P", version: "2" });
    const flow = createUpdateFlow(run, ask);
    await flow.start(req);
    await flow.allow();
    expect(ask).toHaveBeenCalledTimes(1);
  });

  it("updates straight away when nothing new is asked", async () => {
    api.pluginUpdate.mockResolvedValue({ status: "updated", name: "P", version: "2" });
    const flow = createUpdateFlow(run, yes);
    await flow.start(req);
    expect(api.pluginUpdate).toHaveBeenCalledWith("p", []);
    expect(flow.pending()).toBeNull();
  });

  it("holds the permissions and installs only after allow, with exactly that list", async () => {
    api.pluginUpdate.mockReset();
    api.pluginUpdate
      .mockResolvedValueOnce({ status: "needs_approval", name: "P", version: "2", permissions: ["network:a.com"] })
      .mockResolvedValueOnce({ status: "updated", name: "P", version: "2" });
    const flow = createUpdateFlow(run, yes);
    await flow.start(req);
    expect(flow.pending()).toEqual({ id: "p", version: "2", permissions: ["network:a.com"] });
    expect(api.pluginUpdate).toHaveBeenCalledTimes(1);
    await flow.allow();
    expect(api.pluginUpdate).toHaveBeenLastCalledWith("p", ["network:a.com"]);
    expect(flow.pending()).toBeNull();
  });

  it("decline forgets the permissions without calling the backend", async () => {
    api.pluginUpdate.mockReset();
    api.pluginUpdate.mockResolvedValue({ status: "needs_approval", name: "P", version: "2", permissions: ["x"] });
    const flow = createUpdateFlow(run, yes);
    await flow.start(req);
    flow.decline();
    expect(flow.pending()).toBeNull();
    expect(api.pluginUpdate).toHaveBeenCalledTimes(1);
  });

  it("a second ask keeps the first yes, so the update can finish", async () => {
    api.pluginUpdate.mockReset();
    const wanted = ["a", "b"];
    let published = ["a"];
    api.pluginUpdate.mockImplementation(async (_id: string, approved: string[]) => {
      const missing = published.filter((p) => !approved.includes(p));
      return missing.length > 0
        ? { status: "needs_approval", name: "P", version: "2", permissions: missing }
        : { status: "updated", name: "P", version: "2" };
    });
    const flow = createUpdateFlow(run, yes);
    await flow.start(req);
    published = wanted;
    await flow.allow();
    expect(flow.pending()?.permissions).toEqual(["a", "b"]);
    await flow.allow();
    expect(flow.pending()).toBeNull();
  });

  it("keeps the ask when the client was busy and never ran it", async () => {
    api.pluginUpdate.mockReset();
    api.pluginUpdate.mockResolvedValue({ status: "needs_approval", name: "P", version: "2", permissions: ["x"] });
    let busy = false;
    const flow = createUpdateFlow((id, fn) => (busy ? Promise.resolve() : run(id, fn)), yes);
    await flow.start(req);
    busy = true;
    await flow.allow();
    expect(flow.pending()?.permissions).toEqual(["x"]);
    expect(api.pluginUpdate).toHaveBeenCalledTimes(1);
  });
});

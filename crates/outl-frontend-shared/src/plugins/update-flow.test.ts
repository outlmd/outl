import { describe, expect, it, vi } from "vitest";

const api = vi.hoisted(() => ({ pluginUpdate: vi.fn() }));
vi.mock("../api/commands-plugins", () => api);

import { createUpdateFlow } from "./update-flow";

const run = (_id: string, fn: () => Promise<unknown>) => fn().then(() => undefined);

describe("createUpdateFlow", () => {
  it("updates straight away when nothing new is asked", async () => {
    api.pluginUpdate.mockResolvedValue({ status: "updated", name: "P", version: "2" });
    const flow = createUpdateFlow(run);
    await flow.start("p");
    expect(api.pluginUpdate).toHaveBeenCalledWith("p", []);
    expect(flow.pending()).toBeNull();
  });

  it("holds the permissions and installs only after allow, with exactly that list", async () => {
    api.pluginUpdate.mockReset();
    api.pluginUpdate
      .mockResolvedValueOnce({ status: "needs_approval", name: "P", version: "2", permissions: ["network:a.com"] })
      .mockResolvedValueOnce({ status: "updated", name: "P", version: "2" });
    const flow = createUpdateFlow(run);
    await flow.start("p");
    expect(flow.pending()).toEqual({ id: "p", version: "2", permissions: ["network:a.com"] });
    expect(api.pluginUpdate).toHaveBeenCalledTimes(1);
    await flow.allow();
    expect(api.pluginUpdate).toHaveBeenLastCalledWith("p", ["network:a.com"]);
    expect(flow.pending()).toBeNull();
  });

  it("decline forgets the permissions without calling the backend", async () => {
    api.pluginUpdate.mockReset();
    api.pluginUpdate.mockResolvedValue({ status: "needs_approval", name: "P", version: "2", permissions: ["x"] });
    const flow = createUpdateFlow(run);
    await flow.start("p");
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
    const flow = createUpdateFlow(run);
    await flow.start("p");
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
    const flow = createUpdateFlow((id, fn) => (busy ? Promise.resolve() : run(id, fn)));
    await flow.start("p");
    busy = true;
    await flow.allow();
    expect(flow.pending()?.permissions).toEqual(["x"]);
    expect(api.pluginUpdate).toHaveBeenCalledTimes(1);
  });
});

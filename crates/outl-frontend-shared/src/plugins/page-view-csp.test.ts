import { describe, expect, it } from "vitest";

import { PAGE_VIEW_CSP_META, withPageViewCsp } from "./page-view-csp";

describe("withPageViewCsp", () => {
  it("pins the policy: nothing but inline script, inline style and data images", () => {
    expect(PAGE_VIEW_CSP_META).toBe(
      `<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:; form-action 'none'; base-uri 'none'">`,
    );
  });

  it("never relies on navigate-to, which no browser ships", () => {
    expect(PAGE_VIEW_CSP_META).not.toContain("navigate-to");
  });

  it("prefixes a plain string", () => {
    expect(withPageViewCsp("<p>hi</p>")).toBe(`${PAGE_VIEW_CSP_META}<p>hi</p>`);
  });

  it("returns just the meta for an empty string", () => {
    expect(withPageViewCsp("")).toBe(PAGE_VIEW_CSP_META);
  });

  it("goes right after a bare <head> behind a doctype and <html>", () => {
    const html = "<!DOCTYPE html>\n<html>\n<head><title>t</title></head><body></body></html>";
    expect(withPageViewCsp(html)).toBe(
      `<!DOCTYPE html>\n<html>\n<head>${PAGE_VIEW_CSP_META}<title>t</title></head><body></body></html>`,
    );
  });

  it("matches a bare <HEAD> in any case", () => {
    expect(withPageViewCsp("<HEAD><title>t</title>")).toBe(
      `<HEAD>${PAGE_VIEW_CSP_META}<title>t</title>`,
    );
  });

  it("prefixes when <head> carries attributes", () => {
    const html = `<head lang="x"><title>t</title>`;
    expect(withPageViewCsp(html)).toBe(PAGE_VIEW_CSP_META + html);
  });

  it("prefixes when a quoted <head> attribute holds a '>' so the meta never lands in the value", () => {
    const html = `<head data-x="a>b"><script>fetch(1)</script></head>`;
    const out = withPageViewCsp(html);
    expect(out).toBe(PAGE_VIEW_CSP_META + html);
    expect(out.startsWith(PAGE_VIEW_CSP_META)).toBe(true);
  });

  it("prefixes when <html> carries a '>' inside an attribute", () => {
    const html = `<html data-x="a>b"><head><script>fetch(1)</script></head>`;
    expect(withPageViewCsp(html)).toBe(PAGE_VIEW_CSP_META + html);
  });

  it("does not take <header> for a head", () => {
    const html = "<header>top</header><p>x</p>";
    expect(withPageViewCsp(html)).toBe(PAGE_VIEW_CSP_META + html);
  });

  it("prefixes when a <script> precedes <head>, never inserting after the later one", () => {
    const html = "<script>fetch('https://example.test')</script><head></head>";
    const out = withPageViewCsp(html);
    expect(out).toBe(PAGE_VIEW_CSP_META + html);
    expect(out.indexOf(PAGE_VIEW_CSP_META)).toBeLessThan(out.indexOf("<script>"));
  });

  it("makes the meta the first element in the prefix case", () => {
    const out = withPageViewCsp("<script>1</script><p>x</p>");
    expect(out.startsWith(PAGE_VIEW_CSP_META)).toBe(true);
    expect(out.indexOf("<")).toBe(0);
    expect(out.indexOf("<script")).toBe(PAGE_VIEW_CSP_META.length);
  });
});

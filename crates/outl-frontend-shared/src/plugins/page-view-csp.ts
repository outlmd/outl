/**
 * The Content-Security-Policy a plugin page view's `srcdoc` carries.
 *
 * The frame is `sandbox="allow-scripts"` and the Tauri CSP is null, so on its
 * own nothing stops the plugin's script from `fetch`ing any host. The meta
 * below closes that: no network, no frames, no fonts; inline script and style
 * (the plugin's own markup) and `data:` images only. It is part of the
 * isolation, not decoration: both clients draw the frame from
 * {@link withPageViewCsp}, never from the raw plugin html.
 *
 * `form-action 'none'` and `base-uri 'none'` close the two ways markup can
 * point the frame elsewhere without script (the sandbox has no `allow-forms`,
 * so the first is a second layer). `navigate-to` is deliberately absent: no
 * browser ships it. Self-navigation (`location`, meta refresh, a link) is
 * stopped by the host's load guard instead, see `page-view-frame.ts`.
 * CSP cannot govern `RTCPeerConnection`; that is a documented limit (RFC 0723).
 */

export const PAGE_VIEW_CSP_META =
  `<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:; form-action 'none'; base-uri 'none'">`;

/**
 * An optional `<!doctype html>` and a bare `<html>`, then a bare `<head>`:
 * the only place the meta may follow. Tags with attributes are refused on
 * purpose: a `>` inside a quoted attribute ends a naive match early and the
 * meta would land inside the attribute value, not in the document.
 */
const HEAD_AT_START = /^\s*(<!doctype html>\s*)?(<html>\s*)?<head>/i;

/**
 * `html` with the CSP meta as the first thing the parser sees.
 *
 * When the document opens with a bare `<head>` (after an optional
 * `<!doctype html>` and bare `<html>`) the meta goes right after that tag;
 * anywhere else, attributes on the tag included, it is prefixed. `<head>` is never searched for later in the document: a script
 * that precedes it would run before the policy, and `<header>` is not a head.
 */
export function withPageViewCsp(html: string): string {
  const head = HEAD_AT_START.exec(html);
  if (!head) return PAGE_VIEW_CSP_META + html;
  const at = head[0].length;
  return html.slice(0, at) + PAGE_VIEW_CSP_META + html.slice(at);
}

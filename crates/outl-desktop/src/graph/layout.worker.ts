/**
 * The graph's physics thread. All behaviour is `createLayoutHost`
 * (`layout.ts`); this file only plugs it into the worker's message port
 * and a frame clock, so a 3k-node tick never competes with a keystroke.
 *
 * `setTimeout` rather than `requestAnimationFrame`: a worker's rAF is
 * not available on every webview this ships in.
 */

import { createLayoutHost, type LayoutInMessage } from "./layout";

const FRAME_MS = 16;

const host = createLayoutHost({
  post: (msg, transfer) => self.postMessage(msg, { transfer }),
  schedule: (cb) => {
    const id = setTimeout(cb, FRAME_MS);
    return () => clearTimeout(id);
  },
});

self.addEventListener("message", (e: MessageEvent<LayoutInMessage>) => host.handle(e.data));

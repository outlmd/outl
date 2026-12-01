/**
 * What the phone tells the user about a plugin command's reply.
 *
 * Three surfaces run one — `<PluginSheet />`, a plugin's header button
 * and the inline `/` menu — and they used to each spell this out, so a
 * change to how an error reads would land on one of them. Each caller
 * still decides what a refreshed view means for it: the header button
 * and the `/` menu skip it while a block is in Insert, so a reply never
 * resets a textarea under the user's thumb.
 */
import type { PageView, PluginRunReply } from "@outl/shared/api/types";

export interface PluginReplySink {
  /** Put one sentence in the toast. */
  message: (text: string) => void;
  /** Paint `ctx.ui.render` payloads as sandboxed overlays. */
  views: (views: string[]) => void;
  /** The page the run re-projected. */
  view: (view: PageView) => void;
}

export function applyPluginReply(reply: PluginRunReply, sink: PluginReplySink): void {
  for (const note of reply.notifications) sink.message(note);
  for (const err of reply.errors) sink.message(`plugin: ${err}`);
  if (reply.views.length > 0) sink.views(reply.views);
  if (reply.view) sink.view(reply.view);
}

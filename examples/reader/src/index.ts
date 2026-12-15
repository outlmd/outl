/**
 * Reader — an outl example plugin (API 1.1): a read-later queue, a calm reader
 * and highlights as blocks. This file only wires; each piece lives in its own
 * module (`capture`, `commands`, `queue`, `article-view`).
 */

import { definePlugin, type PluginContext } from "@outl/plugin-sdk";
import { articleView } from "./article-view";
import { onReadLater } from "./capture";
import { registerCommands } from "./commands";
import { ARTICLE, QUEUE_TYPE } from "./props";
import { queueView } from "./queue";

export default definePlugin({
  activate(ctx: PluginContext) {
    registerCommands(ctx);
    ctx.views.register(ARTICLE, (page) => articleView(page, ctx));
    ctx.views.register(QUEUE_TYPE, (page) => queueView(page, ctx));
    ctx.capture.onReadLater((ev) => onReadLater(ctx, ev));
  },
});

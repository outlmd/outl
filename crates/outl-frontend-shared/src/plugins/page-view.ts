/**
 * The state behind a plugin page view, for both GUI clients.
 *
 * A page whose `type::` a plugin draws gets a sandboxed view in place of
 * the outline. The controller owns everything that is not chrome: asking
 * the host whether a view exists, the per-page "show the outline instead"
 * toggle, and the `message` bridge from the iframe (gated by
 * `acceptBridgeMessage`). The component owns the markup, because the desktop
 * and the phone draw it differently.
 *
 * **Never a loading state.** `view()` is `null` until the host answers, and
 * `null` means "draw the outline": the page stays editable while the question
 * is in flight, and stays so if it fails.
 */

import { createEffect, createSignal, on, onCleanup } from "solid-js";

import {
  pluginPageCommand,
  pluginPageView,
} from "../api/commands-plugins";
import type { PluginPageViewDto } from "../api/plugins";
import type { PluginRunReply } from "../api/types";
import { acceptBridgeMessage, createBridgeRateLimit } from "../plugin-bridge";
import { withPageViewCsp } from "./page-view-csp";
import { guardPageViewFrame } from "./page-view-frame";

export interface PluginPageViewOptions {
  slug: () => string;
  /** The page's `type::`; empty or absent means no plugin is asked. */
  pageType: () => string | null | undefined;
  /** A command's run outcome, for the client to apply (refreshed page, toast). */
  onRun?: (run: PluginRunReply) => void;
}

export function createPluginPageView(opts: PluginPageViewOptions) {
  const [view, setView] = createSignal<PluginPageViewDto | null>(null);
  const [outlineShown, setOutlineShown] = createSignal(false);
  let frame: HTMLIFrameElement | undefined;
  let unguard: (() => void) | undefined;
  // One limiter per frame: a new frame starts with a clean window.
  const limiter = createBridgeRateLimit();
  // Bumped on every page change: a reply for a page the user left is dropped.
  let epoch = 0;

  createEffect(
    on(
      () => [opts.slug(), (opts.pageType() ?? "").trim().toLowerCase()] as const,
      ([slug, type]) => {
        const mine = ++epoch;
        setView(null);
        setOutlineShown(false);
        if (!type) return;
        pluginPageView(slug)
          .then((v) => {
            if (mine === epoch) setView(v);
          })
          .catch((e) => console.debug("plugin_page_view failed", e));
      },
    ),
  );

  function onMessage(ev: MessageEvent) {
    const current = view();
    if (!current) return;
    const cmd = acceptBridgeMessage(ev, frame?.contentWindow, current.commands);
    if (!cmd) {
      console.debug("plugin page: bridge message refused");
      return;
    }
    if (!limiter.allow()) {
      console.debug("plugin page: bridge message dropped (rate limit)");
      return;
    }
    const mine = epoch;
    pluginPageCommand(current.plugin_id, opts.slug(), cmd.command, JSON.stringify(cmd.args))
      .then((reply) => {
        // Notifications and errors are the user's to read on any page; only
        // the view is about the page that was open when the command ran.
        if (mine === epoch) setView(reply.view);
        opts.onRun?.(reply.run);
      })
      .catch((e) => console.debug("plugin_page_command failed", e));
  }
  window.addEventListener("message", onMessage);
  onCleanup(() => window.removeEventListener("message", onMessage));
  onCleanup(() => unguard?.());

  return {
    /** The view to draw, or `null` while the outline is the page. */
    view,
    /**
     * The `srcdoc` to give the frame: the plugin's html behind the CSP meta.
     * The one call site of {@link withPageViewCsp}; a client never reads
     * `view().html` for the frame directly.
     */
    html: () => withPageViewCsp(view()?.html ?? ""),
    /** Whether the view (not the outline) is what the page shows. */
    showingView: () => view() !== null && !outlineShown(),
    toggle: () => setOutlineShown((v) => !v),
    /**
     * Ref callback for the iframe the bridge listens to. Also installs the
     * self-navigation guard, so both clients get it without their own logic.
     */
    setFrame: (el: HTMLIFrameElement | undefined) => {
      unguard?.();
      frame = el;
      limiter.reset();
      unguard = el
        ? guardPageViewFrame(el, {
            onEscape: (o) => console.debug("plugin page: frame navigated away", o),
          })
        : undefined;
    },
  };
}

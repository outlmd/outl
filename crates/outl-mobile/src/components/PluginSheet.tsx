import { For, Show, createEffect, createSignal } from "solid-js";
import { Portal } from "solid-js/web";

import type { PageView } from "@outl/shared/api/types";

import {
  pluginInstallOfficial,
  pluginList,
  pluginRegistryList,
  pluginRun,
  pluginSetEnabled,
  pluginUninstall,
} from "@outl/shared/api/commands";
import {
  browseRegistryItems,
  pluginResume,
  registryInstallBlocked,
  registryUpdate,
} from "@outl/shared/api/commands-plugins";
import type { PluginCommand, RegistryItem } from "@outl/shared/api/types";
import { createConfirmQueue } from "@outl/shared/confirm";
import {
  AutoUpdateToggle,
  PluginSettings,
  PluginUpdateInfo,
  createUpdateFlow,
  syncPluginUpdateCount,
  updateConfirmCopy,
  type UpdateRequest,
} from "@outl/shared/plugins";
import { ConfirmDialog } from "./ConfirmDialog";
import { haptic } from "../lib/haptics";
import { applyPluginReply } from "../lib/plugin-reply";
import { keyboardAwareMaxHeight } from "../lib/sheet-bounds";
import { createSheetDrag } from "../lib/sheet-drag";
import { useKeyboardInset } from "../lib/viewport";

/**
 * `<PluginSheet />` — the mobile plugin surface, two tabs:
 *
 * - **Browse** — the marketplace: the official registry
 *   (`plugins.outl.app/registry.json`, fetched + cross-referenced with the
 *   lockfile by `plugin_registry_list`), tap-to-install
 *   (`plugin_install_official` downloads the bundle from
 *   `plugins.outl.app/p/<id>/`, freezes the hash, reloads the host), plus
 *   enable / disable / remove of installed plugins. Only registry-listed
 *   (official, human-reviewed) plugins install here; an unlisted plugin
 *   installs via the CLI.
 * - **Commands** — the commands installed plugins contribute, tap-to-run
 *   (`plugin_run`). The same commands are also chips in the inline `/`
 *   menu (`Journal.slash.ts`); this tab is the way in without a block.
 *
 * The Boa host lives on a dedicated thread (`!Send`); this sheet only talks
 * to it through those Tauri commands.
 */
export function PluginSheet(props: {
  open: boolean;
  /** Id of the page currently on screen, so a run can re-render it. */
  pageId: string | null;
  onClose: () => void;
  /** Surface a plugin notification / error to the parent (toast). */
  onMessage: (text: string) => void;
  /** Refreshed view after a successful run that mutated the workspace. */
  onView: (view: PageView) => void;
  /**
   * `ctx.ui.render(html)` payloads a run emitted — handed up so the parent
   * paints them as sandboxed iframe overlays (`<PluginViewOverlay />`).
   */
  onViews: (views: string[]) => void;
}) {
  const [tab, setTab] = createSignal<"browse" | "commands">("browse");

  // Marketplace state.
  const [items, setItems] = createSignal<RegistryItem[]>([]);
  const [loading, setLoading] = createSignal(false);
  const [query, setQuery] = createSignal("");
  const [busyId, setBusyId] = createSignal<string | null>(null);
  // Which installed plugin's settings panel is expanded (one at a time).
  const [settingsFor, setSettingsFor] = createSignal<string | null>(null);
  const toggleSettings = (id: string) => {
    haptic("light");
    setSettingsFor((cur) => (cur === id ? null : id));
  };

  // Commands state.
  const [commands, setCommands] = createSignal<PluginCommand[]>([]);
  const [busy, setBusy] = createSignal(false);

  async function refreshMarketplace() {
    setLoading(true);
    try {
      const rows = await pluginRegistryList();
      setItems(rows);
      syncPluginUpdateCount(rows);
    } catch (e) {
      props.onMessage(e instanceof Error ? e.message : String(e));
      setItems([]);
    } finally {
      setLoading(false);
    }
  }

  async function refreshCommands() {
    try {
      setCommands(await pluginList());
    } catch (e) {
      props.onMessage(e instanceof Error ? e.message : String(e));
      setCommands([]);
    }
  }

  // Refresh whatever tab is showing whenever the sheet opens or the tab
  // flips (plugins + the registry load lazily / change as the user acts).
  createEffect(() => {
    // A question left open by a closing sheet would never be answered.
    if (!props.open) confirmUpdate.answer(false);
    if (!props.open) return;
    // An ask left open last time may be about a version that is gone.
    updates.decline();
    if (tab() === "browse") void refreshMarketplace();
    else void refreshCommands();
  });

  const filtered = () => browseRegistryItems(items(), query());

  async function withBusy(id: string, fn: () => Promise<unknown>) {
    if (busyId()) return;
    setBusyId(id);
    haptic("light");
    try {
      await fn();
      await refreshMarketplace();
    } catch (e) {
      props.onMessage(e instanceof Error ? e.message : String(e));
    } finally {
      setBusyId(null);
    }
  }

  const install = (i: RegistryItem) =>
    withBusy(i.id, () => pluginInstallOfficial(i.id));
  const toggle = (i: RegistryItem) =>
    withBusy(i.id, () => pluginSetEnabled(i.id, !i.enabled));
  const remove = (i: RegistryItem) =>
    withBusy(i.id, () => pluginUninstall(i.id));
  const resume = (i: RegistryItem) =>
    withBusy(i.id, () => pluginResume(i.id));
  // The sheet is the dialog's only mount point, so it answers its own question.
  const confirmUpdate = createConfirmQueue<UpdateRequest>();
  const updates = createUpdateFlow(withBusy, confirmUpdate.ask);

  async function run(cmd: PluginCommand) {
    if (busy()) return;
    setBusy(true);
    haptic("light");
    try {
      const reply = await pluginRun(cmd.plugin_id, cmd.command_id, props.pageId);
      applyPluginReply(reply, {
        message: props.onMessage,
        views: props.onViews,
        view: props.onView,
      });
      props.onClose();
    } catch (e) {
      props.onMessage(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  }

  const confirmCopy = () => {
    const req = confirmUpdate.pending();
    return req ? updateConfirmCopy(req) : { title: "", message: "" };
  };

  // Same drag-down-to-close as every other sheet.
  const drag = createSheetDrag(() => props.onClose());
  const keyboardInset = useKeyboardInset();

  return (
    <Show when={props.open}>
      <Portal>
        <div
          class="fixed inset-0 z-50 flex flex-col justify-end bg-black/40"
          onClick={(e) => {
            if (e.target === e.currentTarget) props.onClose();
          }}
        >
          <div
            class="flex flex-col overflow-hidden rounded-t-2xl bg-(--color-outl-bg-elev)"
            style={{
              "max-height": keyboardAwareMaxHeight(keyboardInset()),
              // The search field is in this card, so its rows stay above
              // the keyboard the way the other text-entry sheets do.
              "padding-bottom": `max(var(--safe-area-inset-bottom), ${keyboardInset()}px, 16px)`,
              transform: `translateY(${drag.translateY()}px)`,
              transition: drag.dragging() ? "none" : "transform 220ms var(--ease-spring-in)",
            }}
          >
            <div
              class="flex cursor-grab justify-center py-2 active:cursor-grabbing"
              style={{ "touch-action": "none" }}
              onPointerDown={drag.onPointerDown}
              onPointerMove={drag.onPointerMove}
              onPointerUp={drag.onPointerUp}
              onPointerCancel={drag.onPointerCancel}
              aria-label="Drag to close"
              role="button"
            >
              <div aria-hidden="true" class="h-1 w-9 rounded-full bg-(--color-outl-fg-dim)/30" />
            </div>

            {/* Tab switcher */}
            <div class="flex gap-1 px-5 pb-2">
              <TabButton
                label="Browse"
                active={tab() === "browse"}
                onTap={() => setTab("browse")}
              />
              <TabButton
                label="Commands"
                active={tab() === "commands"}
                onTap={() => setTab("commands")}
              />
              <Show when={loading() && tab() === "browse"}>
                <span class="ml-auto self-center text-caption1 text-(--color-outl-fg-dim)">
                  loading…
                </span>
              </Show>
            </div>

            {/* Browse / marketplace */}
            <Show when={tab() === "browse"}>
              <div class="px-5 pb-2">
                <input
                  type="search"
                  enterkeyhint="search"
                  autocorrect="off"
                  autocapitalize="off"
                  spellcheck={false}
                  placeholder="Search plugins…"
                  value={query()}
                  onInput={(e) => setQuery(e.currentTarget.value)}
                  class="w-full rounded-lg bg-(--color-outl-border)/30 px-3 py-2 text-subheadline text-(--color-outl-fg) outline-none"
                />
              </div>
              <div class="px-5 pb-2 text-footnote text-(--color-outl-fg-dim)">
                <AutoUpdateToggle onError={props.onMessage} />
              </div>
              <div class="ios-scroll max-h-[58vh] min-h-0 flex-1 overflow-y-auto">
                <For each={filtered()}>
                  {(i) => (
                    <div class="border-t border-(--color-outl-border)/40 px-5 py-3">
                      <div class="flex items-start gap-3">
                        <div class="min-w-0 flex-1">
                          <div class="flex items-center gap-2">
                            <span class="text-subheadline font-medium text-(--color-outl-fg)">
                              {i.name}
                            </span>
                            <Show when={i.installed}>
                              <span
                                class={`rounded px-1.5 py-0.5 text-micro ${
                                  i.enabled
                                    ? "bg-(--color-outl-accent)/15 text-(--color-outl-accent)"
                                    : "bg-(--color-outl-border)/40 text-(--color-outl-fg-dim)"
                                }`}
                              >
                                {i.enabled ? "installed" : "disabled"}
                                {i.installed_version ? ` ${i.installed_version}` : ""}
                              </span>
                            </Show>
                          </div>
                          <p class="mt-0.5 text-footnote text-(--color-outl-fg-dim)">
                            {i.description}
                          </p>
                          <Show when={i.paused}>
                            {(line) => (
                              <p class="mt-1 text-caption1 text-(--color-outl-destructive)">
                                {line()}
                              </p>
                            )}
                          </Show>
                          <Show when={registryInstallBlocked(i)}>
                            {(reason) => (
                              <p class="mt-1 text-caption1 text-(--color-outl-fg-dim)">
                                Needs a newer outl · {reason()}
                              </p>
                            )}
                          </Show>
                          <Show when={registryUpdate(i)?.blocked}>
                            {(reason) => (
                              <p class="mt-1 text-caption1 text-(--color-outl-fg-dim)">
                                Update {registryUpdate(i)?.version} needs a newer outl · {reason()}
                              </p>
                            )}
                          </Show>
                          <Show when={registryUpdate(i) && updates.pending()?.id === i.id ? updates.pending() : null}>
                            {(ask) => (
                              <div class="mt-2 rounded-lg border border-(--color-outl-border) px-3 py-2 text-caption1 text-(--color-outl-fg)">
                                <p role="alert">Version {ask().version} asks for new permissions:</p>
                                <ul class="mt-1 font-mono text-micro text-(--color-outl-fg-dim)">
                                  <For each={ask().permissions}>{(p) => <li>{p}</li>}</For>
                                </ul>
                                <div class="mt-2 flex gap-2">
                                  <button
                                    type="button"
                                    disabled={busyId() !== null}
                                    onClick={() => void updates.allow()}
                                    class="rounded-full bg-(--color-outl-accent) px-2.5 py-1 font-medium text-(--color-outl-accent-fg) active:opacity-80 disabled:opacity-50"
                                  >
                                    Allow and update
                                  </button>
                                  <button
                                    type="button"
                                    disabled={updates.updating() !== null}
                                    onClick={updates.decline}
                                    class="rounded-full border border-(--color-outl-border) px-2.5 py-1 active:opacity-60"
                                  >
                                    Not now
                                  </button>
                                </div>
                              </div>
                            )}
                          </Show>
                          <Show when={i.permissions.length > 0}>
                            <div class="mt-1 font-mono text-micro text-(--color-outl-fg-dim)/70">
                              {i.permissions.join(", ")}
                            </div>
                          </Show>
                        </div>
                        <div class="shrink-0">
                          <Show
                            when={i.installed}
                            fallback={
                              <button
                                type="button"
                                disabled={busyId() === i.id || registryInstallBlocked(i) !== null}
                                onClick={() => void install(i)}
                                class="rounded-full bg-(--color-outl-accent) px-3 py-1.5 text-footnote font-medium text-(--color-outl-accent-fg) active:opacity-80 disabled:opacity-50"
                              >
                                {busyId() === i.id ? "…" : "Install"}
                              </button>
                            }
                          >
                            <div class="flex flex-col items-end gap-1">
                              <Show when={registryUpdate(i)?.blocked === null ? registryUpdate(i) : null}>
                                {(u) => (
                                  <button
                                    type="button"
                                    disabled={busyId() === i.id}
                                    aria-label={`Update to ${u().version}, ${i.name}`}
                                    onClick={() =>
                                      void updates.start({
                                        id: i.id,
                                        name: i.name,
                                        from: i.installed_version ?? "",
                                        to: u().version,
                                      })
                                    }
                                    class="rounded-full bg-(--color-outl-accent) px-2.5 py-1 text-caption1 font-medium text-(--color-outl-accent-fg) active:opacity-80 disabled:opacity-50"
                                  >
                                    {updates.updating() === i.id ? "updating…" : `Update to ${u().version}`}
                                  </button>
                                )}
                              </Show>
                              <Show when={i.paused}>
                                <button
                                  type="button"
                                  disabled={busyId() === i.id}
                                  onClick={() => void resume(i)}
                                  class="rounded-full bg-(--color-outl-accent) px-2.5 py-1 text-caption1 font-medium text-(--color-outl-accent-fg) active:opacity-80 disabled:opacity-50"
                                >
                                  Resume
                                </button>
                              </Show>
                              <button
                                type="button"
                                onClick={() => toggleSettings(i.id)}
                                class="rounded-full border border-(--color-outl-border) px-2.5 py-1 text-caption1 text-(--color-outl-fg) active:opacity-60"
                              >
                                {settingsFor() === i.id ? "Close" : "Settings"}
                              </button>
                              <button
                                type="button"
                                disabled={busyId() === i.id}
                                onClick={() => void toggle(i)}
                                class="rounded-full border border-(--color-outl-border) px-2.5 py-1 text-caption1 text-(--color-outl-fg) active:opacity-60 disabled:opacity-50"
                              >
                                {i.enabled ? "Disable" : "Enable"}
                              </button>
                              <button
                                type="button"
                                disabled={busyId() === i.id}
                                onClick={() => void remove(i)}
                                class="px-2.5 py-1 text-caption1 text-(--color-outl-destructive) active:opacity-60 disabled:opacity-50"
                              >
                                Remove
                              </button>
                            </div>
                          </Show>
                        </div>
                      </div>
                      <Show when={i.installed && settingsFor() === i.id}>
                        <div class="mt-3 border-t border-(--color-outl-border)/40 pt-3">
                          <PluginUpdateInfo
                            pluginId={i.id}
                            installed={i.installed_version}
                            busy={busyId() !== null}
                            updating={updates.updating() === i.id}
                            onUpdate={(req) => void updates.start(req)}
                          />
                          <PluginSettings pluginId={i.id} />
                        </div>
                      </Show>
                    </div>
                  )}
                </For>
                <Show when={!loading() && filtered().length === 0}>
                  <div class="px-5 py-8 text-center text-code text-(--color-outl-fg-dim)">
                    No plugins found.
                  </div>
                </Show>
                <div class="px-5 py-3 text-center text-caption2 text-(--color-outl-fg-dim)/70">
                  Official plugins from plugins.outl.app
                </div>
              </div>
            </Show>

            {/* Commands */}
            <Show when={tab() === "commands"}>
              <div class="ios-scroll max-h-[62vh] min-h-0 flex-1 overflow-y-auto">
                <For each={commands()}>
                  {(cmd) => (
                    <button
                      type="button"
                      disabled={busy()}
                      onClick={() => void run(cmd)}
                      class="block w-full border-t border-(--color-outl-border)/40 px-5 py-3 text-left active:bg-(--color-outl-border)/30 disabled:opacity-50"
                    >
                      <div class="text-subheadline font-medium text-(--color-outl-fg)">
                        {cmd.title}
                      </div>
                      <div class="font-mono text-caption2 text-(--color-outl-fg-dim)/70">
                        {cmd.plugin_id} · {cmd.command_id}
                      </div>
                    </button>
                  )}
                </For>
                <Show when={commands().length === 0}>
                  <div class="px-5 py-8 text-center text-code text-(--color-outl-fg-dim)">
                    No commands yet. Install a plugin from Browse.
                  </div>
                </Show>
              </div>
            </Show>
          </div>
        </div>
        <ConfirmDialog
          open={confirmUpdate.pending() !== null}
          title={confirmCopy().title}
          message={confirmCopy().message}
          confirmLabel="Update"
          tone="accent"
          onConfirm={() => confirmUpdate.answer(true)}
          onCancel={() => confirmUpdate.answer(false)}
        />
      </Portal>
    </Show>
  );
}

function TabButton(props: {
  label: string;
  active: boolean;
  onTap: () => void;
}) {
  return (
    <button
      type="button"
      onClick={props.onTap}
      class={`rounded-full px-3 py-1 text-code font-medium ${
        props.active
          ? "bg-(--color-outl-accent) text-(--color-outl-accent-fg)"
          : "text-(--color-outl-fg-dim) active:opacity-60"
      }`}
    >
      {props.label}
    </button>
  );
}

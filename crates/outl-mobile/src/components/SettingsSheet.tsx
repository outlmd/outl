import { type JSX, Match, Show, Switch, createEffect, createSignal, untrack } from "solid-js";
import {
  clearCountsInStore,
  isOrderLocked,
  lockOrderInStore,
  orderedMiddleActions,
  orderedMiddleFromStore,
  unlockOrderInStore,
} from "@outl/shared/toolbar";
import {
  getTelemetryEnabled,
  setTelemetryEnabled,
} from "@outl/shared/api/telemetry";
import type { PeerStatusDto } from "@outl/shared/api/types";
import { CRASH_REPORTS_SETTING } from "@outl/shared/onboarding";
import { diagramsMode, setDiagramsMode, type DiagramsMode } from "@outl/shared/diagram";
import { peersOnlineCount } from "@outl/shared/peers";
import { setStreamEnabled, streamEnabled } from "@outl/shared/journal-stream";

import { haptic } from "../lib/haptics";
import { describeWindow, listBgSyncWindows, type BgSyncWindow } from "../lib/bg-sync-windows";
import { getEditorDiagrams, getJournalTitleFormat, setEditorDiagrams } from "../lib/api";
import { BackgroundSyncSection } from "./settings/BackgroundSyncSection";
import { DiagramsPage } from "./settings/DiagramsPage";
import {
  ActionRow,
  DoneButton,
  InsetGroup,
  NavRow,
  SubpageHeader,
  SwitchRow,
} from "./settings/ios-list";
import { JournalTitlePage } from "./settings/JournalTitlePage";

type Page = "root" | "background-sync" | "journal-title" | "diagrams";

const PAGE_TITLE: Record<Exclude<Page, "root">, string> = {
  "background-sync": "Background Sync",
  "journal-title": "Journal Title",
  diagrams: "Diagrams",
};

/**
 * `<SettingsSheet />` — mobile's preferences screen.
 *
 * A full-screen page, not a card: a grouped list with pushed subpages,
 * the shape of iOS Settings. The name and the file stay from when it was
 * a bottom sheet. It is the one surface here that holds preferences
 * rather than workspace content. There is no router: `page` is a local
 * signal and resets to the root on every open.
 *
 * The toolbar rows and Continuous Journal are **per-device UI state in
 * `localStorage`**: two devices disagreeing about their own toolbar
 * layout is not a conflict to reconcile (root `CLAUDE.md` invariant 7).
 *
 * **Three rows are not that, and each reaches for a Tauri command.**
 * Diagrams are per-device as well but live in `config.toml`
 * (`[editor] diagrams`), so the desktop on this machine sees the same
 * choice. The journal title format is the same kind of row
 * (`[calendar] journal_title_format`, display only), and the backend
 * refuses a pattern that does not validate. Crash reports go further. The
 * flag cannot be `localStorage` because nothing in the webview reads it:
 * `outl-telemetry` reads `[telemetry] enabled` out of the global config at
 * **process start**, before a workspace or a webview exists (RFC 0377
 * section 4). It is also consent rather than a preference, which is why
 * the phone has to offer it at all: there is no `outl` binary on iOS, so
 * this toggle is the only opt-out a mobile user has.
 *
 * The setting's logic is not in here. The flag's one writer is
 * `outl_tauri_shared::commands::telemetry::set_telemetry_enabled`, and
 * the words beside the toggle are `@outl/shared/onboarding`'s.
 */
export function SettingsSheet(props: {
  open: boolean;
  onClose: () => void;
  /** Hand over to `<DevicesSheet />`. This screen closes first: it sits at
   *  `z-[55]` and that one at `z-50`, so opening both paints pairing
   *  underneath it. */
  onOpenDevices: () => void;
  /** Hand over to `<TrashSheet />`; this screen closes first, like Devices. */
  onOpenTrash: () => void;
  /** Re-open the chrome walkthrough. It is shown once on a first
   *  launch, so Settings is where a user who dismissed it, or who
   *  installed before it existed, gets it back ([#574]). */
  onOpenGuide: () => void;
  /** The journal's own peer poll, handed down. `null` is "not probed yet",
   *  which must never read as "0 online". Never a second `peerStatus()`:
   *  that is a full workspace load (root invariant 15). */
  peers: PeerStatusDto[] | null;
}): JSX.Element {
  const [page, setPage] = createSignal<Page>("root");
  /** Content has scrolled under the header: show the hairline. */
  const [scrolled, setScrolled] = createSignal(false);
  /** The large title has left the viewport: the header names the page. */
  const [titleGone, setTitleGone] = createSignal(false);
  let scroller: HTMLDivElement | undefined;
  let largeTitle: HTMLHeadingElement | undefined;
  const [locked, setLocked] = createSignal(false);
  const [resetDone, setResetDone] = createSignal(false);
  /** `null` until the first read lands: the default is ON, so painting a
   *  switch before we know would show "off" to nobody and "on" to
   *  everyone, including someone who turned it off. */
  const [reports, setReports] = createSignal<boolean | null>(null);
  const [savingReports, setSavingReports] = createSignal(false);
  const [reportsError, setReportsError] = createSignal(false);
  const [diagrams, setDiagrams] = createSignal<DiagramsMode>(diagramsMode());
  /** What the config held at the last read or save. `""` is unset. */
  const [savedTitleFormat, setSavedTitleFormat] = createSignal("");
  /** `null` until the first read lands, so "no window has run yet" is never
   *  said about a list nobody has read. `nowMs` is fixed at the read. */
  const [bg, setBg] = createSignal<{ windows: BgSyncWindow[]; nowMs: number } | null>(null);

  // Re-read on every open. `<Show>` gates the markup, not the
  // component: `Journal` mounts this once and toggles `open`, so a
  // plain `createSignal(isOrderLocked())` in the body would read the
  // store a single time, at app start.
  //
  // Only `open` is tracked. `setDiagramsMode` below writes a signal this
  // body also reads, and a tracked read would re-run the effect on the
  // user's own pick and throw them back to the root page.
  createEffect(() => {
    if (!props.open) return;
    untrack(readOnOpen);
  });

  function onScroll() {
    if (!scroller) return;
    setScrolled(scroller.scrollTop > 0);
    // jsdom has no layout: a zero-height title never reads as scrolled away.
    const t = largeTitle;
    setTitleGone(
      page() === "root" && !!t && t.offsetHeight > 0 && scroller.scrollTop >= t.offsetTop + t.offsetHeight / 2,
    );
  }

  function goTo(next: Page) {
    setPage(next);
    if (scroller) scroller.scrollTop = 0;
    setScrolled(false);
    setTitleGone(false);
  }

  function readOnOpen() {
    goTo("root");
    setLocked(isOrderLocked());
    setResetDone(false);
    // This value lives in a file another process writes (`outl telemetry
    // off` on a paired desktop, a hand-edited `config.toml`), so a cached
    // answer here can be wrong without anything in this client having
    // changed it.
    void loadReports();
    // Never rejects: no host, or an older backend, is an empty list.
    void listBgSyncWindows().then((windows) => setBg({ windows, nowMs: Date.now() }));
    setDiagrams(diagramsMode());
    try {
      void getJournalTitleFormat()
        .then((value) => setSavedTitleFormat(value.trim()))
        .catch(() => {
          // The screen still renders, with the format unset.
        });
    } catch {
      // No host in a test.
    }
    try {
      void getEditorDiagrams()
        .then((value) => {
          const mode: DiagramsMode = value === "off" ? "off" : "pele";
          setDiagrams(mode);
          setDiagramsMode(mode);
        })
        .catch(() => {
          // The fence keeps the current mode.
        });
    } catch {
      // No host in a test. Leave the signal as it is.
    }
  }

  async function loadReports() {
    try {
      setReports(await getTelemetryEnabled());
      setReportsError(false);
    } catch {
      // Say "we could not read it" in the footer rather than falling back
      // to the default: the default is on, so a guess here tells
      // someone who opted out that they did not.
      setReports(null);
      setReportsError(true);
    }
  }

  /**
   * Flip crash reporting, moving the switch only once the write returns.
   * An optimistic flip that fails to save leaves a switch reading "off"
   * over a reporter that is still on.
   */
  async function toggleReports() {
    if (savingReports() || reports() === null) return;
    setSavingReports(true);
    haptic("light");
    try {
      setReports(await setTelemetryEnabled(!reports()));
      setReportsError(false);
    } catch {
      setReportsError(true);
    } finally {
      setSavingReports(false);
    }
  }

  function chooseDiagrams(mode: DiagramsMode) {
    haptic("selection");
    setDiagrams(mode);
    setDiagramsMode(mode);
    try {
      void setEditorDiagrams(mode).catch(() => {});
    } catch {
      // A missing host must not take the screen down.
    }
  }

  function toggleLock() {
    haptic("light");
    if (locked()) {
      unlockOrderInStore();
      setLocked(false);
      return;
    }
    // Freeze what the user is looking at today, not the cold-start
    // order: "lock" means "keep this".
    lockOrderInStore(orderedMiddleFromStore());
    setLocked(true);
  }

  function resetOrder() {
    clearCountsInStore();
    // A locked bar renders its frozen snapshot, so wiping the counts
    // alone would change nothing on screen. Re-freeze on the cold-start
    // order instead: the user asked for the default back, not to be
    // unlocked.
    if (locked()) lockOrderInStore(orderedMiddleActions({}));
    // The bar isn't on screen while this screen is, so nothing visible
    // confirms the tap. Say so in the footer.
    setResetDone(true);
  }

  /** Close first, then hand over: the target sits at another z-level. */
  function handOff(open: () => void) {
    props.onClose();
    open();
  }

  const onlineCount = () => (props.peers === null ? null : peersOnlineCount(props.peers));

  const lastRun = () => {
    const b = bg();
    if (b === null) return null;
    const newest = b.windows[0];
    return newest ? describeWindow(newest, b.nowMs).when : "None yet";
  };

  return (
    <Show when={props.open}>
      <div
        class="outl-fade-in fixed inset-0 z-[55] flex flex-col bg-(--color-outl-bg)"
        role="dialog"
        aria-label="Settings"
      >
        <div
          class="outl-chrome-type shrink-0 border-b px-2 motion-safe:transition-colors"
          classList={{
            "border-(--color-outl-border)": scrolled(),
            "border-transparent": !scrolled(),
          }}
          style={{
            "padding-top": "max(var(--safe-area-inset-top), 12px)",
            "padding-left": "max(var(--safe-area-inset-left), 0px)",
            "padding-right": "max(var(--safe-area-inset-right), 0px)",
          }}
        >
          <Show
            when={page() !== "root"}
            fallback={
              <div class="relative flex justify-end">
                <span
                  aria-hidden="true"
                  class="pointer-events-none absolute inset-x-0 top-0 flex min-h-11 items-center justify-center text-body font-semibold text-(--color-outl-fg) motion-safe:transition-opacity motion-safe:duration-150"
                  classList={{ "opacity-100": titleGone(), "opacity-0": !titleGone() }}
                >
                  Settings
                </span>
                <DoneButton onClick={props.onClose} />
              </div>
            }
          >
            <SubpageHeader
              title={PAGE_TITLE[page() as Exclude<Page, "root">]}
              backLabel="Settings"
              onBack={() => goTo("root")}
              onDone={props.onClose}
            />
          </Show>
        </div>

        <div
          ref={scroller}
          onScroll={onScroll}
          class="ios-scroll relative min-h-0 flex-1 overflow-y-auto"
          style={{
            "padding-bottom": "max(var(--safe-area-inset-bottom), 24px)",
            "padding-left": "max(var(--safe-area-inset-left), 0px)",
            "padding-right": "max(var(--safe-area-inset-right), 0px)",
          }}
        >
          <Switch>
            <Match when={page() === "root"}>
              <h1
                ref={largeTitle}
                class="outl-chrome-type px-8 pb-2 text-large-title font-semibold leading-tight text-(--color-outl-fg)"
              >
                Settings
              </h1>

              <InsetGroup header="Sync & Workspace">
                <NavRow
                  label="Devices & Sync"
                  value={
                    <Show when={onlineCount() !== null}>
                      {(_) => (
                        <>
                          <span
                            aria-hidden="true"
                            class="h-2 w-2 shrink-0 rounded-full"
                            style={{
                              background:
                                (onlineCount() ?? 0) > 0
                                  ? "var(--color-outl-accent-alt)"
                                  : "var(--color-outl-fg-dimmer)",
                            }}
                          />
                          {onlineCount()} online
                        </>
                      )}
                    </Show>
                  }
                  onClick={() => handOff(props.onOpenDevices)}
                />
                <NavRow
                  label="Background Sync"
                  value={lastRun()}
                  onClick={() => goTo("background-sync")}
                />
                <NavRow label="Trash" onClick={() => handOff(props.onOpenTrash)} />
              </InsetGroup>

              <InsetGroup
                header="Journal & Editor"
                footer="Continuous journal scrolls into previous days (this device only)."
              >
                <NavRow
                  label="Journal Title"
                  value={
                    savedTitleFormat() === "" ? (
                      "Default"
                    ) : (
                      <span class="truncate font-mono">{savedTitleFormat()}</span>
                    )
                  }
                  onClick={() => goTo("journal-title")}
                />
                <NavRow
                  label="Diagrams"
                  value={diagrams() === "off" ? "Off" : "Pele"}
                  onClick={() => goTo("diagrams")}
                />
                {/* Per device, in `localStorage` like the toolbar rows: it is
                    how this phone reads, not workspace content. On by default. */}
                <SwitchRow
                  on={streamEnabled()}
                  onToggle={() => {
                    haptic("light");
                    setStreamEnabled(!streamEnabled());
                  }}
                  label="Continuous Journal"
                />
              </InsetGroup>

              <InsetGroup
                header="Keyboard Toolbar"
                footer={
                  <Show
                    when={resetDone()}
                    fallback="Takes effect the next time the keyboard opens."
                  >
                    Order reset. It applies the next time the keyboard opens.
                  </Show>
                }
              >
                <SwitchRow on={locked()} onToggle={toggleLock} label="Lock Button Order" />
                <ActionRow label="Reset Button Order" onClick={resetOrder} />
              </InsetGroup>

              {/* Reporting is on by default and there is no `outl` binary on
                  this platform, so this row is the only opt-out a phone has
                  (RFC 0377 section 7). The copy is `@outl/shared`'s: the
                  desktop shows the identical sentences, and the same claim
                  goes to Apple and Google. One sentence for both failure
                  directions, because both end the same way: this device does
                  not know the flag's state. */}
              <InsetGroup
                header="Privacy & Help"
                footer={
                  <Show when={!reportsError()} fallback={CRASH_REPORTS_SETTING.unavailable}>
                    {CRASH_REPORTS_SETTING.summary}
                  </Show>
                }
              >
                <SwitchRow
                  on={reports() === true}
                  ariaLabel={CRASH_REPORTS_SETTING.title}
                  disabled={reports() === null || savingReports()}
                  onToggle={() => void toggleReports()}
                  label={CRASH_REPORTS_SETTING.title}
                />
                <NavRow label="What's What" onClick={() => handOff(props.onOpenGuide)} />
              </InsetGroup>
            </Match>

            <Match when={page() === "background-sync"}>
              <div class="outl-slide-in pt-2">
                <Show when={bg()}>
                  {(b) => <BackgroundSyncSection windows={b().windows} nowMs={b().nowMs} />}
                </Show>
              </div>
            </Match>

            <Match when={page() === "journal-title"}>
              <div class="outl-slide-in pt-2">
                <JournalTitlePage saved={savedTitleFormat()} onSaved={setSavedTitleFormat} />
              </div>
            </Match>

            <Match when={page() === "diagrams"}>
              <div class="outl-slide-in pt-2">
                <DiagramsPage value={diagrams()} onSelect={chooseDiagrams} />
              </div>
            </Match>
          </Switch>
        </div>
      </div>
    </Show>
  );
}

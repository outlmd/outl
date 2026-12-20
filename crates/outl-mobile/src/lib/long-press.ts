/**
 * Press-and-hold, as one implementation.
 *
 * Touch has no right-click, so long-press is how mobile opens a
 * context menu — on a block, and now on the page title. Two copies of
 * "how long is long" and "how far may the finger drift" drift apart,
 * and the user feels it as one of the two gestures being fussier than
 * the other for no reason they can name.
 *
 * So the recogniser owns everything a hold is: the timing, the drift,
 * the buzz when it lands, the click it leaves behind and the system
 * callout it must beat. A caller says what the hold opens and nothing
 * else; `bind()` hands it every handler at once.
 */

import { getOwner, onCleanup } from "solid-js";

import { haptic } from "./haptics";
import {
  nativeMenuInteraction,
  registerNativeMenuTarget,
  type NativeMenuTargetKind,
} from "./native-menu";
import { isTextField } from "./native-touch";
import { fingersDown } from "./pinch-spread";

/** Hold time before the gesture counts. iOS uses ~500ms for its own
 *  context menus; 450 lands just inside that so ours never feels
 *  slower than the system's. */
const HOLD_MS = 450;

/** How far the finger may travel before this is a scroll, not a hold.
 *  Fingers are not styluses: zero tolerance makes the gesture fail for
 *  anyone not resting their hand on the phone. */
const DRIFT_PX = 8;

export interface LongPressOptions {
  /** Fired once the hold completes. Return `false` to refuse it (there
   *  is nothing to open), which also skips the buzz: a haptic says
   *  something opened. */
  onLongPress: () => void | boolean;
  /** Skip the gesture entirely (e.g. the row is already editing). */
  disabled?: () => boolean;
  /** Skip one press that belongs to someone else, such as a ref or a
   *  link inside the row, which handles its own touch. */
  ignore?: (e: PointerEvent) => boolean;
  /** The hold opens a context menu on this kind of thing. The element is
   *  registered as a menu target (`lib/native-menu.ts`) for as long as
   *  the recogniser's owner lives. Where the OS recognises that hold
   *  itself (iOS's context menu interaction), a press arms no timer and
   *  buzzes nothing: `onLongPress` runs when native asks for the rows,
   *  and `disabled` keeps the element out of what native hit-tests.
   *  Leave it out for a hold that opens anything else (a sheet). */
  menu?: NativeMenuTargetKind;
}

/** Where a hold landed, in CSS px relative to the viewport. */
export interface PressAnchor {
  x: number;
  y: number;
  width: number;
  height: number;
}

/**
 * The last completed hold's anchor: the block's bullet when the row has
 * one, else a 1×1 rect at the finger.
 *
 * A menu the OS draws needs it (an iPad popover points its arrow at
 * it), and only the recogniser saw the finger, so it keeps the answer
 * for the menu its hold opens. Written by a completed hold the caller
 * accepted, read by `lib/native-menu.ts`, overwritten by the next hold.
 * A stale value only misplaces an arrow; it never decides what a menu
 * holds.
 */
let anchor: PressAnchor | null = null;

export function lastLongPressAnchor(): PressAnchor | null {
  return anchor;
}

/** Tests only: forget the last hold. */
export function resetLongPressAnchor(): void {
  anchor = null;
}

const BULLET = "[data-block-bullet]";

/** The bullet the hold belongs to, captured at pointerdown: the event's
 *  targets are only readable while it dispatches. */
function bulletFor(e: PointerEvent): Element | null {
  const target = e.target as Element | null | undefined;
  const host = e.currentTarget as Element | null | undefined;
  return (
    target?.closest?.(BULLET) ?? host?.querySelector?.(BULLET) ?? null
  );
}

function anchorOf(bullet: Element | null, x: number, y: number): PressAnchor {
  if (bullet?.isConnected) {
    const r = bullet.getBoundingClientRect();
    return { x: r.left, y: r.top, width: r.width, height: r.height };
  }
  return { x, y, width: 1, height: 1 };
}

/** Everything a pressable element needs, to spread onto it in one go. */
export interface LongPressBinding {
  onPointerDown: (e: PointerEvent) => void;
  onPointerMove: (e: PointerEvent) => void;
  onPointerUp: (e?: PointerEvent) => void;
  onPointerCancel: (e?: PointerEvent) => void;
  onPointerLeave: (e?: PointerEvent) => void;
  /** Refuses the OS callout over the element, except inside a field. */
  onContextMenu: (e: MouseEvent) => void;
  /** Registers a menu target's element; only on a `menu` binding. */
  ref?: (el: Element) => void;
  /** Capture phase, so the click a completed hold produces is eaten
   *  before any child sees it: a bullet or a checkbox that
   *  `stopPropagation`s its own tap never gets the chance to run. Solid
   *  ignores `onClickCapture`; `on:click` with `capture` is the form. */
  "on:click": { capture: true; handleEvent: (e: MouseEvent) => void };
}

export interface LongPressHandlers {
  onPointerDown: (e: PointerEvent) => void;
  onPointerMove: (e: PointerEvent) => void;
  onPointerUp: (e?: PointerEvent) => void;
  /** Drop a hold in flight. Same effect as lifting the finger, named
   *  for the callers that are not a pointer event (unmount, a sheet
   *  opening over the element). */
  cancel: () => void;
  /** True when the click that follows was produced by a completed
   *  hold, so the caller can swallow it. Reading it clears the flag. */
  consumedClick: () => boolean;
  /** Every handler at once, including the click swallow and the
   *  callout refusal. Prefer this to wiring the parts by hand. */
  bind: () => LongPressBinding;
}

/**
 * A press-and-hold recogniser over pointer events.
 *
 * Deliberately not a Solid directive: the call sites attach these to
 * very different elements (a block row, a header title, a page row, a
 * button), and a plain handler bag composes with whatever else those
 * elements need.
 */
export function createLongPress(opts: LongPressOptions): LongPressHandlers {
  let timer: number | undefined;
  let downX = 0;
  let downY = 0;
  let fired = false;
  // Pointers currently down on the element. A second finger means the
  // user is pinching or spreading, not holding, so the hold is dropped
  // and stays dropped until every finger is up. Ids, not a count: a
  // touch pointer fires `pointerleave` right after `pointerup`, and a
  // count decremented by both reads zero while a finger is still down.
  const down = new Set<number>();
  let bullet: Element | null = null;
  let target: { el: Element; dispose: () => void } | null = null;

  /** Registers `el` as this hold's menu target, replacing the last one. */
  function attach(el: Element | null | undefined) {
    if (!opts.menu || !el || target?.el === el) return;
    target?.dispose();
    target = {
      el,
      dispose: registerNativeMenuTarget(opts.menu, el, {
        open: opts.onLongPress,
        disabled: opts.disabled,
        // The native menu opened: the click the hold leaves behind, if
        // WebKit still delivers one, is eaten like a JS hold's.
        opened: () => {
          fired = true;
        },
      }),
    };
  }
  // A row disposed mid-hold (a peer edit re-keying `<For>`) is no
  // longer a target, so native's request for it answers nothing.
  if (opts.menu && getOwner()) {
    onCleanup(() => {
      target?.dispose();
      target = null;
    });
  }

  function cancel() {
    if (timer !== undefined) {
      window.clearTimeout(timer);
      timer = undefined;
    }
  }

  function release(e?: PointerEvent) {
    cancel();
    if (e) down.delete(e.pointerId);
    else down.clear();
  }

  function onPointerDown(e: PointerEvent) {
    // The primary pointer starts a new gesture, so an id whose up never
    // reached us (the row re-rendered under the finger) cannot leave
    // every later hold refused.
    if (e.isPrimary) down.clear();
    down.add(e.pointerId);
    if (down.size > 1) {
      cancel();
      return;
    }
    // A new press clears a flag a hold left behind with no click after
    // it (the OS took the touch), so this tap is not swallowed for it.
    fired = false;
    if (opts.disabled?.() || opts.ignore?.(e)) return;
    const host = e.currentTarget as Element | null | undefined;
    if (opts.menu && host && nativeMenuInteraction()) {
      // Native recognises the hold; a binding with no `ref` still
      // becomes a target on its first touch.
      attach(host);
      return;
    }
    downX = e.clientX;
    downY = e.clientY;
    bullet = bulletFor(e);
    cancel();
    timer = window.setTimeout(() => {
      timer = undefined;
      // A second finger on a neighbouring row never reached this
      // element's handlers (touch pointers stay with the element they
      // started on), so the hold also asks the document-wide count.
      if (fingersDown() > 1) return;
      fired = true;
      // Written before `onLongPress`, which may open a menu that reads
      // it synchronously; put back if the caller refuses the hold.
      const previous = anchor;
      anchor = anchorOf(bullet, downX, downY);
      if (opts.onLongPress() !== false) haptic("medium");
      else anchor = previous;
    }, HOLD_MS);
  }

  function onPointerMove(e: PointerEvent) {
    if (timer === undefined) return;
    if (
      Math.abs(e.clientX - downX) > DRIFT_PX ||
      Math.abs(e.clientY - downY) > DRIFT_PX
    ) {
      cancel();
    }
  }

  function consumedClick() {
    const was = fired;
    fired = false;
    return was;
  }

  return {
    onPointerDown,
    onPointerMove,
    onPointerUp: release,
    cancel,
    consumedClick,
    bind: () => ({
      ...(opts.menu ? { ref: attach } : {}),
      onPointerDown,
      onPointerMove,
      onPointerUp: release,
      onPointerCancel: release,
      onPointerLeave: release,
      onContextMenu(e: MouseEvent) {
        if (!isTextField(e.target)) e.preventDefault();
      },
      "on:click": {
        capture: true,
        handleEvent(e: MouseEvent) {
          if (!consumedClick()) return;
          e.preventDefault();
          e.stopPropagation();
        },
      },
    }),
  };
}

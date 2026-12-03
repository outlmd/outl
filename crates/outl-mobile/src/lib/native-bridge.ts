/**
 * The handshake every native-to-page value goes through: the safe-area
 * insets (`lib/safe-area.ts`) and the system text size
 * (`lib/text-scale.ts`).
 *
 * The page can boot before or after native measures the value, so both
 * directions are covered, and the names are fixed by `name` so the Swift
 * and Kotlin sides can find them:
 *
 * - `window.__outl<Name>`: the last value native pushed. Survives until JS
 *   boots, so a push that lands before the app is not lost.
 * - `window.__outlApply<Name>(raw)`: installed here; native calls it on
 *   every change.
 * - `window.Outl<Name>.get()`: Android's `@JavascriptInterface`, read
 *   synchronously at boot.
 * - `webkit.messageHandlers.outl<Name>`: iOS cannot be read synchronously,
 *   so the page posts to it and native answers with a push.
 *
 * A browser has none of these, and then nothing is applied: each caller's
 * stylesheet carries the fallback.
 *
 * The page can also ask native to *do* something (present a menu) with
 * {@link postToNative}, through the same names: iOS's
 * `webkit.messageHandlers.outl<Name>` and Android's `window.Outl<Name>`,
 * whose `post(json)` takes the request. Native answers, if it has to,
 * through `window.__outlApply<Name>`.
 */

type Handler = { postMessage?: (m: unknown) => void };

/** The globals one bridge named `N` reads and writes. All optional: a
 *  browser has none of them. */
export type NativeBridgeGlobals<N extends string> = {
  [K in `__outl${N}`]?: unknown;
} & {
  [K in `__outlApply${N}`]?: (raw: unknown) => void;
} & {
  [K in `Outl${N}`]?: { get?: () => string };
} & {
  webkit?: { messageHandlers?: Record<string, Handler | undefined> };
};

/**
 * Wires the bridge `name` once, at app boot. Applies whatever native
 * already pushed or can answer synchronously, asks iOS to push if it has
 * not, and registers the hook native calls on every later change.
 * `apply` receives the raw payload (an object, or Android's JSON string);
 * parsing it is the caller's job.
 */
export function installNativeBridge<N extends string>(
  name: N,
  apply: (raw: unknown) => void,
  win: Window = window,
): void {
  const g = win as unknown as Record<string, unknown> & {
    webkit?: { messageHandlers?: Record<string, Handler | undefined> };
  };
  const latest = `__outl${name}`;
  g[`__outlApply${name}`] = (raw: unknown) => {
    g[latest] = raw;
    apply(raw);
  };

  let initial: unknown = g[latest];
  if (initial === undefined) {
    try {
      const android = g[`Outl${name}`] as { get?: () => string } | undefined;
      initial = android?.get?.();
    } catch {
      initial = undefined;
    }
  }
  if (initial !== undefined) apply(initial);

  // iOS replies through `__outlApply<Name>`, which is already installed above.
  try {
    g.webkit?.messageHandlers?.[`outl${name}`]?.postMessage?.(null);
  } catch {
    // Handler not registered yet: native pushes when it registers.
  }
}

/**
 * Sends `payload` to the native side of the bridge `name`: iOS's
 * `outl<Name>` message handler (as an object), else Android's
 * `Outl<Name>.post` (as JSON). `false` when neither exists or the call
 * throws, so the caller can fall back to its web path instead of
 * waiting for an answer that will never come.
 */
export function postToNative(
  name: string,
  payload: unknown,
  win: Window = window,
): boolean {
  const g = win as unknown as Record<string, unknown> & {
    webkit?: { messageHandlers?: Record<string, Handler | undefined> };
  };
  try {
    const ios = g.webkit?.messageHandlers?.[`outl${name}`];
    if (ios?.postMessage) {
      ios.postMessage(payload);
      return true;
    }
    const android = g[`Outl${name}`] as { post?: (json: string) => void } | undefined;
    if (android?.post) {
      android.post(JSON.stringify(payload));
      return true;
    }
  } catch {
    // A handler that throws is as absent as one that is not there.
  }
  return false;
}

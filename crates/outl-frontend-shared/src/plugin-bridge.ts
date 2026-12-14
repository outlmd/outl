/**
 * The gate between a plugin page's sandboxed iframe and the host.
 *
 * A plugin page view runs untrusted script in an opaque-origin frame
 * (`sandbox="allow-scripts"`, never `allow-same-origin`). The one way back
 * out is `parent.postMessage({ type: "outl:command", command, args }, "*")`,
 * and every such message passes through {@link acceptBridgeMessage} before
 * anything reaches the backend. Both GUI clients use it, so "what may a
 * plugin page ask for" has one owner.
 *
 * The rules are all refusals: the message must come from *that* frame, name
 * a command the plugin declared, and carry a small plain-object payload.
 * The backend checks again; this gate keeps a hostile frame from spending
 * IPC round-trips on messages that were never going to be allowed.
 */

/**
 * Largest `JSON.stringify(args)` a bridge message may carry, in UTF-8 bytes:
 * the unit the backend counts, so a payload this gate passes is never
 * refused there for its size.
 */
export const MAX_BRIDGE_ARGS_BYTES = 16 * 1024;

/** The `message` event fields the gate reads (a `MessageEvent` satisfies it). */
export interface BridgeEvent {
  source: unknown;
  data: unknown;
}

/** A bridge message that passed every check. */
export interface BridgeCommand {
  command: string;
  args: Record<string, unknown>;
}

function isPlainObject(v: unknown): v is Record<string, unknown> {
  if (typeof v !== "object" || v === null || Array.isArray(v)) return false;
  const proto = Object.getPrototypeOf(v);
  return proto === Object.prototype || proto === null;
}

/**
 * Accept a `message` event only if it is a declared command from
 * `frameWindow`; `null` otherwise. Never throws: a payload that cannot be
 * serialised (a cycle, a `BigInt`) is a refusal like any other.
 */
export function acceptBridgeMessage(
  ev: BridgeEvent,
  frameWindow: unknown,
  declared: readonly string[],
): BridgeCommand | null {
  // A missing frame must not match a `null` source (a message from a
  // closed window).
  if (!frameWindow || ev.source !== frameWindow) return null;
  const data = ev.data;
  if (!isPlainObject(data) || data.type !== "outl:command") return null;
  const { command } = data;
  if (typeof command !== "string" || !declared.includes(command)) return null;
  const args = data.args === undefined ? {} : data.args;
  if (!isPlainObject(args)) return null;
  try {
    if (new TextEncoder().encode(JSON.stringify(args)).length > MAX_BRIDGE_ARGS_BYTES) return null;
  } catch {
    return null;
  }
  return { command, args };
}

/** Most bridge messages one frame may have accepted in a rolling second. */
export const MAX_BRIDGE_MESSAGES_PER_SECOND = 20;

export interface BridgeRateLimitOptions {
  max?: number;
  windowMs?: number;
  /** The clock, in milliseconds; injected so a test does not wait. */
  now?: () => number;
}

/**
 * A sliding-window limiter for one frame's bridge messages.
 *
 * {@link acceptBridgeMessage} says whether a message is *well formed*; this
 * says whether the frame is asking too often. A hostile page that loops on
 * `postMessage` would otherwise spend an IPC round-trip per message. Only
 * accepted messages are recorded, so a flood that is being dropped does not
 * extend its own lockout.
 */
export function createBridgeRateLimit({
  max = MAX_BRIDGE_MESSAGES_PER_SECOND,
  windowMs = 1000,
  now = Date.now,
}: BridgeRateLimitOptions = {}) {
  let accepted: number[] = [];
  return {
    allow(): boolean {
      const t = now();
      accepted = accepted.filter((at) => t - at < windowMs);
      if (accepted.length >= max) return false;
      accepted.push(t);
      return true;
    },
    reset() {
      accepted = [];
    },
  };
}

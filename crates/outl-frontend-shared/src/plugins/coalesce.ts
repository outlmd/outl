/**
 * One call in flight, and at most one more queued behind it.
 *
 * The `onOp` hook sweep drains every op since the last sweep, so a sweep
 * asked for while another runs is not redundant: the edit that asked may
 * have committed after the running one read the log. Dropping it would leave
 * that op undispatched until the next edit. Instead every caller that
 * arrives during a flight shares ONE trailing call, started when the
 * current one ends (success or failure). A host that never answers keeps
 * the first call pending and nothing else is ever started.
 *
 * The trailing call has one answer for many callers. The first of them gets
 * it whole; the others get `repeat(reply)`, so a reply's one-shot effects
 * (an overlay, an error toast) are played once, not once per caller.
 */
export function createCoalesced<A extends unknown[], R>(
  call: (...args: A) => Promise<R>,
  repeat: (reply: R) => R = (reply) => reply,
): (...args: A) => Promise<R> {
  let running = false;
  let queued: { args: A; waiters: Array<{ ok: (r: R) => void; fail: (e: unknown) => void }> } | null =
    null;

  function start(args: A): Promise<R> {
    running = true;
    // `Promise.resolve` also covers a call that throws or returns no promise.
    let p: Promise<R>;
    try {
      p = Promise.resolve(call(...args));
    } catch (e) {
      p = Promise.reject(e);
    }
    const done = () => {
      running = false;
      const next = queued;
      queued = null;
      if (!next) return;
      start(next.args).then(
        (r) => next.waiters.forEach((w, i) => w.ok(i === 0 ? r : repeat(r))),
        (e) => next.waiters.forEach((w) => w.fail(e)),
      );
    };
    p.then(done, done);
    return p;
  }

  return (...args) => {
    if (!running) return start(args);
    return new Promise<R>((ok, fail) => {
      if (queued) {
        queued.args = args;
        queued.waiters.push({ ok, fail });
      } else {
        queued = { args, waiters: [{ ok, fail }] };
      }
    });
  };
}

/**
 * The one owner of the journal stream's `IntersectionObserver`s.
 *
 * Two jobs: tell the stream when the user is near the end of what is
 * loaded (the sentinel), and tell the header which day is at the top
 * (the day headings). Neither moves focus; reading is not editing.
 */

/** Wide bottom margin so the next batch lands before the edge is reached, momentum scroll included. */
const SENTINEL_LOOKAHEAD = 1.5;
const SENTINEL_ROOT_MARGIN = `0px 0px ${SENTINEL_LOOKAHEAD * 100}% 0px`;

export interface SentinelHandle {
  /**
   * Arm for the next entry. Call after the batch has rendered: the
   * observer is not re-armed on its own, so one scroll cannot ask twice.
   * A frame later the sentinel is measured again, because a short day
   * can leave it inside the margin and the observer fires only on change.
   */
  rearm(): void;
  disconnect(): void;
}

export function observeSentinel(el: HTMLElement, root: HTMLElement, onEnter: () => void): SentinelHandle {
  let armed = true;
  let dead = false;
  let frame = 0;

  const fire = () => {
    if (!armed || dead) return;
    armed = false;
    onEnter();
  };

  const io = new IntersectionObserver(
    (entries) => {
      if (entries.some((e) => e.isIntersecting)) fire();
    },
    { root, rootMargin: SENTINEL_ROOT_MARGIN },
  );
  io.observe(el);

  const nearEdge = () => {
    const r = root.getBoundingClientRect();
    return el.getBoundingClientRect().top <= r.bottom + r.height * SENTINEL_LOOKAHEAD;
  };

  return {
    rearm() {
      if (dead) return;
      armed = true;
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => {
        if (armed && !dead && nearEdge()) fire();
      });
    },
    disconnect() {
      dead = true;
      cancelAnimationFrame(frame);
      io.disconnect();
    },
  };
}

export interface DayHeadingsHandle {
  observe(heading: HTMLElement): void;
  unobserve(heading: HTMLElement): void;
  disconnect(): void;
}

/** Headings carry `data-stream-day="<slug>"`. `onTopDay` fires when the topmost visible one changes. */
export function observeDayHeadings(root: HTMLElement, onTopDay: (slug: string) => void): DayHeadingsHandle {
  const visible = new Set<HTMLElement>();
  let last: string | null = null;

  const io = new IntersectionObserver(
    (entries) => {
      for (const e of entries) {
        const t = e.target as HTMLElement;
        if (e.isIntersecting) visible.add(t);
        else visible.delete(t);
      }
      let top: HTMLElement | null = null;
      let topY = Infinity;
      for (const h of visible) {
        const y = h.getBoundingClientRect().top;
        if (y < topY) {
          topY = y;
          top = h;
        }
      }
      const slug = top?.dataset.streamDay;
      if (slug && slug !== last) {
        last = slug;
        onTopDay(slug);
      }
    },
    { root, rootMargin: "0px 0px -70% 0px" },
  );

  return {
    observe: (h) => io.observe(h),
    unobserve: (h) => {
      io.unobserve(h);
      visible.delete(h);
    },
    disconnect: () => io.disconnect(),
  };
}

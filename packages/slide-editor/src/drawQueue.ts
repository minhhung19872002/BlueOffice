/**
 * Drawing of many small slides (thumbnails, slide sorter): only those near the visible part of
 * their list, a few at a time, so that keys and clicks come in between.
 */

type Near = (near: boolean) => void;

interface Watcher {
  observer: IntersectionObserver;
  of: Map<Element, Near>;
}

const watchers = new WeakMap<Element, Watcher>();

/** The element `el` scrolls in. */
function scroller(el: Element): Element {
  for (let p = el.parentElement; p; p = p.parentElement) {
    if (/auto|scroll/.test(getComputedStyle(p).overflowY)) return p;
  }
  return document.documentElement;
}

/**
 * Tells whether `el` is within a screen of the visible part of its list, now and whenever it
 * changes. Without a way to know, it always is. Returns the end of the watch.
 */
export function watchNear(el: Element, tell: Near): () => void {
  if (typeof IntersectionObserver === 'undefined') {
    tell(true);
    return () => undefined;
  }
  const root = scroller(el);
  let w = watchers.get(root);
  if (!w) {
    const of = new Map<Element, Near>();
    const observer = new IntersectionObserver(
      (entries) => {
        for (const e of entries) of.get(e.target)?.(e.isIntersecting);
      },
      { root: root === document.documentElement ? null : root, rootMargin: '100% 0px' },
    );
    w = { observer, of };
    watchers.set(root, w);
  }
  const { observer, of } = w;
  of.set(el, tell);
  observer.observe(el);
  return () => {
    of.delete(el);
    observer.unobserve(el);
  };
}

const waiting = new Map<Element, () => Promise<void>>();
/** Drawing is mostly waiting for the engine: a few slides wait together. */
const TOGETHER = 4;
let running = 0;

/** The waiting element nearest to the middle of the window. */
function nearest(): Element | undefined {
  const middle = window.innerHeight / 2;
  let best: Element | undefined;
  let least = Infinity;
  for (const el of waiting.keys()) {
    const box = el.getBoundingClientRect();
    const d = Math.abs((box.top + box.bottom) / 2 - middle);
    if (best === undefined || d < least) {
      best = el;
      least = d;
    }
  }
  return best;
}

/** Lets events that wait, input among them, go first. */
const pause = () => new Promise<void>((r) => setTimeout(r));

async function run(): Promise<void> {
  for (let el = nearest(); el; el = nearest()) {
    const draw = waiting.get(el);
    waiting.delete(el);
    // A slide that cannot be drawn stays blank.
    await draw?.().catch(() => undefined);
    await pause();
  }
  running -= 1;
}

/** Draws `el` when its turn comes; the result takes it out of the queue again. */
export function queueDraw(el: Element, draw: () => Promise<void>): () => void {
  waiting.set(el, draw);
  // After the others that come into view together.
  if (running < TOGETHER) {
    running += 1;
    void pause().then(run);
  }
  return () => {
    if (waiting.get(el) === draw) waiting.delete(el);
  };
}

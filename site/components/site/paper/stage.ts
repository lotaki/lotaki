import { drawRelief } from './draw';
import type { Drawn, Picture, PixelView, Sheet } from './types';

/*
 * Keeps every relief on the page moving. A relief says how it should look, and its sheets ease towards
 * that. There is one loop for all of them, and it only runs while one is on screen and motion is on.
 */

type Moving = Drawn & { order: number };
type Target = Drawn & { id: Sheet['id'] };

export type Relief = {
  canvas: HTMLCanvasElement;
  target: Target[];
  view: Picture['view'];
  now: Map<Sheet['id'], Moving>;
  onScreen: boolean;
  width: number;
  height: number;
  density: number;
};

const EASED = ['t', 'outline', 'x', 'y', 'lift', 'visible'] as const;
const GONE = 1.2;
const FRAME = 30;

const rgb = (hex: string) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);
const toTarget = (s: Sheet): Target => ({
  id: s.id,
  t: s.t,
  c: rgb(s.c),
  outline: s.outline ? 1 : 0,
  x: s.x ?? 0,
  y: s.y ?? 0,
  lift: s.lift ?? 0,
  visible: s.hidden ? 0 : 1,
});

const reliefs = new Map<Element, Relief>();
const listeners = new Set<() => void>();
let paused = false;
let reduced = false;
let time = 0;
let last = 0;
let frame = 0;
/** Drops when a computer can't keep up. */
let quality = 1;
let slowFrames = 0;
let watchers: { seen: IntersectionObserver; size: ResizeObserver } | undefined;

export const isPlaying = () => !paused && !reduced;
export function subscribe(listener: () => void) {
  watch();
  listeners.add(listener);
  return () => void listeners.delete(listener);
}
export function toggleMotion() {
  paused = !paused;
  changed();
}
function changed() {
  listeners.forEach((l) => l());
  reliefs.forEach(refresh);
  wake();
}

function watch() {
  if (watchers) return watchers;
  const query = matchMedia('(prefers-reduced-motion: reduce)');
  reduced = query.matches;
  query.addEventListener('change', () => {
    reduced = query.matches;
    changed();
  });
  watchers = {
    seen: new IntersectionObserver(
      (entries) => {
        for (const e of entries) {
          const r = reliefs.get(e.target);
          if (r) r.onScreen = e.isIntersecting;
          if (!r?.onScreen) continue;
          if (!isPlaying() || !r.now.size) ease(r, 1);
          paint(r);
        }
        wake();
      },
      { rootMargin: '80px' },
    ),
    size: new ResizeObserver((entries) => {
      for (const e of entries) {
        const r = reliefs.get(e.target);
        if (r) fit(r);
      }
    }),
  };
  return watchers;
}

export function add(canvas: HTMLCanvasElement): Relief {
  const { seen, size } = watch();
  const relief: Relief = {
    canvas,
    target: [],
    view: { seed: 1 },
    now: new Map(),
    onScreen: false,
    width: 0,
    height: 0,
    density: 1,
  };
  reliefs.set(canvas, relief);
  size.observe(canvas);
  seen.observe(canvas);
  return relief;
}

export function remove(relief: Relief) {
  reliefs.delete(relief.canvas);
  watchers?.size.unobserve(relief.canvas);
  watchers?.seen.unobserve(relief.canvas);
}

export function show(relief: Relief, { sheets, view }: Picture) {
  relief.target = sheets.map(toTarget);
  relief.view = view;
  refresh(relief);
}

/** Without motion there's no loop to catch up, so a change is drawn at once. */
function refresh(r: Relief) {
  if (isPlaying() || !r.onScreen) return;
  ease(r, 1);
  paint(r);
}

function ease(r: Relief, by: number) {
  const keep = new Set<Sheet['id']>();
  r.target.forEach((to, order) => {
    keep.add(to.id);
    let n = r.now.get(to.id);
    if (!n) {
      // a new sheet comes in from above, unless the whole pile is new
      const drop = by < 1 && r.now.size > 0;
      n = { ...to, order, t: drop ? Math.min(GONE, to.t + 0.35) : to.t };
      r.now.set(to.id, n);
    }
    n.order = order;
    n.c = n.c.map((x, i) => (Math.abs(to.c[i] - x) < 0.004 ? to.c[i] : x + (to.c[i] - x) * by));
    for (const k of EASED) {
      const gap = to[k] - n[k];
      n[k] = Math.abs(gap) > 0.002 ? n[k] + gap * by : to[k];
    }
  });
  r.now.forEach((n, id) => {
    if (keep.has(id)) return;
    n.visible -= n.visible * by;
    n.t += (GONE - n.t) * by;
    if (by >= 1 || n.visible < 0.02) r.now.delete(id);
  });
}

/** Its sheets from the bottom up. */
const inOrder = (r: Relief) => [...r.now].sort(([, a], [, b]) => a.order - b.order);

function pixelView(r: Relief): PixelView {
  const v = typeof r.view === 'function' ? r.view(r.width) : r.view;
  const { width: w, height: h } = r.canvas;
  const rx = w * (v.rx ?? 0.47);
  const ry = h * (v.ry ?? 0.43);
  return {
    x: w * (v.x ?? 0.5),
    y: h * (v.y ?? 0.47),
    rx,
    ry,
    unit: Math.min(rx, ry) * (v.scale ?? 0.95),
    seed: v.seed,
    density: r.density,
    time,
  };
}

function paint(r: Relief) {
  drawRelief(
    r.canvas,
    inOrder(r).map(([, sheet]) => sheet),
    pixelView(r),
  );
}

function fit(r: Relief) {
  r.width = r.canvas.clientWidth;
  r.height = r.canvas.clientHeight;
  if (!r.width) return;
  r.density = Math.min(devicePixelRatio, 2, 2600 / Math.max(r.width, r.height)) * quality;
  r.canvas.width = Math.round(r.width * r.density);
  r.canvas.height = Math.round(r.height * r.density);
  if (r.onScreen) paint(r);
}

const moving = () => [...reliefs.values()].filter((r) => r.onScreen && r.width);

function wake() {
  if (frame || !isPlaying() || !moving().length) return;
  last = performance.now();
  frame = requestAnimationFrame(tick);
}

function tick(now: number) {
  frame = 0;
  const visible = isPlaying() ? moving() : [];
  if (!visible.length) return;
  frame = requestAnimationFrame(tick);
  const passed = now - last;
  if (passed < FRAME) return;
  last = now;
  if (passed > 400) return;
  const step = Math.min(passed, 60);
  time += step / 1000;
  const by = 1 - Math.exp(-step / 190);
  for (const r of visible) {
    ease(r, by);
    paint(r);
  }
  slowFrames = passed > 58 ? slowFrames + 1 : Math.max(0, slowFrames - 1);
  if (slowFrames > 24 && quality > 0.45) {
    slowFrames = 0;
    quality *= 0.75;
    reliefs.forEach(fit);
  }
}

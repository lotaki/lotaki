'use client';

import { usePathname } from 'next/navigation';
import { useEffect, useRef, type MouseEvent, type ReactNode } from 'react';
import { useMotion } from './paper/relief';

/** You got here with Back or Forward, so the page scrolls to where you were. */
let returning = false;
if (typeof window !== 'undefined') addEventListener('popstate', () => (returning = true));
/** No page has been shown yet. The browser takes care of the first one. */
let first = true;
/** You came back to a place, and nothing there has the focus yet. */
let resuming = false;

/**
 * The menu and the footer stay when the page changes, and the focus would stay down there with them. So
 * a new page gets it, on the element with this id, and Back leaves it to the next Tab. Every layout calls
 * this, because each one has to hear about the last Back.
 */
function usePageFocus(main: string) {
  const path = usePathname();
  const before = useRef<string>(null);
  useEffect(() => {
    const same = before.current === path;
    before.current = path;
    const back = returning;
    returning = false;
    if (first || same) {
      first = false;
      return;
    }
    if (back) {
      resume();
      return;
    }
    resuming = false;
    const move = () => {
      const target = document.getElementById(location.hash.slice(1) || main);
      (target ?? document.getElementById(main))?.focus({ preventScroll: true });
    };
    let frame = requestAnimationFrame(() => (frame = requestAnimationFrame(move)));
    return () => cancelAnimationFrame(frame);
  }, [path, main]);

  useEffect(() => {
    const popped = () => {
      if (location.pathname !== before.current) return;
      returning = false;
      resume();
    };
    const settled = () => {
      resuming = false;
    };
    addEventListener('popstate', popped);
    addEventListener('keydown', tabFromView);
    addEventListener('pointerdown', settled);
    addEventListener('focusin', settled);
    return () => {
      removeEventListener('popstate', popped);
      removeEventListener('keydown', tabFromView);
      removeEventListener('pointerdown', settled);
      removeEventListener('focusin', settled);
    };
  }, []);
}

/** For a layout that isn't a `Shell`, such as the one of the docs. */
export function PageFocus({ on }: { on: string }) {
  usePageFocus(on);
  return null;
}

/** Everything the site's styles apply to. */
export function Shell({ children }: { children: ReactNode }) {
  const motion = useMotion();
  usePageFocus('main');
  return (
    <div className={motion ? 'site' : 'site off'} onClickCapture={followHash}>
      {children}
    </div>
  );
}

/** Lets go of the focus. The next Tab then starts from what's in the window. */
function resume() {
  (document.activeElement as HTMLElement | null)?.blur();
  resuming = true;
}

const CONTROLS = 'a[href], button, input, select, textarea, summary, [tabindex="0"]';
/** These stay in view wherever you are, so they don't say where that is. */
const ALWAYS_THERE =
  '.bar, .sd, #lotaki-bar, #nd-sidebar, #nd-toc, [data-toc-popover]';
const BARS = '.bar, #lotaki-bar, [data-toc-popover]';

/** After Back, Tab goes to the first control in the window, and Shift+Tab to the one before it. */
function tabFromView(e: KeyboardEvent) {
  if (e.key !== 'Tab' || e.altKey || e.ctrlKey || e.metaKey || !resuming) return;
  resuming = false;
  const controls = [...document.querySelectorAll<HTMLElement>(CONTROLS)].filter(
    (c) =>
      c.tabIndex >= 0 && !c.matches(':disabled') && c.checkVisibility({ visibilityProperty: true }),
  );
  const top = Math.max(
    0,
    ...[...document.querySelectorAll(BARS)].map((bar) => bar.getBoundingClientRect().bottom),
  );
  const inWindow = (c: HTMLElement) =>
    !c.closest(ALWAYS_THERE) && c.getBoundingClientRect().top >= top;
  const here = controls.findIndex((c) => inWindow(c) && takesFocus(c));
  if (here < 0) return;
  e.preventDefault();
  if (e.shiftKey) controls.slice(0, here).findLast(takesFocus);
  // only now does the page move, to the one it ended up on, and as far as the browser thinks it has to
  const target = document.activeElement as HTMLElement;
  target.blur();
  target.focus();
}

/** Some can't, such as a button in a closed menu. You only find out by trying. */
function takesFocus(control: HTMLElement) {
  control.focus({ preventScroll: true });
  return document.activeElement === control;
}

/**
 * Links within a page scroll there and take the focus along, which Next.js leaves behind on the link.
 * The same goes for a link to the page you're on. Only links to a part scroll smoothly, so Back and a reload still land at once.
 */
function followHash(e: MouseEvent) {
  if (e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
  const link = (e.target as Element).closest('a');
  const href = link?.getAttribute('href');
  if (href === location.pathname) {
    scrollTo({ top: 0, behavior: 'instant' });
    document.getElementById('main')?.focus({ preventScroll: true });
    return;
  }
  if (!href?.startsWith('#')) return;
  const target = document.getElementById(href.slice(1));
  target?.focus({ preventScroll: true });
  // Next.js does nothing when you're already at this address, even if you've scrolled away
  const again = location.hash === href;
  if (matchMedia('(prefers-reduced-motion: reduce)').matches) {
    if (again) target?.scrollIntoView();
    return;
  }
  const root = document.documentElement;
  root.classList.add('glide');
  const done = () => {
    clearTimeout(timer);
    removeEventListener('scrollend', done);
    root.classList.remove('glide');
  };
  const timer = setTimeout(done, 1500);
  addEventListener('scrollend', done);
  if (again) target?.scrollIntoView();
}

/** Shows up when you press Tab, and takes you past the menu. */
export const SkipLink = () => (
  <a
    className="skip"
    href="#main"
    onClick={(e) => {
      e.preventDefault();
      document.getElementById('main')?.focus();
    }}
  >
    Skip to the page
  </a>
);

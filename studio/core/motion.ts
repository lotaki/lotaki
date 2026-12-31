'use client';

import { useEffect, useRef, useSyncExternalStore } from 'react';
import { MOTION } from './first';
import { kept } from './kept';

/*
 * Whether things may move. You can pause everything from the menu or in Settings, which this browser keeps,
 * and it's off by itself when your computer asks for less motion.
 */
const listeners = new Set<() => void>();
const changed = () => listeners.forEach((l) => l());
const chosen = kept(MOTION);
/** What's kept, so a picture that moves doesn't ask the browser for it again and again. */
let paused: boolean | undefined;
const isPaused = () => (paused ??= !!chosen.read());
chosen.subscribe(() => {
  paused = !!chosen.read();
  changed();
});
let query: MediaQueryList | undefined;

const wantsLess = () => {
  if (!query) {
    query = matchMedia('(prefers-reduced-motion: reduce)');
    query.addEventListener('change', changed);
  }
  return query.matches;
};

export const isPlaying = () => !isPaused() && !wantsLess();
export const toggleMotion = () => chosen.write(isPaused() ? '' : 'still');
/** Runs when motion goes on or off. Returns a function that stops it. */
export function subscribeMotion(run: () => void) {
  listeners.add(run);
  return () => void listeners.delete(run);
}
export const useMotion = () => useSyncExternalStore(subscribeMotion, isPlaying, () => true);

/** Runs on a timer while motion is on and Studio is in front. */
export function useEvery(ms: number, run: () => void, on = true) {
  const latest = useRef(run);
  const motion = useMotion();
  useEffect(() => {
    latest.current = run;
  });
  useEffect(() => {
    if (!on || !motion) return;
    const timer = setInterval(() => !document.hidden && latest.current(), ms);
    return () => clearInterval(timer);
  }, [ms, on, motion]);
}

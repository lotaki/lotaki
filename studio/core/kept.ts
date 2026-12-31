import { useSyncExternalStore } from 'react';

/** Every name Studio keeps something under starts with this. */
const OURS = 'lotaki-studio-';
/** What the edition decides, by name. */
let fixed: Record<string, string> = {};
/** Takes what the edition decides, before anything is drawn. */
export const fix = (values: Record<string, string>) => void (fixed = values);
/** Whether the edition decides what's under this name, so nobody can choose it. */
export const isFixed = (name: string) => Object.hasOwn(fixed, name);

/** What the browser wouldn't keep, by name. It's gone when you reload. */
const held = new Map<string, string>();
/** Who wants to know when the words under a name change. */
const listeners = new Map<string, Set<() => void>>();
const tell = (name: string) => listeners.get(name)?.forEach((run) => run());

/**
 * Keeps a few words in this browser under a name. When the browser blocks its storage or has no room left,
 * they last until you reload. What the edition decided stays as it is.
 */
export function keep(name: string, words: string) {
  try {
    localStorage.setItem(name, words);
    held.delete(name);
  } catch {
    held.set(name, words);
  }
  tell(name);
}

/** The words under this name, or null when there are none. */
export function recall(name: string): string | null {
  const words = isFixed(name) ? fixed[name] : held.get(name);
  if (words !== undefined) return words;
  try {
    return localStorage.getItem(name);
  } catch {
    return null;
  }
}

/** A few words kept in this browser, the same for every part of Studio that reads them. */
export function kept(name: string) {
  const subscribe = (run: () => void) => {
    if (!listeners.has(name)) listeners.set(name, new Set());
    listeners.get(name)!.add(run);
    return () => void listeners.get(name)!.delete(run);
  };
  const read = () => recall(name) ?? '';
  return {
    read,
    subscribe,
    // the first drawing is made without a browser, where nothing is kept
    use: () => useSyncExternalStore(subscribe, read, () => ''),
    write: (words: string) => keep(name, words),
  };
}

/** The names of everything Studio keeps in this browser. */
export function keptNames() {
  const names = new Set(held.keys());
  try {
    for (const name of Object.keys(localStorage)) names.add(name);
  } catch {
    // it keeps nothing, so there's only what is held
  }
  return [...names].filter((name) => name.startsWith(OURS)).sort();
}

/** Forgets what's under these names. */
export function forget(names: string[]) {
  for (const name of names) {
    held.delete(name);
    try {
      localStorage.removeItem(name);
    } catch {
      // nothing was kept there
    }
    tell(name);
  }
}

'use client';

import { names, useAct, useService, type Asked } from '@lotaki/studio/ui';
import { createContext, useContext, useEffect, useRef, useState, type CSSProperties } from 'react';
import { sheetColor, type Agent, type Check, type Kit, type Settings, type SheetId, type Usual } from './share';

/** What you changed shows at once, and is saved one change after the other. */
export function useEdits(kept: Agent) {
  const service = useService('agents');
  const act = useAct();
  // by its number, because you can go to another agent while something is being saved
  const [mine, setMine] = useState<Record<number, Partial<Settings>>>({});
  const saving = useRef<Promise<unknown>>(Promise.resolve());
  /** How many changes of an agent couldn't be saved. */
  const lost = useRef<Record<number, number>>({});
  /** The agents with changes that aren't saved yet, once for each change. */
  const [waiting, setWaiting] = useState<number[]>([]);
  const { uid } = kept;
  const reset = () => setMine((now) => ({ ...now, [uid]: {} }));
  const edit = (settings: Partial<Settings>) => {
    setMine((now) => ({ ...now, [uid]: { ...now[uid], ...settings } }));
    setWaiting((now) => [...now, uid]);
    saving.current = saving.current.then(async () => {
      if (!(await act(() => service.change(uid, settings), ''))) {
        lost.current[uid] = (lost.current[uid] ?? 0) + 1;
        reset();
      }
      setWaiting((now) => now.toSpliced(now.indexOf(uid), 1));
    });
  };
  /** Runs something when every change is saved, and doesn't when one of them couldn't be. You've been told by then. */
  const saved = async <T,>(then: () => Promise<T>) => {
    const before = lost.current[uid];
    await saving.current;
    return lost.current[uid] === before ? then() : undefined;
  };
  return { agent: { ...kept, ...mine[uid] }, edit, saved, reset, isSaving: waiting.includes(uid) };
}

/**
 * When what you're on goes away, such as a button that did its job, the focus stays as near to it as it can. In
 * there it goes to what's marked with `data-near`, if anything is.
 */
export function useNearFocus() {
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    /** What you're on, and everything it's in. */
    let around: HTMLElement[] = [];
    const note = (e: FocusEvent) => {
      around = [];
      for (let at = e.target as HTMLElement; at !== box.current; at = at.parentElement!) around.push(at);
    };
    const look = new MutationObserver(() => {
      if (document.activeElement !== document.body || !around.length || around[0].isConnected) return;
      // the box itself has no place on the screen, so it can't have the focus. The editor in it can
      const region = around.find((at) => at.isConnected && at.matches('[aria-label]')) ?? (box.current!.firstElementChild as HTMLElement);
      const near = region.querySelector<HTMLElement>('[data-near]') ?? region;
      near.tabIndex = -1;
      near.focus({ preventScroll: true });
    });
    const builder = box.current!;
    builder.addEventListener('focusin', note);
    look.observe(builder, { childList: true, subtree: true });
    return () => {
      builder.removeEventListener('focusin', note);
      look.disconnect();
    };
  }, []);
  return box;
}

/** What the screens of the builder have in common. */
export type Building = Omit<ReturnType<typeof useEdits>, 'agent' | 'isSaving'> & {
  /** All of them, because two can't have the same name. */
  agents: Agent[];
  kit: Kit;
  usual: Asked<Usual | null>;
  /** What keeps it from going live, also what a plugin looked at. */
  stops: Check[];
  /** The sheet you point at, in the picture or in the settings. */
  touched: SheetId | null;
  /** How often you pressed Test on top. Each press is another run. */
  tries: number;
  /** How many of those have had their run, so coming back to Test doesn't start one. */
  tried: { current: number };
};
export const BuildingContext = createContext<Building | null>(null);
export const useBuilding = () => useContext(BuildingContext)!;

/**
 * What to put on a setting that has a sheet in the picture. Point at one and the other shows it too, and a
 * tick has the color of its sheet.
 */
export function useSheets() {
  const { touched, kit } = useBuilding();
  return (sheet: SheetId, className?: string) => {
    const color = sheetColor(kit, sheet);
    // dark ink on light paper, and the other way round
    const [r, g, b] = [1, 3, 5].map((i) => parseInt(color.slice(i, i + 2), 16));
    const light = r * 0.3 + g * 0.59 + b * 0.11 > 120;
    return {
      'data-sheet': sheet,
      className: names(className, touched === sheet && 'lit'),
      style: { '--c': color, '--tick': light ? '#141414' : '#fff' } as CSSProperties,
    };
  };
}

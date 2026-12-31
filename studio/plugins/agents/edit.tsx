'use client';

import { names, useAct, useService, type Asked } from '@lotaki/studio/ui';
import { createContext, useContext, useRef, useState, type CSSProperties } from 'react';
import { sheetColor, type Agent, type Kit, type Settings, type SheetId, type Usual } from './share';

/** What you changed shows at once, and is saved one change after the other. */
export function useEdits(kept: Agent) {
  const service = useService('agents');
  const act = useAct();
  // by its number, because you can go to another agent while something is being saved
  const [mine, setMine] = useState<Record<number, Partial<Settings>>>({});
  const saving = useRef<Promise<unknown>>(Promise.resolve());
  const { uid } = kept;
  const reset = () => setMine((now) => ({ ...now, [uid]: {} }));
  const edit = (settings: Partial<Settings>) => {
    setMine((now) => ({ ...now, [uid]: { ...now[uid], ...settings } }));
    saving.current = saving.current.then(async () => {
      if (!(await act(() => service.change(uid, settings), ''))) reset();
    });
  };
  /** Runs something when every change is saved. */
  const saved = async (then: () => Promise<boolean>) => {
    await saving.current;
    return then();
  };
  return { agent: { ...kept, ...mine[uid] }, edit, saved, reset };
}

/** What the screens of the builder have in common. */
export type Building = Omit<ReturnType<typeof useEdits>, 'agent'> & {
  /** All of them, because two can't have the same name. */
  agents: Agent[];
  kit: Kit;
  usual: Asked<Usual | null>;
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

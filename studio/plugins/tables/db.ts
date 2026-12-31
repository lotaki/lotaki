'use client';

import { createContext, useContext, useEffect } from 'react';
import type { Db } from './share';

/** The moment of the data that's on screen, and a way to keep it still. */
export const TablesContext = createContext(
  {} as {
    db: Db;
    /** Other people's writes wait while there's at least one hold. */
    hold: (by: 1 | -1) => void;
  },
);
export const useDb = () => useContext(TablesContext).db;

/** Nothing moves by itself while you're in the middle of something, such as typing in a cell. */
export function useHold(on = true) {
  const { hold } = useContext(TablesContext);
  useEffect(() => {
    if (!on) return;
    hold(1);
    return () => hold(-1);
  }, [on, hold]);
}

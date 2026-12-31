'use client';

import { createContext } from 'react';
import type { Assembled, Placed } from './assemble';
import type { App, Brand, Connection, Page, Plugin, Say, Session } from './index';

export type StudioState = {
  brand: Brand;
  connection: Connection;
  session: Session;
  tenant: string;
  /** '' is the main one. */
  branch: string;
  /** The page you're on, if there is one at this address. */
  page?: Placed<Page>;
  /** The app that page is in, if it's in one. */
  app?: Placed<App>;
  rest: string[];
  /** Whether the server gives you this right, in this tenant or everywhere. For showing things, and never for safety. */
  may: (right?: string) => boolean;
  /** The pages you can go to, and the ones in an app too. */
  pages: Placed<Page>[];
  items: Assembled['items'];
  /** Every plugin in the edition. `off` says why one isn't running. */
  plugins: { plugin: Plugin; off?: string }[];
  /** Turns a plugin on or off, in this browser. Turning it on brings what it needs. */
  turn: (id: string, on: boolean) => void;
  say: Say;
  /** Whether the page has the whole window, without the menu, the bar and the heading. */
  whole: boolean;
  setWhole: (on: boolean) => void;
  /** Goes up when the connection says something may have changed. */
  tick: number;
};
/** It's only read inside the frame, which fills it. */
export const StudioContext = createContext<StudioState>(null!);

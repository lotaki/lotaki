import { draftsOf } from '@lotaki/studio/plugins/queries/pieces';
import type { Given, Mine } from './share';

/** The address of one you haven't saved, so no function can have it as its name. */
export const NEW = 'new';
/** What you changed and haven't saved. */
export type Draft = Partial<Omit<Mine, 'name'>>;

export const useDrafts = draftsOf<Draft>();

/** What a tab has besides its text and its tests. */
export type Sheet = {
  view: number;
  /** What to try it with: a call, or what's in the field of each thing that goes in. */
  call?: string;
  given?: Given;
  /** What the function was called before, while it's open. Every letter you type is another name. */
  had?: string[];
  /** The last text that could be read. While a mistake is in it, what goes in is what it was. */
  last?: string;
  /** You write the whole call yourself. */
  whole?: boolean;
};
export const useSheets = draftsOf<Sheet>();

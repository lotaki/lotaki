import { draftsOf } from '@lotaki/studio/plugins/queries/pieces';
import type { Mine } from './share';

/** The address of one you haven't saved, so no function can have it as its name. */
export const NEW = 'new';
/** What you changed and haven't saved. */
export type Draft = Partial<Omit<Mine, 'name'>>;

export const useDrafts = draftsOf<Draft>();

/** What a tab has besides its text and its tests. */
export type Sheet = { view: number; call?: string };
export const useSheets = draftsOf<Sheet>();

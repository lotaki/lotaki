import { draftsOf } from './pieces';
import type { Saved } from './share';

/** The address of one you haven't saved, so no query can have it as its name. */
export const NEW = 'new';
/** What you change about a query. */
export type Parts = Pick<Saved, 'text' | 'params' | 'writes'>;
/** What you typed and haven't saved. */
export type Draft = Partial<Parts>;

export const useDrafts = draftsOf<Draft>();

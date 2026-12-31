import type { Checked, Functions, Mine, Outcome } from './share';

export type FunctionsService = {
  list: () => Promise<Functions>;
  /**
   * Keeps one, and what it was before. `name` is what it's called until now, or '' for a new one: from now
   * on it's called what its text says.
   */
  save: (one: Mine) => Promise<void>;
  remove: (name: string) => Promise<void>;
  /** Works out a call. With `mine` it goes by the text you're writing, and not by the one that's kept. */
  run: (call: string, mine?: Omit<Mine, 'tests'>) => Promise<Outcome>;
  /** Goes through its tests. */
  test: (one: Mine) => Promise<Checked[]>;
};

declare module '@lotaki/studio' {
  interface Services {
    functions: FunctionsService;
  }
}

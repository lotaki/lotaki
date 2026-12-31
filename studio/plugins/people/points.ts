import type { Answer, Effect, People, Question, Reach, Role } from './share';

export type PeopleService = {
  list: () => Promise<People>;
  /** The rows of a table by their names, to ask about one or to give a role for one. */
  rows: (table: string) => Promise<{ key: string; name: string }[]>;
  /** May somebody do this, and what decided it? */
  why: (question: Question) => Promise<Answer>;
  /** Everything somebody may do. Tables they can't do anything in aren't in it. */
  reach: (who: string) => Promise<Reach[]>;
  /** `at` is a row, for only what belongs to it. */
  give: (who: string, role: string, how: { at?: { table: string; key: string }; until?: string }) => Promise<void>;
  /** Takes away what somebody has, by the id of `held`. */
  take: (held: number) => Promise<void>;
  /** Who gains and who loses if you save this. Nothing is saved. */
  tryRole: (role: Pick<Role, 'id' | 'may'>) => Promise<Effect[]>;
  /** Saves a role that was made here, or makes it. */
  saveRole: (role: Pick<Role, 'id' | 'may'>, isNew: boolean) => Promise<void>;
  removeRole: (id: string) => Promise<void>;
};

declare module '@lotaki/studio' {
  interface Services {
    people: PeopleService;
  }
}

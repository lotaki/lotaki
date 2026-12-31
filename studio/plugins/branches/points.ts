import type { SchemaEdit } from '@lotaki/studio/plugins/schema/share';
import type { Branch, Branches, Side } from './share';

export type BranchesService = {
  list: () => Promise<Branches>;
  make: (branch: Pick<Branch, 'name' | 'parent' | 'days'>) => Promise<void>;
  /** Puts its changes in the branch it was made from, all at once. */
  merge: (name: string) => Promise<void>;
  /** Gives it a new start from now, with its changes on top. */
  refresh: (name: string) => Promise<void>;
  /** How many days it stays, or null to keep it. */
  keep: (name: string, days: number | null) => Promise<void>;
  /** What happens to a row that both sides changed. */
  choose: (name: string, row: string, side: Side) => Promise<void>;
  /** You know that a change to the schema loses data. */
  agree: (name: string, agreed: boolean) => Promise<void>;
  /** Takes one change to the schema out again. */
  takeBack: (name: string, edit: SchemaEdit) => Promise<void>;
  throwAway: (name: string) => Promise<void>;
  bringBack: (name: string) => Promise<void>;
};

declare module '@lotaki/studio' {
  interface Services {
    branches: BranchesService;
  }
}

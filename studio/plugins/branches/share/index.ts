import type { Column, Table, Value } from '@lotaki/studio/plugins/tables/share';
import type { PlanStep, SchemaEdit } from '@lotaki/studio/plugins/schema/share';

/** What the branch that has no name in the address is called. */
export const MAIN = 'main';
export const nameOfScope = (name: string | null) => name || MAIN;

/** What you chose for a row that both sides changed. */
export type Side = 'mine' | 'theirs';
export type Cell = {
  field: Column;
  before: Value;
  /** In the branch. */
  mine: Value;
  /** On the other side, now. */
  theirs: Value;
  /** For a column that merges: both changes in one value. */
  both?: Value;
};
export type RowDifference = {
  /** The table and the key, such as "ticket 1042". */
  id: string;
  table: string;
  key: string;
  /** What the row is called, and the key the way you read it. */
  title: string;
  name: string;
  cells: Cell[];
  /** How often the other side wrote to this row since the branch started. */
  since: number;
  /** Both sides changed it, so you have to choose. */
  clash: boolean;
  /** Who changed it last on each side. */
  by: { mine: string; theirs?: string };
};

export type Branch = {
  name: string;
  by: string;
  /** The branch it was made from, or null for main. */
  parent: string | null;
  /** The place in the log where it left its parent, and when that was in words. */
  from: number;
  when: string;
  /** The days it still has, or null when you keep it. */
  days: number | null;
  /** It belongs to an approval, and goes when that's answered. Until then nobody can write to it. */
  waits?: boolean;
  gone?: 'Merged' | 'Thrown away';
  /** The places in the log where something was written in it. */
  marks: number[];
  difference: RowDifference[];
  picks: Record<string, Side>;
  schema: SchemaEdit[];
  /** What its changes to the schema would do. */
  plan: PlanStep[];
  /** You said yes to the change that loses data. */
  agreed: boolean;
};
export type Branches = {
  branches: Branch[];
  /** The tables on main, for their names. */
  tables: Table[];
  today: string;
  /** How far the log is on main, and where each of the last days started, today first. */
  lsn: number;
  days: number[];
};

/** The branches that are still there. */
export const openBranches = (all: Branch[]) => all.filter((b) => !b.gone);
export const kidsOf = (all: Branch[], name: string) => openBranches(all).filter((b) => b.parent === name);
export const undecided = ({ difference, picks }: Pick<Branch, 'difference' | 'picks'>) =>
  difference.filter((d) => d.clash && !picks[d.id]);
/** Why it can't be merged or brought up to date yet. */
export function waitsFor(all: Branch[], branch: Branch) {
  const [kid] = kidsOf(all, branch.name);
  if (kid) return `${kid.name} was made from it. Merge that one first, or throw it away.`;
  const open = undecided(branch).length;
  if (!open) return '';
  return `${nameOfScope(branch.parent)} changed ${open} ${open > 1 ? 'rows' : 'row'} that this branch changed too. Choose for ${open > 1 ? 'each' : 'it'} first.`;
}
/** Why it can't be merged, if it can't. The server says the same. */
export function cantMerge(all: Branch[], branch: Branch) {
  const { difference, plan, agreed } = branch;
  const waits = waitsFor(all, branch);
  if (waits) return waits;
  if (!difference.length && !plan.length) return 'Nothing has changed in it yet.';
  if (plan.some((s) => s.tone === 'stuck')) return 'One of the schema changes can’t go in like this.';
  if (plan.some((s) => s.tone === 'loses') && !agreed)
    return 'A schema change loses data. Say yes to that first.';
  return '';
}

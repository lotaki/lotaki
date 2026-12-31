import type { Column, Table, Value } from '@lotaki/studio/plugins/tables/share';
import type { Saved } from '@lotaki/studio/plugins/queries/share';
import type { PlanStep, SchemaEdit } from '@lotaki/studio/plugins/schema/share';

/** What the branch that has no name in the address is called. */
export const MAIN = 'main';
/** In the address it's the page for a new one, so no branch is called that. */
export const NEW = 'new';
export const nameOfScope = (name: string | null) => name || MAIN;

/** What you chose for a row that both sides changed: one of the two, or the edits of `each`, when they're in different columns. */
export type Side = 'mine' | 'theirs' | 'each';
export type Cell = {
  field: Column;
  /** The other side doesn't have this column any more, so this isn't kept. Another one can have its name by now. */
  lost?: true;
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

/** A saved query that isn't the same any more. Without `before` it's new, and without `mine` it was deleted. */
export type QueryDifference = {
  /** Such as "query:open_tickets", so it's never the ID of a row. */
  id: string;
  name: string;
  before?: Saved;
  mine?: Saved;
  /** What the other side has now. */
  theirs?: Saved;
  clash: boolean;
  /** The agents that have it as a tool, on main. */
  usedBy: string[];
};

/** The names Studio uses itself. */
export const TAKEN = [MAIN, NEW];
/** The name of one, the way code writes it. */
export const isName = (name: string) => /^[a-z0-9][a-z0-9-]{0,39}$/.test(name);
/** How many branches there can be, one made from the other. */
export const DEEPEST = 16;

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
  queries: QueryDifference[];
  /** What you chose, by the id of the row or the query. It's gone once one of the sides changes that again. */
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
export const undecided = ({ difference, queries, picks }: Pick<Branch, 'difference' | 'queries' | 'picks'>) => {
  const open = <T extends { id: string; clash: boolean }>(all: T[]) => all.filter((d) => d.clash && !picks[d.id]);
  return { rows: open(difference), queries: open(queries) };
};
/** Why a branch can't come back once the one it was made from is gone. */
export const cantComeBack = ({ name, gone }: Pick<Branch, 'name' | 'gone'>) =>
  gone === 'Merged' ? `${name}, which it was made from, was merged, so it has nowhere to go.` : `${name}, which it was made from, is thrown away. Bring that one back first.`;
/** How many rows and queries you still have to choose for. */
export const openChoices = (branch: Branch) => {
  const { rows, queries } = undecided(branch);
  return rows.length + queries.length;
};
const several = (n: number, one: string, more: string) => (n ? [`${n} ${n === 1 ? one : more}`] : []);
/** What you still have to choose for, or '' when that's nothing. */
export function choiceWords(branch: Branch) {
  const { rows, queries } = undecided(branch);
  const open = openChoices(branch);
  if (!open) return '';
  const what = [...several(rows.length, 'row', 'rows'), ...several(queries.length, 'query', 'queries')].join(' and ');
  return `${nameOfScope(branch.parent)} changed ${what} that this branch changed too. Choose for ${open > 1 ? 'each' : 'it'} first.`;
}
/** Whether the two sides changed other columns of a row, so both edits can stay. */
export const canKeepEach = ({ cells }: Pick<RowDifference, 'cells'>) =>
  cells.every((c) => c.both !== undefined || c.mine === c.before || c.theirs === c.before);
/** What a column gets with a choice. One that merges by itself keeps both edits, whatever you choose. */
export const chosen = ({ before, mine, theirs, both }: Cell, side: Side): Value => {
  if (both !== undefined) return both;
  if (side === 'each') return mine === before ? theirs : mine;
  return side === 'mine' ? mine : theirs;
};
/** What this branch wrote in columns that are gone on the other side, or '' when that's nothing. */
export function lostWords({ parent, difference }: Pick<Branch, 'parent' | 'difference'>) {
  const lost = difference.flatMap((d) => d.cells.filter((c) => c.lost).map((c) => `${d.table}.${c.field.id}`));
  const columns = [...new Set(lost)];
  if (!columns.length) return '';
  return `${nameOfScope(parent)} doesn't have the ${columns.join(' and the ')} this branch wrote in any more, so that isn't kept.`;
}
/** Why it can't be merged or brought up to date yet. */
export function waitsFor(all: Branch[], branch: Branch) {
  const [kid] = kidsOf(all, branch.name);
  return kid ? `${kid.name} was made from it. Merge that one first, or throw it away.` : choiceWords(branch);
}
/** Why it can't be merged, if it can't. The server says the same. */
export function cantMerge(all: Branch[], branch: Branch) {
  const { difference, queries, plan, agreed, picks } = branch;
  const waits = waitsFor(all, branch);
  if (waits) return waits;
  if (!difference.length && !queries.length && !plan.length) return 'Nothing has changed in it yet.';
  if (plan.some((s) => s.tone === 'stuck')) return 'One of the schema changes can’t go in like this.';
  if (plan.some((s) => s.tone === 'loses') && !agreed)
    return 'A schema change loses data. Say yes to that first.';
  const used = !branch.parent && queries.find((q) => !q.mine && q.usedBy.length && picks[q.id] !== 'theirs');
  if (used) return `${used.usedBy[0]} uses ${used.name}, and this branch deletes it. Take it off that agent's tools first.`;
  return '';
}

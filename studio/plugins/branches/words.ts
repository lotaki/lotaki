import { plural, type Tone } from '@lotaki/studio/ui';
import { openBranches, openChoices, type Branch } from './share';

/** Each branch has a paper of its own, so you recognise it on the map. */
const PAPERS = ['#f3b65f', '#e8694c', '#65b8b4', '#cf4d6f', '#e9cf98', '#2f8f86'];
export const paperOf = (all: Branch[], name: string) =>
  PAPERS[all.findIndex((b) => b.name === name) % PAPERS.length];

/** When a branch goes away, for whoever makes one or changes it. */
export const TERMS = [
  { value: '1', name: 'In a day' },
  { value: '7', name: 'In 7 days' },
  { value: '30', name: 'In 30 days' },
  { value: '', name: 'Never', note: 'you keep it' },
];
export const endsIn = ({ days, waits }: Branch) =>
  waits
    ? 'Goes when its run ends'
    : days === null
      ? 'Kept until you throw it away'
      : days === 1
        ? 'Goes away tomorrow'
        : `Goes away in ${days} days`;

/** What's different, in words. A branch with nothing in it has 0 rows. */
export const partsOf = ({ difference: { length: rows }, schema: { length: edits }, queries: { length: queries } }: Branch) =>
  [
    ...(rows || !(edits || queries) ? [plural(rows, 'row')] : []),
    ...(edits ? [plural(edits, 'schema change')] : []),
    ...(queries ? [`${queries} ${queries === 1 ? 'query' : 'queries'}`] : []),
  ]
    .join(', ')
    .replace(/, ([^,]*)$/, ' and $1');

/** The one thing to know about a branch in a list. */
export function noteOf(branch: Branch): { note: string; tone: Tone } {
  if (branch.gone) return { note: branch.gone, tone: 'mu' };
  if (branch.waits) return { note: 'Waits for you', tone: 'a' };
  const open = openChoices(branch);
  if (open) return { note: `${open} to choose`, tone: 'a' };
  const { difference, plan, queries } = branch;
  const all = difference.length + plan.length + queries.length;
  // next to the name there's no room for each kind
  return { note: all ? plural(all, 'change') : 'Nothing yet', tone: 'mu' };
}

/** The branches that are still there, each under the one it was made from. */
export function lanesOf(all: Branch[]) {
  const open = openBranches(all);
  const under = (parent: string | null, depth: number): { branch: Branch; depth: number }[] =>
    open
      .filter((b) => b.parent === parent)
      .flatMap((branch) => [{ branch, depth }, ...under(branch.name, depth + 1)]);
  return under(null, 0);
}

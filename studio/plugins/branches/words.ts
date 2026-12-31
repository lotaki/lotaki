import { plural } from '@lotaki/studio/ui';
import { openBranches, type Branch } from './share';

/** Each branch has a paper of its own, so you recognise it on the map. */
const PAPERS = ['#f3b65f', '#e8694c', '#65b8b4', '#cf4d6f', '#e9cf98', '#2f8f86'];
export const paperOf = (all: Branch[], name: string) =>
  PAPERS[all.findIndex((b) => b.name === name) % PAPERS.length];

export const endsIn = ({ days, waits }: Branch) =>
  waits
    ? 'Goes when its run ends'
    : days === null
      ? 'Kept until you throw it away'
      : days === 1
        ? 'Goes away tomorrow'
        : `Goes away in ${days} days`;

/** What's different, in words. A branch with nothing in it has 0 rows. */
export const partsOf = ({ difference: { length: rows }, schema: { length: edits } }: Branch) =>
  [
    ...(rows || !edits ? [plural(rows, 'row')] : []),
    ...(edits ? [plural(edits, 'schema change')] : []),
  ].join(' and ');

/** The branches that are still there, each under the one it was made from. */
export function lanesOf(all: Branch[]) {
  const open = openBranches(all);
  const under = (parent: string | null, depth: number): { branch: Branch; depth: number }[] =>
    open
      .filter((b) => b.parent === parent)
      .flatMap((branch) => [{ branch, depth }, ...under(branch.name, depth + 1)]);
  return under(null, 0);
}

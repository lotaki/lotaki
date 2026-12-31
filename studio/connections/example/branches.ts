import { Refused, type Services } from '@lotaki/studio';
import { canKeepEach, cantComeBack, cantMerge, DEEPEST, isName, kidsOf, TAKEN, waitsFor, type Branch, type Side } from '@lotaki/studio/plugins/branches/share';
import { takenBack } from '@lotaki/studio/plugins/schema/share';
import type { Host } from './index';
import { whenWas } from './log';
import { planOf } from './plan';
import { dayAgo, lsnOf, NOW, TODAY } from './rows';
import { branchOf, bringUpToDate, choiceOf, differenceOf, editBranch, makeBranch, merge, pickOf, queryDifferenceOf, type Kept } from './space';
import { inUse, nameOf, Place, type World } from './world';

const seen = (world: World, kept: Kept): Branch => {
  const { name, by, parent, from, days, approval, gone, own, schema, agreed } = kept;
  // nobody asks what's different in one that's gone
  const rows = gone ? [] : differenceOf(world.space, kept, (who) => (who === 'You' ? 'you' : nameOf(world, who)));
  const queries = gone ? [] : queryDifferenceOf(world.space, kept);
  return {
    name,
    by: by === 'You' ? 'you' : nameOf(world, by),
    parent,
    from,
    when: whenWas(from),
    days,
    ...(approval && { waits: true }),
    ...(gone && { gone }),
    marks: own.map((c) => c.lsn),
    difference: rows.map(({ row: _, ...d }) => d),
    queries: queries.map((d) => ({
      ...d,
      usedBy: inUse(world)
        .filter((a) => a.tools.includes(d.name))
        .map((a) => a.name),
    })),
    picks: Object.fromEntries(
      [...rows, ...queries].flatMap((d): [string, Side][] => {
        const side = pickOf(kept, d);
        return side ? [[d.id, side]] : [];
      }),
    ),
    schema,
    // what it finds has to be true once the rows of both are together
    plan:
      gone || !schema.length
        ? []
        : planOf(world, new Place({ ...world, space: merge(world.space, name) }, parent ?? ''), kept, new Place(world, parent ?? '')),
    agreed: !!agreed,
  };
};

export const branches = ({ world, changed }: Host): Services['branches'] => {
  const all = () => world.space.branches.map((b) => seen(world, b));
  const open = (name: string) => {
    const branch = all().find((b) => b.name === name && !b.gone);
    if (!branch) throw new Refused(`There's no branch called ${name} in ${world.tenant}.`);
    if (branch.waits) throw new Refused(`${name} waits for your answer. Approve it or send it back.`);
    return branch;
  };
  const edit = (name: string, parts: Partial<Kept>) => {
    world.space = editBranch(world.space, name, parts);
    changed();
  };
  const checkDays = (days: number | null) => {
    if (days !== null && !(Number.isInteger(days) && days > 0)) throw new Refused('It stays for a whole number of days, or until you throw it away.');
  };
  /** How many branches there are from main down to this one. */
  const depthOf = (name: string | null): number => (name === null ? 0 : 1 + depthOf(branchOf(world.space, name)!.parent));
  return {
    list: async () => ({
      branches: all(),
      tables: new Place(world, '').tables(),
      today: TODAY,
      lsn: world.space.main.at(-1)?.lsn ?? NOW,
      days: [0, 1, 2].map((n) => lsnOf(dayAgo(n))),
    }),
    async make({ name, parent, days }) {
      if (TAKEN.includes(name) || world.space.branches.some((b) => b.name === name))
        throw new Refused(`There's a branch called ${name} already, or Studio uses that word.`);
      if (!isName(name)) throw new Refused(`A branch can't be called “${name}”. Use small letters, digits and dashes.`);
      if (parent !== null) open(parent);
      if (depthOf(parent) >= DEEPEST) throw new Refused(`Branches can be ${DEEPEST} deep, and ${parent} is the last of those.`);
      checkDays(days);
      world.space = makeBranch(world.space, { name, parent, days });
      changed();
    },
    async merge(name) {
      const why = cantMerge(all(), open(name));
      if (why) throw new Refused(why);
      world.space = merge(world.space, name);
      changed();
    },
    async refresh(name) {
      const why = waitsFor(all(), open(name));
      if (why) throw new Refused(why);
      world.space = bringUpToDate(world.space, name);
      changed();
    },
    async keep(name, days) {
      open(name);
      checkDays(days);
      edit(name, { days });
    },
    async choose(name, row, side) {
      const { difference, queries } = open(name);
      const one = difference.find((d) => d.id === row);
      const d = one ?? queries.find((q) => q.id === row);
      if (!d?.clash) throw new Refused(`There's nothing to choose for ${row} any more.`);
      if (!['mine', 'theirs'].includes(side) && !(side === 'each' && one && canKeepEach(one)))
        throw new Refused(`Both sides changed the same thing in ${row}, so only one of the two can stay.`);
      edit(name, { picks: { ...branchOf(world.space, name)!.picks, [row]: { side, of: choiceOf(d) } } });
    },
    async agree(name, agreed) {
      open(name);
      edit(name, { agreed });
    },
    async takeBack(name, change) {
      const { schema, parent } = open(name);
      edit(name, { schema: takenBack(schema, change, new Place(world, parent ?? '').tables()), agreed: false });
    },
    async throwAway(name) {
      open(name);
      const [kid] = kidsOf(all(), name);
      if (kid) throw new Refused(`${kid.name} was made from it, so it has to go first.`);
      edit(name, { gone: 'Thrown away' });
    },
    async bringBack(name) {
      const branch = world.space.branches.find((b) => b.name === name);
      if (branch?.gone !== 'Thrown away') throw new Refused(`${name} wasn't thrown away.`);
      if (branch.approval) throw new Refused(`${name} belonged to an approval, and that was answered.`);
      const parent = branchOf(world.space, branch.parent);
      if (parent?.gone) throw new Refused(cantComeBack(parent));
      edit(name, { gone: undefined });
    },
  };
};

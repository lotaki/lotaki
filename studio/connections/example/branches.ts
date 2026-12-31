import { Refused, type Services } from '@lotaki/studio';
import { cantMerge, kidsOf, MAIN, waitsFor, type Branch } from '@lotaki/studio/plugins/branches/share';
import { sameEdit } from '@lotaki/studio/plugins/schema/share';
import type { Host } from './index';
import { whenWas } from './log';
import { planOf } from './plan';
import { dayAgo, lsnOf, NOW, TODAY } from './rows';
import { bringUpToDate, differenceOf, editBranch, makeBranch, merge, type Kept } from './space';
import { nameOf, Place, type World } from './world';

const seen = (world: World, kept: Kept): Branch => {
  const { name, by, parent, from, days, approval, gone, own, picks, schema, agreed } = kept;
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
    // nobody asks what's different in one that's gone
    difference: gone
      ? []
      : differenceOf(world.space, kept, (who) => (who === 'You' ? 'you' : nameOf(world, who))).map(
          ({ row: _, ...d }) => d,
        ),
    picks,
    schema,
    // what it finds has to be true once the rows of both are together
    plan:
      gone || !schema.length
        ? []
        : planOf(world, new Place({ ...world, space: merge(world.space, name) }, parent ?? ''), schema),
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
  return {
    list: async () => ({
      branches: all(),
      tables: new Place(world, '').tables(),
      today: TODAY,
      lsn: world.space.main.at(-1)?.lsn ?? NOW,
      days: [0, 1, 2].map((n) => lsnOf(dayAgo(n))),
    }),
    async make({ name, parent, days }) {
      if (!name || [MAIN, 'new'].includes(name) || world.space.branches.some((b) => b.name === name))
        throw new Refused(`There's a branch called ${name} already, or Studio uses that word.`);
      if (parent) open(parent);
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
      edit(name, { days });
    },
    async choose(name, row, side) {
      edit(name, { picks: { ...open(name).picks, [row]: side } });
    },
    async agree(name, agreed) {
      open(name);
      edit(name, { agreed });
    },
    async takeBack(name, change) {
      const { schema } = open(name);
      edit(name, { schema: schema.filter((e) => !sameEdit(e, change)), agreed: false });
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
      edit(name, { gone: undefined });
    },
  };
};

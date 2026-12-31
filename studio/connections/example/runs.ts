import { Refused, type Services } from '@lotaki/studio';
import type { Host } from './index';
import { takeBack } from './log';
import { rowOfName } from './run-data';
import { nameOf, Place } from './world';

export const runs = ({ world, tenant, changed }: Host): Services['runs'] => ({
  list: async () =>
    world.runs.map((r) => ({
      ...r,
      agent: nameOf(world, r.agent),
      read: r.read.map((name) => {
        const [table, key] = rowOfName(name);
        return { name, table, key };
      }),
      // an answer to a question leaves nothing behind
      wrote: !r.steps.some((s) => s.startsWith('Answers')),
      ...(world.verdicts[r.id] && { verdict: world.verdicts[r.id] }),
    })),
  async judge(id, verdict) {
    const run = world.runs.find((r) => r.id === id);
    if (!run) throw new Refused(`There's no run ${id} in ${tenant}.`);
    if (verdict === 'Undone') {
      const main = new Place(world, '');
      main.write(takeBack(world.space.base, id, main.view));
    }
    world.verdicts = { ...world.verdicts, [id]: verdict };
    changed();
  },
});

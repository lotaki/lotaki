import { Refused, type Services } from '@lotaki/studio';
import { DAYS } from './agent-data';
import type { Host } from './index';
import { change } from './log';
import { editBranch } from './space';
import { nameOf, Place } from './world';

export const approvals = ({ world, tenant, changed }: Host): Services['approvals'] => {
  /** The branch an agent worked in, while that waits for an answer. */
  const branchFor = (id: string) => world.space.branches.find((b) => b.approval === id && !b.gone);
  return {
    list: async () =>
      world.approvals.map(({ id, by, run, forWhom, what, note, head, rows }) => {
        const branch = branchFor(id)?.name;
        return {
          ...{ id, by: nameOf(world, by), forWhom, what, note, head, rows },
          ...(run && { run }),
          ...(branch && { branch }),
        };
      }),
    async answer(id, approved) {
      const approval = world.approvals.find((a) => a.id === id);
      if (!approval) throw new Refused(`That doesn't wait for you in ${tenant} any more.`);
      const { by, run, lately, cells = [], learns } = approval;
      world.approvals = world.approvals.filter((a) => a !== approval);
      if (run) world.verdicts = { ...world.verdicts, [run]: approved ? 'Approved' : 'Sent back' };

      const main = new Place(world, '');
      if (approved)
        main.write(
          cells.map(([table, key, field, to]) =>
            change({
              table,
              row: main.rows(table).find((r) => r.key === key)!,
              field,
              to,
              by,
              run,
              note: 'approved by you',
            }),
          ),
        );
      // the branch it worked in goes with the answer
      const branch = branchFor(id);
      if (branch)
        world.space = editBranch(world.space, branch.name, {
          gone: approved ? 'Merged' : 'Thrown away',
        });
      world.agents = world.agents.map((a) => {
        if (a.uid !== by) return a;
        const next = lately ? { ...a, lately: lately[approved ? 0 : 1] } : a;
        if (!approved || !learns) return next;
        const { instead, ...fact } = learns;
        const today = DAYS.length - 1;
        return {
          ...next,
          facts: [
            ...a.facts.map((f) => (f.what === instead ? { ...f, until: today } : f)),
            { ...fact, since: today },
          ],
        };
      });
      changed();
    },
  };
};

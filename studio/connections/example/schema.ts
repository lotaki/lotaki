import { Refused, type Services } from '@lotaki/studio';
import { schema as linesOf } from '@lotaki/studio/plugins/agents/share';
import { isKey, LIMITS, whyTaken, withEdits, type SchemaEdit } from '@lotaki/studio/plugins/schema/share';
import type { Table } from '@lotaki/studio/plugins/tables/share';
import { kitFor } from './agent-data';
import type { Host } from './index';
import { planOf, usersOf } from './plan';
import { rulesOf } from './rules';
import { TODAY } from './rows';
import { editBranch } from './space';
import { inUse, Place } from './world';

/** Why a change can't be made to these tables, if it can't. */
function whyNot(tables: Table[], edit: SchemaEdit) {
  const table = tables.find((t) => t.id === edit.table);
  if (!table) return `There's no table called ${edit.table}.`;
  if (edit.kind === 'limit') return Object.hasOwn(LIMITS, edit.id) ? '' : `There's no limit called ${edit.id}.`;
  if (edit.kind === 'add') {
    const { id } = edit.field;
    if (!/^[a-z][a-z0-9_]*$/.test(id)) return `A column can't be called ${id || 'nothing'}.`;
    return whyTaken(table, id);
  }
  if (!table.columns.some((c) => c.id === edit.id)) return `There's no column called ${edit.id}.`;
  return isKey(table, edit.id) ? `${edit.id} is part of the key, so it has to stay the way it is.` : '';
}

export const schema = (host: Host): Services['schema'] => {
  const { world, changed } = host;
  /** The branch you can change it in. */
  const branch = () => {
    const { place } = host;
    if (!place.branch) throw new Refused('Your schema is in your code, so main only shows it. Try a change in a branch.');
    place.unlocked();
    return place.branch;
  };
  return {
    async read() {
      const { place } = host;
      const tables = place.tables();
      const agents = inUse(world);
      const kit = kitFor(tables);
      const own = place.branch?.schema ?? [];
      const from = place.branch?.parent ?? '';
      return {
        tables,
        today: TODAY,
        edits: place.view.schema,
        own,
        ...(place.branch && { was: { branch: from, tables: new Place(world, from).tables() } }),
        plan: planOf(world, place, own),
        agreed: !!place.branch?.agreed,
        locked: place.locked,
        rules: Object.fromEntries(tables.map((t) => [t.id, rulesOf(t.id)])),
        agents: agents.map((a) => ({
          name: a.name,
          lines: linesOf(kit, a).map(({ word, value }) => ({ word, value })),
          reads: a.reads,
        })),
        users: Object.fromEntries(
          tables.flatMap(({ id: table, columns }) =>
            columns.map(({ id }) => [`${table}.${id}`, usersOf(table, id, agents).map((a) => a.name)]),
          ),
        ),
      };
    },
    async change(own) {
      const { name, parent } = branch();
      let tables = new Place(world, parent ?? '').tables();
      for (const edit of own) {
        const why = whyNot(tables, edit);
        if (why) throw new Refused(why);
        tables = tables.map((t) => withEdits(t, [edit]));
      }
      world.space = editBranch(world.space, name, { schema: own, agreed: false });
      changed();
    },
    async agree(agreed) {
      world.space = editBranch(world.space, branch().name, { agreed });
      changed();
    },
  };
};

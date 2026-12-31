import { Refused, type Services } from '@lotaki/studio';
import { read, type Parsed, type Saved } from '@lotaki/studio/plugins/queries/share';
import { fits } from '@lotaki/studio/plugins/tables/share';
import type { Host } from './index';
import { change } from './log';
import { TODAY } from './rows';
import { runQuery } from './run-query';
import { withoutSealed } from './tables';
import { inUse } from './world';

type Asked = Pick<Saved, 'text' | 'params'>;

export const queries = (host: Host): Services['queries'] => {
  const { world } = host;
  /** The query in what you typed. It refuses what it can't read. */
  const parsed = ({ text, params }: Asked): Parsed => {
    const { query, mistake } = read(text, host.place.tables());
    if (!query) throw new Refused(mistake.message);
    const empty = query.params.find((p) => !params[p.name]);
    if (empty) throw new Refused(`$${empty.name} is empty, so it didn't run.`);
    return query;
  };
  const run = (query: Parsed, params: Asked['params']) => {
    const { place } = host;
    const tables = place.tables();
    return {
      ...runQuery(query, params, tables, (t) => withoutSealed(tables, t, place.rows(t))),
      tables,
      today: TODAY,
    };
  };
  return {
    list: async () => ({
      queries: host.place.queries.map((q) => ({
        ...q,
        usedBy: inUse(world)
          .filter((a) => a.tools.includes(q.name))
          .map((a) => a.name),
      })),
      tables: host.place.tables(),
    }),
    async save({ name, about, text, writes, params }) {
      if (!/^[a-z][a-z0-9_]*$/.test(name) || name === 'new')
        throw new Refused(`A query can't be called ${name || 'nothing'}.`);
      const { query, mistake } = read(text, host.place.tables());
      if (!query) throw new Refused(mistake.message);
      const saved = { name, about, text, writes, params };
      const { place } = host;
      place.queries = place.queries.some((q) => q.name === name)
        ? place.queries.map((q) => (q.name === name ? saved : q))
        : [...place.queries, saved];
      host.changed();
    },
    async remove(name) {
      const [agent] = inUse(world).filter((a) => a.tools.includes(name));
      if (agent) throw new Refused(`${agent.name} uses it. Take it off that agent's tools first.`);
      const { place } = host;
      place.queries = place.queries.filter((q) => q.name !== name);
      host.changed();
    },
    run: async (asked) => run(parsed(asked), asked.params),
    async write(query, seen) {
      if (!query.writes) throw new Refused('A saved query can only read until you say it may write.');
      const { place } = host;
      place.unlocked();
      const wanted = parsed(query);
      const { changes } = run(wanted, query.params);
      const said = (all: typeof seen) =>
        JSON.stringify(all.map(({ key, column, from, to }) => [key, column.id, from, to]));
      if (said(changes) !== said(seen))
        throw new Refused('The rows changed since you ran it, so nothing was written. Run it again and look at what it would do now.');
      const { table } = wanted;
      const odd = changes.find(
        ({ column, to }) => !fits(column, to, (other, key) => place.rows(other).some((r) => r.key === key)),
      );
      if (odd) throw new Refused(`${odd.column.name} can't be ${odd.to}, so nothing was written.`);
      const rows = new Map(place.rows(table).map((r) => [r.key, r]));
      place.write(
        changes.map(({ key, column, to }) =>
          change({
            table,
            row: rows.get(key)!,
            field: column.id,
            to,
            by: 'You',
            // in a branch the log says which one
            ...(!place.name && { note: `with ${query.name === 'new' ? 'a query' : query.name}` }),
          }),
        ),
      );
      host.changed();
    },
  };
};

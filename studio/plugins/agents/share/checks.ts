import { num, plural } from '@lotaki/studio';
import {
  about,
  asksToSave,
  asksWhenFull,
  columnOf,
  DIRECT,
  dollars,
  isLimited,
  isSealed,
  leastPrompt,
  listed,
  maySee,
  notFor,
  OWN,
  RANGES,
  some,
  strangersIn,
  tableOf,
  unseenBy,
  valuesOf,
  whyAsked,
  type Agent,
  type Kit,
  type PartId,
} from './agent';
import { overLimit, type Usual } from './run';

/* What Studio looks at while you build an agent. */

export type Check = {
  part: string;
  /** `stop` keeps a version from going live, and `look` only tells you. */
  level: 'stop' | 'look';
  words: string;
  /** What puts it right, in one press. */
  fix?: { name: string; edit: Partial<Agent> };
};
export type Found = Omit<Check, 'part'>[];
/** Looks at one thing. It finds nothing when that's fine. */
export type Look = (kit: Kit, a: Agent, usual?: Usual) => Found;
const stop = (words: string, fix?: Check['fix']) => ({ level: 'stop' as const, words, fix });
const look = (words: string, fix?: Check['fix']) => ({ level: 'look' as const, words, fix });
const lower = (kit: Kit, table: string) => tableOf(kit, table)!.one.toLowerCase();
const withA = (word: string) => `${/^[aeiou]/.test(word) ? 'an' : 'a'} ${word}`;
/** The tools it has that reach outside. */
const leaving = (kit: Kit, a: Agent) => a.tools.filter((t) => kit.tools[t].leaves);

export const CHECKS: Record<PartId, Look[]> = {
  purpose: [
    (_, a) => (about(a) ? [] : [stop("Say what it's for.")]),
    (kit, a) =>
      Object.entries(kit.tools).flatMap(([id, { name }]) =>
        !a.tools.includes(id) && new RegExp(`\\b${name}\\b`).test(a.instructions)
          ? look(`Your instructions mention ${name}. ${a.name} doesn't have that tool.`, {
              name: 'Give it the tool',
              edit: { tools: [...a.tools, id] },
            })
          : [],
      ),
  ],
  start: [
    (kit, { start }) => {
      if (!start) return [];
      const column = columnOf(kit, `${start.table}.${start.column}`);
      if (!column) return [stop(`There's no ${start.table}.${start.column} any more, so nothing ever starts it.`)];
      const values = valuesOf(column);
      if (values.some((v) => v.value === start.value)) return [];
      return [stop(`${column.name} of ${withA(lower(kit, start.table))} can't be "${start.value}". It can be ${listed(values.map((v) => v.name))}.`)];
    },
    (kit, a) => {
      const { start } = a;
      const place = start && `${start.table}.${start.column}`;
      const column = place && columnOf(kit, place);
      if (!column) return [];
      const reads = a.reads.includes(start.table);
      if (reads && !isSealed(kit, a, start.table, start.column)) return [];
      const one = lower(kit, start.table);
      const words = `It can't read ${start.column} of ${withA(one)}, so ${start.on === 'insert' ? 'a new' : 'a changed'} one never starts it.`;
      // it only reads what every model may see, so letting it read that would only move the problem
      const blind = a.models.filter((m) => !kit.models[m].local && !maySee(kit.models[m].sees, start.table, column));
      if (blind.length)
        return [stop(`${words} ${listed(blind)} may not see that column. Start it on another one, or add it to the list of ${listed(blind)} in your schema.`)];
      return [
        stop(words, {
          name: 'Let it read that',
          edit: {
            ...(!reads && { reads: [...a.reads, start.table] }),
            ...(column.sealed ? { opened: [...a.opened, place] } : { closed: a.closed.filter((c) => c !== place) }),
          },
        }),
      ];
    },
    (kit, a) => {
      const { start, sender } = a;
      const table = start && tableOf(kit, start.table);
      if (!table || sender || !leaving(kit, a).length || !table.columns.some((c) => c.outside)) return [];
      return [look(`Nothing says who sent a ${lower(kit, table.id)}. If a mail program keeps answering, this agent keeps answering back.`)];
    },
    (kit, { start, sender }) =>
      start && sender && !columnOf(kit, sender)
        ? [stop(`There's no ${sender} any more, so nothing says who sent it.`, { name: 'Take it out', edit: { sender: '' } })]
        : [],
  ],
  brain: [
    (_, a) => (a.models.length ? [] : [stop('Pick a model.')]),
    (kit, a) =>
      a.models.flatMap((m) => {
        const places = unseenBy(kit, a, m).map((c) => `${c.table}.${c.id}`);
        if (!places.length) return [];
        const starts = a.start && places.includes(`${a.start.table}.${a.start.column}`);
        const [them, those] = places.length > 1 ? ['them', 'those columns'] : ['it', 'that column'];
        // without the column that starts it, it would never start
        return stop(`${m} may not see ${some(places)}, so ${a.name} can't read ${them}. Add ${those} to the list of ${m} in your schema, ${starts ? 'or start it on another one' : `or leave ${them} out`}.`, starts ? undefined : {
          name: `Leave ${them} out`,
          edit: { closed: [...new Set([...a.closed, ...places])] },
        });
      }),
    (kit, a) => {
      const { steps, dollars: money } = a.limits;
      const dearest = a.models.toSorted((x, y) => kit.models[y].cost - kit.models[x].cost)[0];
      const cost = dearest ? kit.models[dearest].cost : 0;
      // the sums of cents aren't exact
      const calls = cost && Math.floor(money / cost + 1e-9);
      return cost && calls < steps
        ? [look(`If ${dearest} has to do all the work, ${dollars(money)} pays for ${plural(calls, 'call')}. You allow ${steps} steps.`)]
        : [];
    },
    (_, a) => {
      const needs = leastPrompt(a);
      if (needs <= a.context * 1000) return [];
      const context = Math.ceil(needs / 1000) + 2;
      return [
        stop(
          `Its instructions and tools are about ${num(needs)} tokens, and there's room for ${num(a.context * 1000)}.`,
          context <= RANGES.context[1] ? { name: `Make room for ${context},000`, edit: { context } } : undefined,
        ),
      ];
    },
  ],
  knowledge: [
    (kit, a) =>
      a.tools.flatMap((t) => {
        const { name, needs } = kit.tools[t];
        const table = needs && !a.reads.includes(needs) && tableOf(kit, needs);
        return table
          ? look(`It never reads ${withA(table.one.toLowerCase())}, and ${name} can't do without one.`, {
              name: `Add ${table.name}`,
              edit: { reads: [...a.reads, table.id] },
            })
          : [];
      }),
    (kit, a) =>
      a.reads.flatMap((id) =>
        tableOf(kit, id) ? [] : stop(`There's no table ${id} any more.`, { name: 'Take it out', edit: { reads: a.reads.filter((r) => r !== id) } }),
      ),
  ],
  memory: [
    (kit, a) =>
      a.memories.length && isLimited(kit, a) && !a.writesAfter.includes(OWN)
        ? [
            look("What it learns waits for a person, because it reads what strangers write.", a.yours ? {
              name: 'Let it save',
              edit: { writesAfter: [...a.writesAfter, OWN] },
            } : undefined),
          ]
        : [],
  ],
  tools: [
    (kit, a) =>
      a.tools.flatMap((t) =>
        a.asks[t] || !whyAsked(kit, a, t)
          ? []
          : stop(`${kit.tools[t].name} waits for a person, and nobody is named.`, {
              name: 'Ask support_lead',
              edit: { asks: { ...a.asks, [t]: 'support_lead' } },
            }),
      ),
    (kit, a) =>
      a.tools.flatMap((t) =>
        a.asks[t] && !kit.groups[a.asks[t]]
          ? look(`Nobody is in ${a.asks[t]}, so ${kit.tools[t].name} would wait for nobody.`)
          : [],
      ),
    (kit, a) =>
      leaving(kit, a).flatMap((t) => {
        const places = notFor(kit, a, t);
        if (!places.length || !a.asks[t]) return [];
        return look(`${kit.tools[t].name} may not be sent ${some(places)}, and ${a.name} reads ${places.length > 1 ? 'them' : 'it'}. Each call needs a person, and you ask for that already.`);
      }),
  ],
  changes: [
    (kit, a) => {
      const asks = leaving(kit, a).filter((t) => a.asks[t]);
      if (a.change === DIRECT || !asks.length || !a.writes.length) return [];
      return [
        look(
          `A person is asked twice in one run: before ${kit.tools[asks[0]].name}, and again before its changes are saved. If nobody answers the second time, the first has already happened.`,
          a.yours ? { name: 'Ask once', edit: { change: DIRECT, writesAfter: [...new Set([...a.writesAfter, ...a.writes])] } } : undefined,
        ),
      ];
    },
    (kit, a) => {
      if (kit.groups[a.approver]) return [];
      const direct = a.change === DIRECT;
      const saves = direct ? asksToSave(a) && isLimited(kit, a) : a.writes.length > 0;
      return [
        ...(saves
          ? [look(`Nobody is in ${a.approver}, so ${direct ? "what it can't save after a stranger's text" : 'its private copy'} would wait for nobody.`)]
          : []),
        ...(asksWhenFull(a) ? [look(`Nobody is in ${a.approver}, so a run stops once its prompt is full.`)] : []),
      ];
    },
    (kit, a) =>
      a.writes.flatMap((place) =>
        Object.hasOwn(kit.writable, place)
          ? []
          : stop(`Agents can't write ${place} any more.`, { name: 'Take it out', edit: { writes: a.writes.filter((w) => w !== place) } }),
      ),
  ],
  limits: [
    (_, a, usual) => {
      const steps = usual ? overLimit(usual, a).steps : 0;
      return steps
        ? [look(`${steps} of last week's ${plural(usual!.runs.length, 'run')} took more than ${a.limits.steps} steps. ${steps > 1 ? 'They' : 'It'} would have stopped.`)]
        : [];
    },
    (_, a, usual) => {
      const over = usual ? overLimit(usual, a).others : 0;
      return over
        ? [look(`${over} of last week's ${plural(usual!.runs.length, 'run')} used more tokens, time or money than you allow now.`)]
        : [];
    },
  ],
  test: [],
  versions: [],
};

/** What there is to say about it, the worst first, and how many things are fine. */
export function checksOf(kit: Kit, a: Agent, usual?: Usual, every: Record<string, Look[]> = CHECKS) {
  const all = Object.entries(every).flatMap(([part, looks]) =>
    looks.map((one) => one(kit, a, usual).map((c): Check => ({ part, ...c }))),
  );
  return {
    found: all.flat().toSorted((x, y) => Number(y.level === 'stop') - Number(x.level === 'stop')),
    fine: all.filter((c) => !c.length).length,
  };
}
/** What keeps it from going live. */
export const stopsOf = (kit: Kit, a: Agent) => checksOf(kit, a).found.filter((c) => c.level === 'stop');
/** Whether something a stranger wrote can be in what it saves to a column. A choice can't hold text. */
export const holds = (kit: Kit, a: Agent, place: string) => (columnOf(kit, place)?.choices ? [] : strangersIn(kit, a));

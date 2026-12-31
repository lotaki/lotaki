import { cleaned, num, plural } from '@lotaki/studio';
import {
  about,
  asksToSave,
  asksWhenFull,
  CHANGES,
  DIRECT,
  GUARDS,
  HARNESSES,
  OWN,
  PLANS_FIRST,
  readable,
  tableOf,
  TOGETHER,
  tokensOf,
  WHEN_LONG,
  draftOf,
  FINDERS,
  MEMORIES,
  MEMORY_IDS,
  startName,
  toolsOf,
  writableOf,
  type Agent,
  type Kit,
  type MaySee,
  type PartId,
} from './agent';

/* What Lotaki writes. It only uses words that are in docs/agents.md, and says the rest in plain ones. */

export type SchemaLine = { word: string; value: string; part: PartId };
/** A block of the schema: the agent, the list of its models, or one of its tools. */
export type Block = { name: string; part: PartId; lines: SchemaLine[] };

/** The table its memory is, when it has one. */
export const memoryOf = (a: Agent) => (a.memories.length ? [`${a.name}_memory`] : []);
const namesOf = (kit: Kit, tools: string[]) => tools.map((t) => kit.tools[t].name).join(', ');

/** The lines about the agent itself. */
export function schema(kit: Kit, a: Agent): SchemaLine[] {
  const lines: SchemaLine[] = [];
  const add = (part: PartId, word: string, value = '') => {
    if (value) lines.push({ word, value, part });
  };
  const own = memoryOf(a);
  const after = [
    ...a.writesAfter.filter((w) => a.writes.includes(w)),
    ...(a.writesAfter.includes(OWN) ? own : []),
  ].join(', ');
  const { steps, tokens, minutes, dollars } = a.limits;

  const job = about(a).replaceAll('\\', '\\\\').replaceAll('"', "'");
  add('purpose', 'about', job && `"${job}"`);
  add('start', 'as', a.start && a.yours ? `service ${a.name}` : '');
  add('brain', 'model', a.models.join(', then '));
  add('brain', 'harness', HARNESSES[a.harness].word);
  add('knowledge', 'read', [...a.reads.flatMap((t) => (tableOf(kit, t) ? readable(kit, a, t) : [])), ...own].join(', '));
  add('changes', 'write', [...a.writes, ...own].join(', '));
  add('tools', 'tools', namesOf(kit, a.tools));
  if (a.start) {
    const { on, table, column, value } = a.start;
    // the language can only start one on a new row so far
    if (on === 'insert') add('start', 'start', `on insert ${table} where ${column} == "${value}"`);
    add('start', 'sender', a.sender);
  }
  add('changes', 'changes', CHANGES[a.change].word);
  for (const group of new Set(a.tools.flatMap((t) => a.asks[t] || [])))
    add('tools', 'ask', `${group} before ${namesOf(kit, a.tools.filter((t) => a.asks[t] === group))}`);
  add('changes', 'after outside text', after && `write ${after}`);
  add('limits', 'limit', `${steps} steps, ${tokens}_000 tokens, ${plural(minutes, 'minute')}, ${dollars.toFixed(2)} USD`);
  return lines;
}

/** A list of what may be sent, the way the schema has it. */
export const listOf = (sees: MaySee) =>
  Object.entries(sees)
    .map(([table, columns]) => (columns === true ? table : `${table}(${columns.join(', ')})`))
    .join(', ');

/** Everything the schema has about it: the agent, what its models may see, and the tools that go outside. */
export function blocks(kit: Kit, a: Agent): Block[] {
  const own = memoryOf(a);
  const line = (part: PartId, word: string, value: string) => (value ? [{ part, word, value }] : []);
  /** Models with the same list are one block. */
  const lists = new Map<string, string[]>();
  for (const id of a.models) {
    const { local, sees } = kit.models[id];
    const list = [listOf(sees), ...own].join(', ');
    if (!local) lists.set(list, [...(lists.get(list) ?? []), id]);
  }
  return [
    { name: `agent ${a.name}`, part: 'purpose', lines: schema(kit, a) },
    ...[...lists].map(
      ([list, ids]): Block => ({
        name: `models ${ids.join(', ')}`,
        part: 'brain',
        lines: line('brain', 'may see', list),
      }),
    ),
    ...a.tools.flatMap((id): Block[] => {
      const { name, sees, to = '', reliesOn = [] } = kit.tools[id];
      if (!sees) return [];
      const lines = [
        ...line('tools', 'to', to),
        ...line('tools', 'relies on', reliesOn.join(', ')),
        ...line('tools', 'may see', [listOf(sees), ...own].join(', ')),
      ];
      return [{ name: `tool ${name}`, part: 'tools', lines }];
    }),
  ];
}
/** All of that as text you can put in your code. */
export const schemaText = (kit: Kit, a: Agent) =>
  blocks(kit, a)
    .map(({ name, lines }) => [`${name}:`, ...lines.map(({ word, value }) => `    ${word.padEnd(8)} ${value}`)].join('\n'))
    .join('\n\n');

/** The settings the schema language has no word for yet, in plain words. */
export function noWord(kit: Kit, a: Agent): { part: PartId; words: string }[] {
  const { start } = a;
  const trusted = a.trusted.filter((place) => a.reads.includes(place.split('.')[0]));
  const shut = a.reads.filter((id) => tableOf(kit, id) && !readable(kit, a, id).length);
  const all: [PartId, string | false][] = [
    ['purpose', a.instructions.trim() ? `Instructions, about ${num(tokensOf(a.instructions))} tokens` : 'Instructions, not written yet'],
    ['purpose', a.skills.length > 0 && `${plural(a.skills.length, 'skill')}: ${a.skills.join(', ')}`],
    ['start', `Who may ask it: ${a.askers}`],
    ['start', start?.on === 'update' && `Starts when a row of ${start.table} is changed and its ${start.column} is "${start.value}"`],
    ['start', !!start && `${num(a.hourly)} runs an hour, ${num(a.hourlyEach)} for each sender or row`],
    ['start', !!start && TOGETHER[a.together].name],
    ['start', !!start && `${num(a.queue)} runs may wait to start`],
    ['brain', !HARNESSES[a.harness].word && HARNESSES[a.harness].name],
    ['brain', `Longest answer, ${num(a.answer)} tokens`],
    ['brain', `Prompt, ${num(a.context * 1000)} tokens. ${asksWhenFull(a) ? `Stops and asks ${a.approver}` : WHEN_LONG[a.whenLong]} when it gets long`],
    ['brain', `In and out: ${GUARDS[a.guard].toLowerCase()}`],
    ['knowledge', trusted.length > 0 && `Trusted: ${trusted.join(', ')}`],
    ['knowledge', shut.length > 0 && `Every column is closed in ${shut.join(', ')}`],
    ['knowledge', a.find.length ? `Finds things by ${a.find.map((f) => FINDERS[f].toLowerCase()).join(', ')}` : 'Has nothing to find things by'],
    ['memory', a.memories.length > 0 && `Remembers: ${a.memories.map((m) => MEMORIES[m].name.toLowerCase()).join(', ')}`],
    ['memory', a.memories.length > 0 && `Only remembers what it's ${a.sure}% sure of`],
    [
      'changes',
      asksToSave(a) && (a.change === DIRECT ? `${a.approver} approves what it can't save after a stranger's text` : `${a.approver} approves its private copy`),
    ],
    ['limits', `Waits ${plural(a.waitDays, 'day')} for a person at most, with ${num(a.waitMany)} runs at a time`],
    ['versions', `Who may see its runs: ${a.seers}`],
  ];
  return all.flatMap(([part, words]) => (words ? { part, words } : []));
}

/** Words Rust keeps for itself, and the other names in the sample. A variable can't be called that. */
const RUST_WORDS = new Set(
  `abstract as async await become box break const continue crate do dyn else enum extern false final fn for
  gen if impl in let loop macro match mod move mut override priv pub ref return self static struct super trait
  true try type typeof union unsafe unsized use virtual where while yield person run`.split(/\s+/),
);

/** `ask` is what the sample asks it. */
export function rust(kit: Kit, a: Agent, ask: string, tenant: string) {
  const place = cleaned(tenant, 30);
  const variable = RUST_WORDS.has(a.name) || a.name === place ? `${a.name}_agent` : a.name;
  const [first, ...rest] = a.models;
  const model = first ? `Model::first("${first}")${rest.map((m) => `.or("${m}")`).join('')}` : '/* none yet */';
  return [
    `let ${variable} = Agent::new("${a.name}")`,
    `    .model(${model})`,
    a.harness
      ? `    // it ${a.harness === PLANS_FIRST ? 'plans first' : 'follows fixed steps'}. That part has no name in Rust yet`
      : '    .harness(ToolLoop::default())',
    ...a.tools.filter((t) => t !== 'recall').map((t) => `    .tool(${kit.tools[t].name})`),
    `    .limit(Limit::steps(${a.limits.steps}).tokens(${a.limits.tokens}_000));`,
    '',
    `let run = ${place}.as_person(person.id)`,
    `    .agent("${a.name}")`,
    `    .start("${ask}").await?;`,
  ].join('\n');
}

/* ---------- what changed between two versions ---------- */

export type Difference = { title: string; lines: { sign: '+' | '-'; text: string }[] };
type Line = Difference['lines'][number];
/** How many pairs of lines are worth looking at. */
const MOST_PAIRS = 1e6;
/** The lines that aren't in both, in the order they're in. */
function changedLines(before: string[], after: string[]): Line[] {
  // how it starts and how it ends is mostly the same
  const least = Math.min(before.length, after.length);
  let [start, end] = [0, 0];
  while (start < least && before[start] === after[start]) start++;
  while (end < least - start && before.at(-1 - end) === after.at(-1 - end)) end++;
  const [from, to] = [before, after].map((all) => all.slice(start, all.length - end));
  if (from.length * to.length > MOST_PAIRS) return inPieces(from, to);
  // how many lines the rest of the two have in common, from every place in them
  const same = Array.from({ length: from.length + 1 }, () => Array<number>(to.length + 1).fill(0));
  for (let i = from.length - 1; i >= 0; i--)
    for (let j = to.length - 1; j >= 0; j--)
      same[i][j] = from[i] === to[j] ? same[i + 1][j + 1] + 1 : Math.max(same[i + 1][j], same[i][j + 1]);
  const lines: Line[] = [];
  for (let [i, j] = [0, 0]; i < from.length || j < to.length; )
    if (i < from.length && from[i] === to[j]) [i, j] = [i + 1, j + 1];
    else if (j === to.length || (i < from.length && same[i + 1][j] >= same[i][j + 1])) lines.push({ sign: '-', text: from[i++] });
    else lines.push({ sign: '+', text: to[j++] });
  return lines;
}
/** The same for long texts. The lines that each of them has exactly once cut both into pieces that belong together. */
function inPieces(from: string[], to: string[]): Line[] {
  const once = (all: string[]) => {
    const places = Map.groupBy(all.keys(), (i) => all[i]);
    return new Map([...places].flatMap(([text, at]) => (at.length === 1 ? [[text, at[0]] as const] : [])));
  };
  const there = once(to);
  const pairs = [...once(from)].flatMap(([text, i]) => (there.has(text) ? [[i, there.get(text)!]] : []));
  // the most of them that are in the same order in both: `ends` has the best last pair for every length
  const ends: number[] = [];
  const earlier = pairs.map(([, j], k) => {
    const length = ends.findLastIndex((e) => pairs[e][1] < j);
    ends[length + 1] = k;
    return ends[length];
  });
  const cuts: number[][] = [];
  for (let k = ends.at(-1); k !== undefined; k = earlier[k]) cuts.unshift(pairs[k]);
  // nothing holds them together, so they're two texts
  if (!cuts.length) return [...from.map((text): Line => ({ sign: '-', text })), ...to.map((text): Line => ({ sign: '+', text }))];
  return [...cuts, [from.length, to.length]].flatMap(([i, j], n) => {
    const [a, b] = n ? cuts[n - 1] : [-1, -1];
    return changedLines(from.slice(a + 1, i), to.slice(b + 1, j));
  });
}
function compared(title: string, before: string[], after: string[]): Difference[] {
  const lines = changedLines(before, after);
  return lines.length ? [{ title, lines }] : [];
}
/** With what it has always in the same order, because that makes no difference. Only the order of the models does. */
function inOrder(kit: Kit, a: Agent): Agent {
  const order = <T extends string>(all: string[], some: T[]) => some.toSorted((x, y) => all.indexOf(x) - all.indexOf(y) || x.localeCompare(y));
  const writes = order(writableOf(kit), a.writes);
  return {
    ...a,
    writes,
    reads: order(kit.tables.map((t) => t.id), a.reads),
    tools: order(toolsOf(kit), a.tools),
    skills: order(Object.keys(kit.skills), a.skills),
    memories: order(MEMORY_IDS, a.memories),
    find: order(Object.keys(FINDERS), a.find),
    trusted: a.trusted.toSorted(),
    writesAfter: order(writes, a.writesAfter),
  };
}
/** Everything about it that counts, line by line. */
function linesOf(kit: Kit, one: Agent) {
  const a = inOrder(kit, one);
  return {
    Instructions: a.instructions.trim().split('\n').map((line) => line.trimEnd() || 'An empty line'),
    Schema: schema(kit, a).map(({ word, value }) => `${word.padEnd(8)} ${value}`),
    'Not in the schema language yet': noWord(kit, a).flatMap(({ words }) => (words.startsWith('Instructions') ? [] : words)),
  };
}
/** Line by line, what `to` has that `from` hasn't, and the other way round. */
export function differences(kit: Kit, from: Agent, to: Agent): Difference[] {
  const after = linesOf(kit, to);
  return Object.entries(linesOf(kit, from)).flatMap(([title, lines]) => compared(title, lines, after[title as keyof typeof after]));
}
/** Whether there's a draft: settings that differ from the version in use. A new name counts straight away. */
export const hasChanges = (kit: Kit, a: Agent) =>
  !!a.inUse && JSON.stringify(linesOf(kit, a.inUse)) !== JSON.stringify(linesOf(kit, a));

/** A few words about each part, for the list. */
export const SUMMARIES: Record<PartId, (kit: Kit, a: Agent) => string> = {
  purpose: (_, a) => (about(a) ? 'Written' : 'Not written yet'),
  start: startName,
  brain: (_, a) => (a.models.length ? plural(a.models.length, 'model') : 'No model'),
  knowledge: (_, a) => (a.reads.length ? plural(a.reads.length, 'table') : 'Nothing'),
  memory: (_, a) => (a.memories.length ? plural(a.memories.length, 'kind') : 'Nothing'),
  tools: (_, a) => (a.tools.length ? plural(a.tools.length, 'tool') : 'None'),
  changes: (_, a) => (a.change === DIRECT ? 'Directly' : 'In a copy'),
  limits: (_, a) => plural(a.limits.steps, 'step'),
  test: () => 'On a copy',
  versions: (kit, a) => (hasChanges(kit, a) || !a.version ? `Draft ${draftOf(a)}` : `Version ${a.version}`),
};

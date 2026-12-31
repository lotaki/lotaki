import { num, plural } from '@lotaki/studio';
import {
  about,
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
  FINDERS,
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
    add('start', 'start', `on ${on} ${table} where ${column} == "${value}"`);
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
export function noWord(a: Agent): { part: PartId; words: string }[] {
  const { minutes, name: grouped } = TOGETHER[a.together];
  const all: [PartId, string | false][] = [
    ['purpose', a.instructions.trim() ? `Instructions, about ${num(tokensOf(a.instructions))} tokens` : 'Instructions, not written yet'],
    ['purpose', a.skills.length > 0 && `${plural(a.skills.length, 'skill')}: ${a.skills.join(', ')}`],
    ['start', `Who may ask it: ${a.askers}`],
    ['start', !!a.start && `${num(a.hourly)} runs an hour, ${num(a.hourlyEach)} for each sender or row`],
    ['start', !!a.start && minutes > 0 && grouped],
    ['start', !!a.start && `${num(a.queue)} runs may wait to start`],
    ['brain', !HARNESSES[a.harness].word && HARNESSES[a.harness].name],
    ['brain', `Longest answer, ${num(a.answer)} tokens`],
    ['brain', `Prompt, ${num(a.context * 1000)} tokens. ${WHEN_LONG[a.whenLong]} when it gets long`],
    ['brain', `In and out: ${GUARDS[a.guard].toLowerCase()}`],
    ['knowledge', a.trusted.length > 0 && `Trusted: ${a.trusted.join(', ')}`],
    ['knowledge', a.find.length > 0 && `Finds things by ${a.find.map((f) => FINDERS[f].toLowerCase()).join(', ')}`],
    ['memory', a.memories.length > 0 && `Only remembers what it's ${a.sure}% sure of`],
    ['changes', a.change !== DIRECT && `${a.approver} approves its private copy`],
    ['limits', `Waits ${plural(a.waitDays, 'day')} for a person at most, with ${num(a.waitMany)} runs at a time`],
    ['versions', `Who may see its runs: ${a.seers}`],
  ];
  return all.flatMap(([part, words]) => (words ? { part, words } : []));
}

/** Words Rust keeps for itself, and the other names in the sample. A variable can't be called that. */
const RUST_WORDS = new Set(
  `abstract as async await become box break const continue crate do dyn else enum extern false final fn for
  gen if impl in let loop macro match mod move mut override priv pub ref return self static struct super trait
  true try type typeof union unsafe unsized use virtual where while yield acme mika run`.split(/\s+/),
);

/** `ask` is what the sample asks it. */
export function rust(kit: Kit, a: Agent, ask: string) {
  const variable = RUST_WORDS.has(a.name) ? `${a.name}_agent` : a.name;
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
    'let run = acme.as_person(mika.id)',
    `    .agent("${a.name}")`,
    `    .start("${ask}").await?;`,
  ].join('\n');
}

/* ---------- what changed between two versions ---------- */

export type Difference = { title: string; lines: { sign: '+' | '-'; text: string }[] };
const compared = (title: string, from: string[], to: string[]): Difference[] => {
  const lines = [
    ...from.filter((l) => !to.includes(l)).map((text) => ({ sign: '-' as const, text })),
    ...to.filter((l) => !from.includes(l)).map((text) => ({ sign: '+' as const, text })),
  ];
  return lines.length ? [{ title, lines }] : [];
};
/** Line by line, what `to` has that `from` hasn't, and the other way round. */
export function differences(kit: Kit, from: Agent, to: Agent): Difference[] {
  const written = (a: Agent) => a.instructions.split('\n').filter((l) => l.trim());
  const inSchemaOf = (a: Agent) => schema(kit, a).map(({ word, value }) => `${word.padEnd(8)} ${value}`);
  const others = (a: Agent) =>
    noWord(a).flatMap(({ words }) => (words.startsWith('Instructions') ? [] : words));
  return [
    ...compared('Instructions', written(from), written(to)),
    ...compared('Schema', inSchemaOf(from), inSchemaOf(to)),
    ...compared('Not in the schema language yet', others(from), others(to)),
  ];
}

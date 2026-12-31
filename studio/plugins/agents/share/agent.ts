import { cleaned, plural } from '@lotaki/studio';
import type { Sheet } from '@lotaki/studio/paper';
import { inSchema, type Column, type Table } from '@lotaki/studio/plugins/tables/share';

/* What an agent is made of, and how it's said in words and as a pile of paper. */

/* ---------- what an agent can be made of ---------- */

/** The columns something may be sent, by table. `true` is all of them that aren't sealed. */
export type MaySee = Record<string, string[] | true>;
export type Model = {
  what: string;
  runsOn: string;
  /** Of one call, from the price list. */
  cost: number;
  color: string;
  /** On your own machine, so it may see everything, sealed columns too. */
  local?: boolean;
  /** Its list in the schema. */
  sees: MaySee;
};
export type Tool = {
  /** What it's called in the schema. */
  name: string;
  what: string;
  /** Such as "Action" or "Saved query". */
  kind: string;
  /** It reaches outside Lotaki. */
  leaves: boolean;
  /** The table it can't do without. */
  needs?: string;
  /** The column Lotaki fills the address in from. The model never sees it. */
  to?: string;
  /** What has to stay the same between the question and the answer, as "table.column". */
  reliesOn?: string[];
  /** Its list in the schema. */
  sees?: MaySee;
  /** What happens when it's cut off halfway. */
  cut: string;
  /** Who may use it. */
  who: string;
  price: string;
};
/**
 * What your schema and your server have for agents to use. Every model and tool that an agent has is in here,
 * so a server doesn't let one go while an agent still has it.
 */
export type Kit = {
  tables: Table[];
  models: Record<string, Model>;
  tools: Record<string, Tool>;
  /** Instructions, tools and knowledge under one name. */
  skills: Record<string, string>;
  /** The groups that can be asked, with how many people are in each. */
  groups: Record<string, number>;
  /** What an agent can be allowed to write, as "table.column", each with its name. */
  writable: Record<string, string>;
  /** The days there's something in its memory about, the last one today. */
  days: string[];
};
export const modelsOf = (kit: Kit) => Object.keys(kit.models);
export const toolsOf = (kit: Kit) => Object.keys(kit.tools);
export const writableOf = (kit: Kit) => Object.keys(kit.writable);
export const tableOf = (kit: Kit, id: string) => kit.tables.find((t) => t.id === id);
/** A column by its place, such as "ticket.status". */
export const columnOf = (kit: Kit, place: string) => {
  const [table, id] = place.split('.');
  return tableOf(kit, table)?.columns.find((c) => c.id === id);
};

/** How it works through a job. `word` is what goes in the schema, which has one only for the first so far. */
export const HARNESSES: { word?: string; name: string; what: string }[] = [
  {
    word: 'tools',
    name: 'Uses tools',
    what: 'It picks a tool, looks at the result and picks again until it has an answer.',
  },
  {
    name: 'Plans first',
    what: 'It writes a short plan, then works through it. Slower, and easier to follow.',
  },
  {
    name: 'Fixed steps',
    what: 'It follows steps you wrote. The model fills in the words and never picks the route.',
  },
];
export const PLANS_FIRST = 1;

export const FINDERS = { words: 'Words', meaning: 'Meaning', links: 'Relationships' };
export type FinderId = keyof typeof FINDERS;

export const MEMORIES = {
  facts: { name: 'Facts about a customer', what: 'How they pay, who to talk to', color: '#f7d18a' },
  prefs: {
    name: 'What people prefer',
    what: 'Short replies, refunds to the bank',
    color: '#f3b65f',
  },
  fixes: {
    name: 'How something was solved',
    what: 'So the next one goes quicker',
    color: '#ef9a55',
  },
  wrong: { name: 'What it got wrong', what: 'When someone corrects a draft', color: '#e08440' },
};
export type MemoryId = keyof typeof MEMORIES;
export const MEMORY_IDS = Object.keys(MEMORIES) as MemoryId[];

export const CHANGES = [
  {
    word: 'propose',
    name: 'To a private copy',
    what: 'A person sees the difference and approves exactly that.',
  },
  {
    word: 'direct',
    name: 'Saved as it goes',
    what: 'You can still undo the whole run.',
  },
];
export const PROPOSE = 0;
export const DIRECT = 1;
/** In what it may write after a stranger's text, this is its own memory. */
export const OWN = 'memory';

/** How changes become runs. `minutes` is how long it waits for more of them. */
export const TOGETHER: { name: string; minutes: number; most: number }[] = [
  { name: 'One run for each change', minutes: 0, most: 1 },
  { name: 'Wait 1 minute, up to 10 changes', minutes: 1, most: 10 },
  { name: 'Wait 10 minutes, up to 20 changes', minutes: 10, most: 20 },
];
export const WHEN_LONG = ['Sum up the oldest steps', 'Drop the oldest steps', 'Stop and ask a person'];
export const GUARDS = ['Nothing', 'Hide card numbers', 'Hide card numbers and addresses'];

/** `until` is the day something newer replaced it. */
export type Fact = { what: string; from: string; sure: number; since: number; until?: number };
/* ---------- an agent ---------- */

/** A change that starts it. The value is written the way the schema does, such as "paid_twice". */
export type Start = { table: string; on: 'insert' | 'update'; column: string; value: string };
export type Limits = { steps: number; tokens: number; minutes: number; dollars: number };
export type Agent = {
  /** Never changes. The name does. */
  uid: number;
  name: string;
  /** Names it had before. Addresses in your history can still have them. */
  formerly: string[];
  /** In the schema you wrote. Agents made in Studio belong to the tenant, and some settings aren't theirs to loosen. */
  yours: boolean;
  about: string;
  /** What it should do step by step, and what it must never do. */
  instructions: string;
  skills: string[];
  /** Without one it only runs when somebody asks. */
  start: Start | null;
  /** The column that says who sent it, as "table.column", or nothing. */
  sender: string;
  /** The group that may ask it something, and the one that may see its runs. */
  askers: string;
  seers: string;
  /** Runs an hour: in all, and for each sender or row. */
  hourly: number;
  hourlyEach: number;
  /** A place in TOGETHER. */
  together: number;
  /** How many runs may wait to start. */
  queue: number;
  /** In the order they're tried. */
  models: string[];
  harness: number;
  /** The longest answer, in tokens. */
  answer: number;
  /** Prompt size, in thousands of tokens. */
  context: number;
  /** Places in WHEN_LONG and GUARDS. */
  whenLong: number;
  guard: number;
  reads: string[];
  /** Sealed columns that were opened, and open ones that were closed, as "table.column". */
  opened: string[];
  closed: string[];
  /** Columns with text you trust, so reading them doesn't limit it. */
  trusted: string[];
  find: FinderId[];
  memories: MemoryId[];
  /** How sure it has to be before it writes something down, in percent. */
  sure: number;
  facts: Fact[];
  tools: string[];
  /** The group that's asked before each use of a tool. */
  asks: Record<string, string>;
  writes: string[];
  /** What it may still write after reading something a stranger wrote. OWN is its memory. */
  writesAfter: string[];
  change: number;
  /** The group that approves its private copy. */
  approver: string;
  /** How long a run may wait for a person, in days, and how many runs may do that. */
  waitDays: number;
  waitMany: number;
  limits: Limits;
  /** 0 is a draft. */
  version: number;
  running: boolean;
  /** The settings that version has, while you change the ones above. */
  inUse?: Agent;
  lately: string;
  cost: string;
  /** Which hill its picture is cut from. */
  seed: number;
};

/** An agent to start from. */
export type Template = { name: string; what: string; agent: Omit<Agent, 'uid'> };
/** One with nothing in it, and the parts you give. */
export const agentWith = (parts: Partial<Agent>): Omit<Agent, 'uid'> => ({
  name: 'my_agent',
  formerly: [],
  yours: false,
  about: '',
  instructions: '',
  skills: [],
  start: null,
  sender: '',
  askers: 'support',
  seers: 'support_lead',
  hourly: 50,
  hourlyEach: 5,
  together: 0,
  queue: 100,
  models: ['small'],
  harness: 0,
  answer: 600,
  context: 6,
  whenLong: 0,
  guard: 1,
  reads: [],
  opened: [],
  closed: [],
  trusted: [],
  find: ['words'],
  memories: [],
  sure: 70,
  facts: [],
  tools: [],
  asks: {},
  writes: [],
  writesAfter: [],
  change: PROPOSE,
  approver: 'support_lead',
  waitDays: 30,
  waitMany: 1000,
  limits: { steps: 20, tokens: 50, minutes: 2, dollars: 0.5 },
  version: 0,
  running: false,
  lately: 'Not turned on yet',
  cost: '',
  seed: 70,
  ...parts,
});

/** This version of it is the one that runs. */
export const putToUse = (a: Agent): Agent => ({ ...a, inUse: { ...a, inUse: undefined } });

/** What you can change about an agent. Its name, what it learned and what's in use go another way. */
export type Settings = Omit<
  Agent,
  'uid' | 'name' | 'formerly' | 'yours' | 'facts' | 'version' | 'running' | 'inUse' | 'lately' | 'cost' | 'seed'
>;
/** Everything you can change, and nothing else of it. */
export function settingsOf(a: Agent): Settings {
  const { uid, name, formerly, yours, facts, version, running, inUse, lately, cost, seed, ...settings } = a;
  return settings;
}
/** Whether it's set up differently from the version in use. A new name counts straight away. Only the order of the models matters. */
export function hasChanges(a: Agent) {
  const words = (x: Agent) => {
    const { about: _, asks, writesAfter, models, ...rest } = settingsOf(x);
    return JSON.stringify([
      about(x),
      models,
      ...Object.values(rest).map((v) => (Array.isArray(v) ? v.toSorted() : v)),
      // what you said about something it doesn't have makes no difference
      x.tools.toSorted().map((t) => asks[t]),
      writesAfter.filter((w) => (w === OWN ? x.memories.length : x.writes.includes(w))).toSorted(),
    ]);
  };
  return !!a.inUse && words(a) !== words(a.inUse);
}
/** The number the settings you're changing would get. */
export const draftOf = (a: Agent) => a.version + 1;

export const hasName = (a: Agent, name: string) => a.name === name || a.formerly.includes(name);

/** What only the schema you wrote can loosen. An agent made in Studio starts, and stays, with these. */
export const TIGHT = { change: PROPOSE, writesAfter: [], trusted: [] } satisfies Partial<Agent>;

/** A new agent from a template, with a name nobody has yet and nothing learned. It only reads what's there. */
export function fromTemplate(kit: Kit, { agent: base }: Template, others: Agent[]): Agent {
  let { name } = base;
  for (let n = 2; others.some((a) => hasName(a, name)); n++) name = `${base.name}_${n}`;
  const uid = Math.max(-1, ...others.map((a) => a.uid)) + 1;
  const reads = base.reads.filter((t) => tableOf(kit, t));
  const writes = base.writes.filter((w) => w in kit.writable);
  const start = base.start && columnOf(kit, `${base.start.table}.${base.start.column}`) ? base.start : null;
  const sender = columnOf(kit, base.sender) ? base.sender : '';
  return { ...base, ...TIGHT, uid, name, reads, writes, start, sender, facts: [], seed: 70 + others.length * 3 };
}

export const about = (a: Agent) => a.about.replace(/\s+/g, ' ').trim();
/** An agent reads only what every model it uses may see. */
export const onlyLocal = (kit: Kit, a: Agent) =>
  a.models.length > 0 && a.models.every((m) => kit.models[m].local);
export const isSealed = (kit: Kit, a: Agent, table: string, column: string) => {
  const sealed = tableOf(kit, table)?.columns.find((c) => c.id === column)?.sealed;
  const key = `${table}.${column}`;
  return sealed ? !(onlyLocal(kit, a) && a.opened.includes(key)) : a.closed.includes(key);
};
/** The columns of a table without its key, which goes along by itself. */
export const columnsOf = ({ columns }: Table) => columns.filter((c) => c.id !== 'key');
/** The columns it reads, each with its table. */
export const openColumns = (kit: Kit, a: Agent) =>
  a.reads.flatMap((id) => {
    const table = tableOf(kit, id);
    return table ? columnsOf(table).flatMap((c) => (isSealed(kit, a, id, c.id) ? [] : { ...c, table: id })) : [];
  });
/** Whether a stranger's words can be in a column. When nobody watches it, that's every column with text. */
export const isOutside = (a: Agent, { kind, outside }: Column) => !!outside || (!!a.start && kind === 'text');
/** Whether it reads something that limits it, so a person has to approve what it sends and saves. */
export const isLimited = (kit: Kit, a: Agent) =>
  openColumns(kit, a).some((c) => isOutside(a, c) && !a.trusted.includes(`${c.table}.${c.id}`));
/** Whether a model or a tool may be sent a column. */
export const maySee = (sees: MaySee, table: string, { id, sealed }: Column) => {
  const own = Object.hasOwn(sees, table) && sees[table];
  return own === true ? !sealed : !!own && own.includes(id);
};
/** About how many tokens a text is. Four letters are one, more or less. */
export const tokensOf = (text: string) => Math.ceil(text.trim().length / 4);
/** What it reads and a model may not see. */
export const unseenBy = (kit: Kit, a: Agent, model: string) => {
  const { local, sees } = kit.models[model];
  return local ? [] : openColumns(kit, a).filter((c) => !maySee(sees, c.table, c));
};
/** The columns that can start it, and what each can be. Nobody knows every text, so it's only choices. */
export const startsOn = (table: Table) => columnsOf(table).filter((c) => c.choices && !c.sealed);
export const valuesOf = ({ choices = {} }: Column) => Object.keys(choices).map((name) => ({ name, value: inSchema(name) }));

export const dollars = (n: number) => `$${n.toFixed(2)}`;
/** What a call costs can be less than a cent. */
export const price = (n: number) => (n ? `$${n < 0.01 ? n.toFixed(3) : n.toFixed(2)}` : 'Free');
/** The first letter as a capital. */
export const upper = (words: string) => words.charAt(0).toUpperCase() + words.slice(1);
/** "a, b and c". */
export const listed = (all: string[]) => [all.slice(0, -1).join(', '), ...all.slice(-1)].filter(Boolean).join(' and ');
/** What starts it, in a few words. */
export const startName = (kit: Kit, { start }: Agent) =>
  start ? `A ${start.on === 'insert' ? 'new' : 'changed'} ${(tableOf(kit, start.table)?.one ?? start.table).toLowerCase()}` : 'Someone asks it';

/* ---------- its parts, and the sheets they're cut from ---------- */

export const GROUPS = {
  job: 'The job',
  has: 'What it has',
  reach: 'How far it goes',
  ready: "Before it's real",
};
export type GroupId = keyof typeof GROUPS;
/** `lead` goes on after the name in the heading, and `caption` is under the picture. */
export const PARTS = [
  {
    id: 'purpose',
    group: 'job',
    name: 'Purpose',
    color: '#dcdde2',
    lead: "What it's for, and how it should go about it.",
    caption: 'Its job, the top sheet.',
  },
  {
    id: 'start',
    group: 'job',
    name: 'Start',
    color: '#b9bbc4',
    lead: 'When it runs, and for whom.',
    caption: 'What wakes it, under its job.',
  },
  {
    id: 'brain',
    group: 'has',
    name: 'Brain',
    color: '#4b49a8',
    lead: 'Which model thinks, and what that costs.',
    caption: 'Models lie at the bottom.',
  },
  {
    id: 'knowledge',
    group: 'has',
    name: 'Knowledge',
    color: '#3f9ea5',
    lead: 'What it may read.',
    caption: 'A sheet for each table it reads.',
  },
  {
    id: 'memory',
    group: 'has',
    name: 'Memory',
    color: '#f3b65f',
    lead: 'What it keeps after a run.',
    caption: 'A sheet for each kind of thing it keeps.',
  },
  {
    id: 'tools',
    group: 'has',
    name: 'Tools',
    color: '#d9473f',
    lead: "What it can do, and who's asked first.",
    caption: 'A sheet for each tool.',
  },
  {
    id: 'changes',
    group: 'reach',
    name: 'Changes',
    color: '#ee7d52',
    lead: 'What it may write, and where that goes.',
    caption: 'An outline while it proposes, paper when it saves.',
  },
  {
    id: 'limits',
    group: 'reach',
    name: 'Limits',
    color: '#ee7d52',
    lead: 'When it stops.',
    caption: 'The line around everything.',
  },
  {
    id: 'test',
    group: 'ready',
    name: 'Test',
    color: 'var(--ink)',
    lead: 'What it would do, in a copy.',
    caption: '',
  },
  {
    id: 'versions',
    group: 'ready',
    name: 'Versions',
    color: 'var(--ink)',
    lead: 'What runs now, and what comes next.',
    caption: '',
  },
] as const satisfies { id: string; group: GroupId; name: string; color: string; lead: string; caption: string }[];
export type PartId = (typeof PARTS)[number]['id'];
/** The parts that have paper, from the deepest sheets to the top one. The fence is around them. */
const UPWARDS = ['brain', 'knowledge', 'memory', 'tools', 'changes', 'start', 'purpose'] as const;
export type PaperId = (typeof UPWARDS)[number] | 'limits';

const KNOWLEDGE_COLORS = ['#1b6377', '#267f8f', '#3f9ea5', '#65b8b4', '#9ad6ca'];
const TOOL_COLORS = ['#d9473f', '#c23b43', '#a92d44', '#8f2440', '#e8694c', '#5b1d3f'];

/** A sheet is called after its part and what it stands for, such as "tools recall". */
export type SheetId = `${PaperId} ${string}`;
export const FENCE: SheetId = 'limits fence';
const ABOUT: SheetId = 'purpose about';
const STARTS: SheetId = 'start when';
const SAVES: SheetId = 'changes direct';
/** The outline of a part that has nothing in it yet. */
const NONE = 'none';
/** How many sheets one part gets at the most, and all of them with the fence. There's no room for more. */
const MOST = 6;
const ALL = 20;
export const partOf = (sheet: SheetId) => sheet.slice(0, sheet.indexOf(' ')) as PaperId;
const thingOf = (sheet: SheetId) => sheet.slice(sheet.indexOf(' ') + 1);

/** Everything an agent can have a sheet for, deepest first. The models it uses decide their own order. */
const allSheets = (kit: Kit, models: string[]): { id: SheetId; color: string }[] => [
  ...[...models, ...modelsOf(kit).filter((m) => !models.includes(m))]
    .toReversed()
    .map((id) => ({ id: `brain ${id}` as const, color: kit.models[id].color })),
  ...kit.tables.map(({ id }, i) => ({
    id: `knowledge ${id}` as const,
    color: KNOWLEDGE_COLORS[i % KNOWLEDGE_COLORS.length],
  })),
  ...MEMORY_IDS.map((id) => ({ id: `memory ${id}` as const, color: MEMORIES[id].color })),
  ...toolsOf(kit).map((id, i) => ({ id: `tools ${id}` as const, color: TOOL_COLORS[i % TOOL_COLORS.length] })),
  ...[SAVES, STARTS, ABOUT].map((id) => ({ id, color: partColor(partOf(id)) })),
];
export const sheetColor = (kit: Kit, sheet: SheetId) =>
  allSheets(kit, modelsOf(kit)).find((s) => s.id === sheet)?.color ?? partColor(partOf(sheet));
export const partColor = (part: PartId) => PARTS.find((p) => p.id === part)!.color;

/** Whether the agent has what this sheet stands for. */
export function hasSheet(a: Agent, sheet: SheetId) {
  const has = [
    ...a.models.map((id) => `brain ${id}`),
    ...a.reads.map((id) => `knowledge ${id}`),
    ...a.memories.map((id) => `memory ${id}`),
    ...a.tools.map((id) => `tools ${id}`),
    ...(a.change === DIRECT ? [SAVES] : []),
    ...(a.start ? [STARTS] : []),
    ...(about(a) ? [ABOUT] : []),
  ];
  return has.includes(sheet);
}
/** Whether the square of a part is only an outline, the way its paper is. */
export const isEmpty = (kit: Kit, a: Agent, part: PartId) =>
  part !== 'test' && part !== 'versions' && !allSheets(kit, []).some((s) => partOf(s.id) === part && hasSheet(a, s.id));

/** `open` pulls a part out to the side, and `touched` is one sheet you point at. */
export type Pose = { open?: string; touched?: SheetId };

/** How loose its limits are, from 0 to 1. Every limit counts the same. */
const freedom = ({ steps, tokens, minutes, dollars }: Limits) =>
  Math.min(1, (steps / 60 + tokens / 200 + minutes / 15 + dollars / 2) / 4);

/**
 * One sheet for each part, inside the line of its limits. A part with nothing in it is an outline, and so
 * is something you point at before you switch it on.
 */
export function agentSheets(kit: Kit, a: Agent, { open, touched }: Pose = {}): Sheet[] {
  const all = allSheets(kit, a.models)
    .map((s) => ({ ...s, outline: !hasSheet(a, s.id) }))
    .filter((s) => !s.outline || s.id === touched);
  // the outlines of empty parts go where their sheets would
  const shown = UPWARDS.flatMap((part) => {
    const every = all.filter((s) => partOf(s.id) === part);
    // an agent can read more tables than there's room for
    const own = every.filter((s, i) => i < MOST || s.id === touched);
    return own.length
      ? own
      : [{ id: `${part} ${NONE}` as const, color: partColor(part), outline: true }];
  });
  // with everything switched on, it's tables that go, because there are most of those
  const over = Math.max(0, shown.length + 1 - ALL);
  shown.splice(shown.findLastIndex((s) => partOf(s.id) === 'knowledge') - over, over);

  const top = Math.min(0.86, 0.3 + 0.034 * shown.length);
  return [
    {
      id: FENCE,
      t: 0.04 - 0.1 * freedom(a.limits) - (open === 'limits' ? 0.02 : 0),
      c: partColor('limits'),
      outline: true,
    },
    ...shown.map(({ id, color, outline }, i) => {
      const part = partOf(id);
      const pulled = part === open;
      const pointed = id === touched && !outline;
      return {
        id,
        t: 0.085 + ((top - 0.085) * i) / Math.max(1, shown.length - 1),
        c: color,
        outline,
        x: (pulled ? 0.34 : 0) + (pointed ? 0.12 : 0),
        y: (pulled ? -0.05 : 0) + (pointed ? 0.05 : 0),
        lift: pointed ? 1 : pulled ? 0.35 : 0,
      };
    }),
  ];
}

/** What a sheet stands for, for the line under the picture. */
export function sheetWords(kit: Kit, a: Agent, sheet: SheetId): string {
  const thing = thingOf(sheet);
  const has = hasSheet(a, sheet);
  switch (partOf(sheet)) {
    case 'purpose':
      return has ? 'Its job, the top sheet.' : 'No job yet. Write one and this fills in.';
    case 'start':
      return has ? `${startName(kit, a)} starts it.` : 'Nothing starts it by itself. Someone has to ask.';
    case 'changes':
      return has ? 'It saves as it goes, so this is paper.' : 'It works in a private copy, so this is an outline.';
    case 'brain': {
      if (thing === NONE) return 'No model yet. Pick one and this fills in.';
      const place = a.models.indexOf(thing);
      return place < 0
        ? `${thing}. It doesn't use this model.`
        : place
          ? `${thing}. It takes over if ${a.models[place - 1]} fails.`
          : `${thing}. The model it tries first.`;
    }
    case 'knowledge': {
      if (thing === NONE) return "No tables yet. It can't read anything.";
      const { name } = tableOf(kit, thing)!;
      return has ? `${name}. It can read this table.` : `${name}. It can't read this table.`;
    }
    case 'memory': {
      if (thing === NONE) return 'No memory yet. It forgets everything after a run.';
      const { name } = MEMORIES[thing as MemoryId];
      return has ? `${name}. It remembers this.` : `${name}. It doesn't keep this.`;
    }
    case 'tools': {
      if (thing === NONE) return 'No tools yet. It can only answer.';
      const { name, leaves } = kit.tools[thing];
      if (!has) return `${name}. It doesn't know about this one.`;
      if (!leaves) return `${name}. It can use this.`;
      if (a.asks[thing]) return `${name}. It asks ${a.asks[thing]} before it uses this.`;
      return isLimited(kit, a) ? `${name}. It has to ask first, and nobody is named.` : `${name}. It can use this without asking.`;
    }
    case 'limits':
      return `Its fence. ${a.limits.steps} steps and ${dollars(a.limits.dollars)} at the most.`;
  }
}

/** A few words about each part, for the list. */
export const SUMMARIES: Record<PartId, (kit: Kit, a: Agent) => string> = {
  purpose: (_, a) => (about(a) ? 'Written' : 'Not written yet'),
  start: startName,
  brain: (_, a) => (a.models.length ? plural(a.models.length, 'model') : 'No model'),
  knowledge: (_, a) => (a.reads.length ? plural(a.reads.length, 'table') : 'Nothing'),
  memory: (_, a) => (a.memories.length ? plural(a.memories.length, 'kind') : 'Nothing'),
  tools: (_, a) => (a.tools.length ? plural(a.tools.length, 'tool') : 'None'),
  changes: (_, a) => (a.change === DIRECT ? 'Directly' : 'Private copy'),
  limits: (_, a) => plural(a.limits.steps, 'step'),
  test: () => 'On a copy',
  versions: (_, a) => (hasChanges(a) || !a.version ? `Draft ${draftOf(a)}` : `Version ${a.version}`),
};

/** A table for the schema. Without column names it means every column its models may see. */
export function readable(kit: Kit, a: Agent, table: string) {
  const every = columnsOf(tableOf(kit, table)!).filter((c) => !c.sealed || onlyLocal(kit, a));
  const open = every.filter((c) => !isSealed(kit, a, table, c.id));
  if (open.length === every.length) return [table];
  return open.length ? [`${table}(${open.map((c) => c.id).join(', ')})`] : [];
}

/* ---------- what it can be called ---------- */

/** The address of the page for a new one, so no agent can have it. */
export const NEW = 'new';
/** Lower case, digits and underscores, and it can't start with a digit. */
export const cleanName = (typed: string) => cleaned(typed, 18);
/** Why an agent can't have a name, or nothing when it can. */
export function nameProblem(agents: Agent[], uid: number, typed: string) {
  const name = cleanName(typed);
  if (!name) return 'A name needs at least one letter from a to z.';
  if (name === NEW) return 'Studio uses that word for a page.';
  const other = agents.find((a) => a.uid !== uid && hasName(a, name));
  if (!other) return '';
  return other.name === name
    ? 'Another agent has that name.'
    : `${other.name} used to be called that, and old links still go there.`;
}

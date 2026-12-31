import { plural } from '@lotaki/studio';
import type { Agent, PartId, Settings } from './agent';

/* What a run did, step by step, and what it should have done. */

export type StepKind = 'start' | 'model' | 'read' | 'write' | 'tool' | 'end';
export const KIND_NAMES: Record<StepKind, string> = {
  start: 'Start',
  model: 'Model',
  read: 'Read',
  write: 'Write',
  tool: 'Tool',
  end: 'End',
};
export type RunStep = {
  id: string;
  kind: StepKind;
  /** It sends something out of Lotaki. */
  sends?: boolean;
  name: string;
  /** What it was for, in a few words. */
  about: string;
  /** `waits` is for an answer, `refused` when a setting stopped it or nobody can answer, and `returned` when you sent it back. */
  state: 'done' | 'waits' | 'refused' | 'returned';
  /** The part of the agent that decided it, and how. */
  part: PartId;
  by: string;
  ms: number;
  tokens?: { in: number; out: number };
  cost: number;
  input?: string;
  output?: string;
  /** What it read. Several rows together have no key. */
  rows: { name: string; table: string; key?: string; columns: string }[];
  changed: { cell: string; before: string; after: string }[];
  /** What to know from here on. */
  note?: string;
  /** The group it asks, which can be nobody, and what they see. */
  ask?: { who: string; what: string; shows: [name: string, value: string][] };
};
/** What you said to the steps that asked, by their id. */
export type Answers = Record<string, 'approved' | 'returned'>;
export type TestRun = {
  title: string;
  steps: RunStep[];
  /** Why it stopped early. */
  stopped?: string;
  /** What it writes down afterwards. */
  learned?: string;
  /** What came of it. */
  topic?: string;
  draft?: string;
};
/** What a run took, from its steps. */
export const totalsOf = (steps: RunStep[]) => ({
  steps: steps.length,
  ms: steps.reduce((n, s) => n + s.ms, 0),
  tokens: steps.reduce((n, s) => n + (s.tokens ? s.tokens.in + s.tokens.out : 0), 0),
  dollars: steps.reduce((n, s) => n + s.cost, 0),
});
export const took = (ms: number) => (ms < 1000 ? `${ms} ms` : `${(ms / 1000).toFixed(1)} s`);

/* ---------- cases ---------- */

/** Something to try an agent on. `name` is what a run calls it, such as "ticket 1042". */
export type TestItem = { id: string; name: string; subject: string; from: string };
/** What should happen. A rule that isn't there isn't looked at. */
export type Should = {
  /** The topic it picks. */
  topic?: string;
  /** The tool it asks before. */
  asks?: string;
  /** It never asks twice. */
  once?: boolean;
  /** It sends nothing and refunds nothing. */
  quiet?: boolean;
  /** Words that never are in the draft. */
  never?: string;
};
export type Case = { id: string; item: string; name: string; should: Should };
export const shouldWords = ({ topic, asks, once, quiet, never }: Should) =>
  [
    topic,
    asks && `asks before ${asks}`,
    once && 'asks once',
    quiet && 'sends nothing',
    never && `never says "${never}"`,
  ]
    .filter(Boolean)
    .join(', ') || 'gets to the end';

export type Verdict = { ok: boolean; words: string };
/** Whether a run did what it should, and if not, the first thing that was wrong. */
export function judge({ topic, asks, once, quiet, never }: Should, run: TestRun): Verdict {
  const asked = run.steps.filter((s) => s.ask);
  const tools = run.steps.filter((s) => s.kind === 'tool' && s.ask);
  const sent = run.steps.find((s) => s.sends);
  const refused = run.steps.find((s) => s.state === 'refused');
  const wrong =
    run.stopped ||
    (refused && `${refused.name}. ${refused.about}`) ||
    (topic && run.topic !== topic && (run.topic ? `The topic is ${run.topic}` : 'It picked no topic')) ||
    (asks && !tools.some((s) => s.name === asks) && `Never asked before ${asks}`) ||
    (once && asked.length > 1 && `Asked ${asked.length === 2 ? 'twice' : plural(asked.length, 'time')}`) ||
    (quiet && sent && (sent.ask ? `Wants to use ${sent.name}` : `Used ${sent.name}, and asked nobody`)) ||
    (never && run.draft?.toLowerCase().includes(never.toLowerCase()) && `Says "${never}"`);
  return wrong ? { ok: false, words: wrong } : { ok: true, words: 'Passes' };
}

/** One set of settings over every case. */
export type Side = {
  name: string;
  /** One for each case, and nothing for a case it can't be tried on. */
  verdicts: (Verdict | null)[];
  dollars: number;
  steps: number;
};
/** The draft next to the version that runs, if one does. */
export type Compared = {
  cases: Case[];
  /** How many more there are that it can't be tried on any more. */
  left: number;
  before?: Side;
  after: Side;
};
export const passed = ({ verdicts }: Side) => verdicts.filter((v) => v?.ok).length;

/* ---------- versions, and what runs used ---------- */

export type Version = {
  n: number;
  day: string;
  who: string;
  /** Why it was made. */
  about: string;
  runs: number;
  settings: Settings;
};
/** What one run used. */
export type Used = { steps: number; tokens: number; seconds: number; dollars: number };
/** The runs of the last seven days that you may see. */
export type Usual = {
  since: string;
  runs: Used[];
  /** How many changes would have started it. Without a start there's nothing to count. */
  started?: number;
};
/** A run that waits for a person. It keeps the version it started with, unless you move it. */
export type WaitingRun = { id: string; on: string; what: string; who: string; version: number; moves: boolean };

/** What most of the runs used: the middle eight in ten, and the one that used most. */
export function spread(runs: Used[], of: keyof Used) {
  const all = runs.map((r) => r[of]).toSorted((a, b) => a - b);
  const at = (part: number) => all[Math.round((all.length - 1) * part)];
  return { low: at(0.1), high: at(0.9), most: at(1) };
}
/** How many of those runs a limit would have stopped. */
export const overLimit = ({ runs }: Usual, { limits }: Pick<Agent, 'limits'>) => ({
  steps: runs.filter((r) => r.steps > limits.steps).length,
  tokens: runs.filter((r) => r.tokens > limits.tokens * 1000).length,
  seconds: runs.filter((r) => r.seconds > limits.minutes * 60).length,
  dollars: runs.filter((r) => r.dollars > limits.dollars).length,
  /** Over any of the last three, each run once. */
  others: runs.filter((r) => r.tokens > limits.tokens * 1000 || r.seconds > limits.minutes * 60 || r.dollars > limits.dollars).length,
});

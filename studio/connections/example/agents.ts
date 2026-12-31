import { Refused, type Services } from '@lotaki/studio';
import {
  cleanName,
  draftOf,
  fromTemplate,
  hasChanges,
  nameProblem,
  putToUse,
  settingsOf,
  settingsProblem,
  stopsOf,
  type Agent,
  type Case,
  type Version,
} from '@lotaki/studio/plugins/agents/share';
import { kitFor, TEMPLATES, USUAL } from './agent-data';
import type { Host } from './index';
import { firstCases, sampleAsk, sideOf, testItems, testRun } from './test-run';
import { Place } from './world';

export const agents = ({ world, tenant, changed }: Host): Services['agents'] => {
  // an agent is the same in every branch, so it's put together from what main has
  const kit = () => kitFor(new Place(world, '').tables());
  const find = (uid: number) => {
    const agent = world.agents.find((a) => a.uid === uid);
    if (!agent) throw new Refused(`That agent isn't in ${tenant} any more.`);
    return agent;
  };
  const update = (uid: number, make: (agent: Agent) => Agent) => {
    const next = make(find(uid));
    world.agents = world.agents.map((a) => (a.uid === uid ? next : a));
    changed();
  };
  /** The tickets and invoices to try it on are Acme's, and nobody else sees them. */
  const itemsOf = (a: Agent) => (tenant === 'Acme' ? testItems(a) : []);
  const casesOf = (a: Agent) => world.cases[a.uid] ?? (tenant === 'Acme' ? firstCases(a.inUse ?? a) : []);
  const keep = (uid: number, cases: Case[]) => {
    world.cases = { ...world.cases, [uid]: cases };
    changed();
  };
  /** A version is kept with everything it had. An agent that never had one since you came has only the one it runs. */
  const versionsOf = (a: Agent): Version[] =>
    world.versions[a.uid] ??
    (a.inUse ? [{ n: a.version, day: '9 December', who: 'You', about: 'First version', runs: 0, settings: settingsOf(a.inUse) }] : []);
  const waitingFor = (uid: number) => world.approvals.filter((w) => w.by === uid && w.run);
  return {
    list: async () => ({ agents: world.agents, templates: TEMPLATES, kit: kit() }),
    async make(name) {
      const template = TEMPLATES.find((t) => t.name === name);
      if (!template) throw new Refused(`There's no template called ${name}.`);
      const made = fromTemplate(kit(), template, world.agents);
      world.agents = [...world.agents, made];
      changed();
      return made.name;
    },
    change: async (uid, settings) =>
      update(uid, (a) => {
        const problem = settingsProblem(kit(), a, settings);
        if (problem) throw new Refused(problem);
        return { ...a, ...settings };
      }),
    rename: async (uid, typed) =>
      update(uid, (a) => {
        const problem = nameProblem(world.agents, uid, typed);
        if (problem) throw new Refused(problem);
        const name = cleanName(typed);
        return {
          ...a,
          name,
          formerly: [...new Set([...a.formerly, a.name])].filter((n) => n !== name),
          ...(a.inUse && { inUse: { ...a.inUse, name } }),
        };
      }),
    use: async (uid) => {
      const agent = find(uid);
      if (agent.yours) throw new Refused(`${agent.name} is in your schema, and your schema is in your code. Copy it from here, and deploy it.`);
      // two presses are one version
      if (agent.version && !hasChanges(kit(), agent)) throw new Refused(`Version ${agent.version} has these settings already.`);
      const [stop] = stopsOf(kit(), agent);
      if (stop) throw new Refused(stop.words);
      const version = draftOf(agent);
      const settings = settingsOf(agent);
      const about = version > 1 ? 'Changed in Studio' : 'First version';
      world.versions = { ...world.versions, [uid]: [...versionsOf(agent), { n: version, day: 'Today', who: 'You', about, runs: 0, settings }] };
      update(uid, (a) =>
        putToUse({
          ...a,
          version,
          ...(version === 1 && { running: true, lately: 'Just turned on. No runs yet', cost: '$0.00' }),
        }),
      );
    },
    setRunning: async (uid, running) =>
      update(uid, (a) => {
        if (!a.version) throw new Refused(`${a.name} is a draft. It has to go live first.`);
        return { ...a, running };
      }),
    forget: async (uid, fact) =>
      update(uid, (a) => ({ ...a, facts: a.facts.filter((f) => f.what !== fact) })),

    async cases(uid) {
      const agent = find(uid);
      return { cases: casesOf(agent), items: itemsOf(agent), ask: sampleAsk(agent, itemsOf(agent)) };
    },
    async saveCase(uid, one) {
      const all = casesOf(find(uid));
      keep(uid, all.some((c) => c.id === one.id) ? all.map((c) => (c.id === one.id ? one : c)) : [...all, one]);
    },
    dropCase: async (uid, id) => keep(uid, casesOf(find(uid)).filter((c) => c.id !== id)),
    async test(uid, item, answers) {
      const agent = find(uid);
      if (!itemsOf(agent).some((i) => i.id === item)) throw new Refused(`There's nothing called ${item} to try it on.`);
      return testRun(kit(), agent, item, answers);
    },
    async compare(uid) {
      const agent = find(uid);
      const there = itemsOf(agent).map((i) => i.id);
      const all = casesOf(agent);
      // what it can read decides what there is to try it on
      const cases = all.filter((c) => there.includes(c.item));
      const left = all.length - cases.length;
      const { inUse } = agent;
      if (inUse && !hasChanges(kit(), agent)) return { cases, left, after: sideOf(kit(), agent, `Version ${agent.version}`, cases) };
      const can = inUse && itemsOf(inUse).some((i) => cases.some((c) => c.item === i.id));
      return {
        cases,
        left,
        ...(can && { before: sideOf(kit(), inUse, `Version ${agent.version}`, cases) }),
        after: sideOf(kit(), agent, `Draft ${draftOf(agent)}`, cases),
      };
    },

    versions: async (uid) => versionsOf(find(uid)),
    goBack: async (uid, n) =>
      update(uid, (a) => {
        const version = versionsOf(a).find((v) => v.n === n);
        if (!version) throw new Refused(`${a.name} never had a version ${n}.`);
        const { limits } = version.settings;
        const least = (of: keyof typeof limits) => Math.min(limits[of], a.limits[of]);
        return {
          ...a,
          ...version.settings,
          limits: { steps: least('steps'), tokens: least('tokens'), minutes: least('minutes'), dollars: least('dollars') },
        };
      }),
    waiting: async (uid) => {
      const { version } = find(uid);
      return waitingFor(uid).map(({ run, what, note, forWhom }) => ({
        ...{ id: run!, on: what, what: note, who: forWhom.replace('for ', ''), version },
        moves: world.moved.includes(run!),
      }));
    },
    async move(uid, run, moves) {
      if (!waitingFor(uid).some((w) => w.run === run)) throw new Refused(`${run} doesn't wait for anybody any more.`);
      world.moved = [...world.moved.filter((r) => r !== run), ...(moves ? [run] : [])];
      changed();
    },
    usual: async (uid) => (find(uid) && tenant === 'Acme' && USUAL[uid]) || null,
  };
};

'use client';

import { Relief, type Picture } from '@lotaki/studio/paper';
import {
  Find,
  Go,
  Heading,
  IconChoice,
  IconGo,
  kept,
  type Meaning,
  names,
  Nothing,
  plural,
  Rows,
  Segmented,
  Sign,
  Title,
  useAct,
  useFind,
  useGoTo,
  useService,
  useStudio,
} from '@lotaki/studio/ui';
import { useMemo, useState, type CSSProperties } from 'react';
import {
  about,
  agentSheets,
  hasChanges,
  NEW,
  onlyLocal,
  startName,
  type Agent,
  type Kit,
  type Template,
} from './share';

/** As small as a word there's only room for a few sheets, so it's four of them, from the bottom to the top. */
const few = (sheets: Picture['sheets']) => {
  const paper = sheets.filter((s) => !s.outline);
  return paper.filter((_, i) => i % Math.ceil(paper.length / 4) === 0);
};

/** With more than this, the page starts as a list. */
const MANY = 12;
const VIEWS = ['cards', 'list'];
/** The view you chose. */
const LOOK = kept('lotaki-studio-agents-view');

const STATES = {
  running: { one: 'Running', many: 'Running' },
  paused: { one: 'Paused', many: 'Paused' },
  draft: { one: 'Draft', many: 'Drafts' },
};
const stateOf = (a: Agent): keyof typeof STATES =>
  a.running ? 'running' : a.version ? 'paused' : 'draft';

const card = (sheets: Picture['sheets'], seed: number): Picture => ({
  view: { seed, rx: 0.44, ry: 0.42, y: 0.48 },
  sheets,
});
/** The one it tries first, and what it falls back to. */
const modelsIn = (a: Agent) => a.models.join(', then ') || 'No model yet';

/** What it's made of, a line for each: what starts it, what it thinks with, and what it can reach. */
function Facts({ agent, kit }: { agent: Agent; kit: Kit }) {
  const { reads, tools } = agent;
  const lines: [Meaning, string][] = [
    ['run', startName(kit, agent)],
    [onlyLocal(kit, agent) ? 'ownMachine' : 'cloud', modelsIn(agent)],
    ['tables', `${plural(reads.length, 'table')}, ${plural(tools.length, 'tool')}`],
  ];
  return (
    <ul className="agf">
      {lines.map(([of, words]) => (
        <li key={of}>
          <Sign of={of} />
          {words}
        </li>
      ))}
    </ul>
  );
}

/** Whether it does anything now, in a word with a color. */
const State = ({ of }: { of: Agent }) => (
  <em
    className={names('st', of.running && 'f')}
    style={{ '--c': of.running ? 'var(--water)' : 'var(--mute)' } as CSSProperties}
  >
    {STATES[stateOf(of)].one}
  </em>
);
/** The settings it runs with, while you may be changing others. */
const live = (a: Agent) => a.inUse ?? a;
const jobOf = (a: Agent) => about(live(a)) || 'No purpose yet';
const lately = (kit: Kit, a: Agent) => (hasChanges(kit, a) ? "Has changes that aren't in use" : a.lately);
/** Its name, and a link as big as the card or the line it's in. */
const Name = ({ of: { name } }: { of: Agent }) => (
  <>
    <span className="agn" aria-hidden="true">
      {name}
    </span>
    <Go page="agents" rest={[name]} className="aga">
      <span className="sr">{name}</span>
    </Go>
  </>
);

type Shown = { agents: Agent[]; kit: Kit; pictures: Map<number, Picture> };
const Cards = ({ agents, kit, pictures }: Shown) => (
  <ul className="gal">
    {agents.map((a) => (
      <li className="win" key={a.uid}>
        <Relief picture={pictures.get(a.uid)!} />
        <div>
          <h2 className="gn">
            <Name of={a} />
            <State of={a} />
          </h2>
          <p>{jobOf(a)}</p>
          <Facts agent={live(a)} kit={kit} />
        </div>
        <p className="gm">
          <span>{lately(kit, a)}</span>
          <span>{a.cost}</span>
        </p>
      </li>
    ))}
  </ul>
);
const Lines = ({ agents, kit, pictures }: Shown) => (
  <Rows
    label="Agents"
    className="agl"
    head={['Agent', 'State', 'Starts', 'Models', 'Lately', 'Cost']}
    rows={agents.map((a) => ({
      key: String(a.uid),
      cells: [
        <span className="agw" key="name">
          <Relief picture={pictures.get(a.uid)!} />
          <span>
            <Name of={a} />
            <small>{jobOf(a)}</small>
          </span>
        </span>,
        <State of={a} key="state" />,
        startName(kit, live(a)),
        modelsIn(live(a)),
        lately(kit, a),
        a.cost,
      ],
    }))}
  />
);

/** What you're looking for. It's kept while you look at one of them, so you come back to the same list. */
export function useLooking() {
  const { typed, clear, field } = useFind('agent-find', 'Find an agent', 'Find by name, job, model or table');
  const [state, setState] = useState(0);
  return {
    typed,
    field,
    state,
    setState,
    clear: () => {
      clear();
      setState(0);
    },
  };
}

/** Everything you'd look for it by. */
const wordsOf = (kit: Kit, a: Agent) =>
  [a.name, ...a.formerly, about(a), startName(kit, a), ...a.models, ...a.tools, ...a.reads]
    .join('\n')
    .toLowerCase();

export function Gallery({
  agents,
  templates,
  kit,
  looking,
}: {
  agents: Agent[];
  templates: Template[];
  kit: Kit;
  looking: ReturnType<typeof useLooking>;
}) {
  const { tenant } = useStudio();
  const { typed, field, state, setState, clear } = looking;
  // past a screen or two of cards a list is quicker to read, until you choose
  const chosen = LOOK.use();
  const view = VIEWS.includes(chosen) ? chosen : agents.length > MANY ? 'list' : 'cards';
  const pictures = useMemo(
    () =>
      new Map(
        agents.map((a) => {
          const sheets = agentSheets(kit, live(a));
          return [a.uid, card(view === 'list' ? few(sheets) : sheets, a.seed)];
        }),
      ),
    [agents, kit, view],
  );
  const running = agents.filter((a) => a.running).length;
  const title = (
    <Title name="Agents." lead={`${running || 'None'} running for ${tenant}.`}>
      {agents.length > 0 && (
        <IconGo of="add" label="New agent" className="btn go" page="agents" rest={[NEW]} />
      )}
    </Title>
  );
  if (!agents.length)
    return (
      <>
        {title}
        <section className="win">
          <Heading
            name="Build the first one"
            about="Start from one that works, or from nothing. It's a draft until you turn it on."
          />
          <Starts templates={templates} kit={kit} />
        </section>
      </>
    );

  const found = agents.filter((a) => typed.split(/\s+/).every((w) => wordsOf(kit, a).includes(w)));
  const wanted = Object.keys(STATES)[state - 1];
  const shown = found.filter((a) => !wanted || stateOf(a) === wanted);
  const View = view === 'list' ? Lines : Cards;
  return (
    <>
      {title}
      <div className="agb">
        <Find low {...field} />
        <Segmented
          className="ags4"
          label="Which agents"
          value={state}
          onPick={setState}
          options={[
            <Counted key="all" name="All" n={found.length} />,
            ...Object.entries(STATES).map(([of, { many }]) => (
              <Counted key={of} name={many} n={found.filter((a) => stateOf(a) === of).length} />
            )),
          ]}
        />
        <IconChoice
          label="How to show them"
          value={VIEWS.indexOf(view)}
          onPick={(i) => LOOK.write(VIEWS[i])}
          options={[
            { of: 'cards', name: 'Cards' },
            { of: 'list', name: 'List' },
          ]}
        />
      </div>
      {shown.length ? (
        <View agents={shown} kit={kit} pictures={pictures} />
      ) : (
        <Nothing of="find" title="No agent like that">
          None of the {agents.length} matches what you&apos;re looking for.{' '}
          <button type="button" className="lk" onClick={clear}>
            See all of them
          </button>
        </Nothing>
      )}
    </>
  );
}

const Counted = ({ name, n }: { name: string; n: number }) => (
  <>
    {name} <small>{n}</small>
  </>
);

/** What you can start from. A press makes the agent and takes you to it. */
function Starts({ templates, kit }: { templates: Template[]; kit: Kit }) {
  const service = useService('agents');
  const act = useAct();
  const goTo = useGoTo();
  const pictures = useMemo(
    () =>
      templates.map(({ agent }) =>
        card(agentSheets(kit, { ...agent, uid: -1 }), agent.seed + 1),
      ),
    [templates, kit],
  );
  const make = (template: string) =>
    act(async () => goTo('agents', [await service.make(template)]), "It's a draft until you turn it on.");
  return (
    <ul className="g4">
      {templates.map((t, i) => (
        <li key={t.name}>
          <button type="button" onClick={() => make(t.name)}>
            <Relief picture={pictures[i]} />
            <span>
              <b>{t.name}</b>
              {t.what}
            </span>
          </button>
        </li>
      ))}
    </ul>
  );
}

export const Templates = (props: { templates: Template[]; kit: Kit }) => (
  <>
    <Title name="What should it do?" lead="Start from one that works, or from a blank sheet." />
    <div className="win">
      <Starts {...props} />
    </div>
    <p className="mu lim">
      Templates live in your schema. They set which models and tools an agent can pick from and
      the highest limits it can ask for, so your customers can build their own without reaching
      further than you allowed.
    </p>
  </>
);

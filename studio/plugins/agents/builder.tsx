'use client';

import { Relief, type Picture } from '@lotaki/studio/paper';
import {
  Divider,
  Editor,
  Go,
  IconButton,
  IconGo,
  isPlaying,
  plural,
  Scroll,
  Shown,
  Sign,
  useAct,
  useAsk,
  useGoTo,
  useKeptSize,
  useRest,
  useService,
  useSize,
  useStudio,
  useTabs,
} from '@lotaki/studio/ui';
import { useEffect, useRef, useState, type SyntheticEvent } from 'react';
import { Below, Schema } from './below';
import { BuildingContext, useEdits, useNearFocus, type Building } from './edit';
import { AgentList, PartLinks, useParts } from './list';
import {
  agentSheets,
  blocks,
  checksOf,
  draftOf,
  hasChanges,
  NEW,
  partOf,
  sheetWords,
  type Agent,
  type Kit,
  type SheetId,
} from './share';

/** How high the checks and the schema under the settings are. */
const BELOW = { start: 236, range: [120, 620] as [number, number], rest: 220, grows: -1 as const };
/** On a phone the schema is a screen of its own. Anywhere else it's under the settings. */
const SCHEMA = 'schema';

export function Builder({ agent: kept, agents, kit }: { agent: Agent; agents: Agent[]; kit: Kit }) {
  const { tenant } = useStudio();
  const goTo = useGoTo();
  const size = useSize();
  const phone = size === 'phone';
  const act = useAct();
  const service = useService('agents');
  const parts = useParts();
  const { agent, isSaving, ...edits } = useEdits(kept);
  const { uid, name, version, running, yours } = agent;
  const usual = useAsk('agents', (s) => s.usual(uid), [uid]);
  const waiting = useAsk('agents', (s) => s.waiting(uid), [uid]);

  const { tabs, close, rename, called, asked } = useAgentTabs(agents);
  // an address without a part, such as a tab, is for the part you were at
  const [last, setLast] = useState(parts[0].id);
  const known = parts.find((p) => p.id === asked);
  if (known && known.id !== last) setLast(known.id);
  const part = known ?? parts.find((p) => p.id === last)!;
  const isSchema = asked === SCHEMA;

  // an address from before it got another name goes on under the new one
  useEffect(() => {
    if (called === name) return;
    if (!tabs.some(({ rest }) => rest[0] === name)) rename([called], [name]);
    goTo('agents', asked ? [name, asked] : [name], { replace: true });
  }, [called, name]);

  // a phone shows the parts or one of them, so each starts at its top, and back you're at the one you came from
  const box = useNearFocus();
  const before = useRef(asked);
  useEffect(() => {
    const from = before.current;
    before.current = asked;
    if (!phone || from === asked) return;
    scrollTo({ top: 0, behavior: 'instant' });
    box.current!.querySelector<HTMLElement>(asked ? '.bk' : `.phl [data-part="${from}"]`)!.focus();
  }, [asked, phone]);

  const [below, setBelow] = useState(isSchema ? 1 : 0);
  const [high, setHigh] = useKeptSize('lotaki-studio-agent-below', BELOW.start);
  const [touched, setTouched] = useState<SheetId | null>(null);
  const [tries, setTries] = useState(0);
  const tried = useRef(0);
  const settings = useRef<HTMLDivElement>(null);
  const found = checksOf(
    kit,
    agent,
    usual.state === 'ready' ? (usual.value ?? undefined) : undefined,
    Object.fromEntries(parts.map((p) => [p.id, p.checks ?? []])),
  );
  const stops = found.found.filter((c) => c.level === 'stop');
  const changed = hasChanges(kit, agent);
  const testing = part.id === 'test' && !!known;

  const picture: Picture = {
    view: { seed: agent.seed, rx: 0.4, ry: 0.41 },
    sheets: agentSheets(kit, agent, { open: phone ? undefined : part.id, touched: touched ?? undefined }),
  };
  /** What you point at or tab to in the settings is lifted in the picture. */
  const touch = (e: SyntheticEvent) =>
    setTouched(((e.target as Element).closest<HTMLElement>('[data-sheet]')?.dataset.sheet as SheetId) ?? null);
  /** Goes from a sheet to its setting. */
  const pick = (sheet: SheetId) => {
    setTouched(sheet);
    if (partOf(sheet) !== part.id) return goTo('agents', [name, partOf(sheet)]);
    settings.current!.querySelector(`[data-sheet="${sheet}"]`)?.scrollIntoView({
      block: 'nearest',
      behavior: isPlaying() ? 'smooth' : 'instant',
    });
  };
  const relief = (
    <Relief
      picture={picture}
      onPoint={(sheet) => setTouched(sheet as SheetId | null)}
      onPick={(sheet) => pick(sheet as SheetId)}
    />
  );

  const runs = running ? `Version ${version} runs` : `Version ${version} is paused`;
  const waits = waiting.state === 'ready' ? waiting.value.length : 0;
  // on a phone these are over the parts, and a part has the room for itself
  const overview = phone && !known && !isSchema;
  const actions = (!phone || overview) && (
    <>
      {version > 0 && (
        <IconButton
          of={running ? 'pause' : 'run'}
          label={running ? 'Pause' : 'Turn it back on'}
          className="btn"
          onClick={() =>
            act(
              () => service.setRunning(uid, !running),
              running ? `${name} starts nothing new until you turn it back on.` : `${name} is running.`,
            )
          }
        />
      )}
      <IconGo
        of={testing ? 'again' : 'test'}
        label={testing ? 'Run again' : 'Test'}
        className="btn"
        page="agents"
        rest={[name, 'test']}
        onClick={() => setTries(tries + 1)}
      />
      {stops.length > 0 || (version > 0 && !changed) ? (
        <button
          type="button"
          className="btn go"
          disabled
          data-tip={stops.length ? stops[0].words : 'The version that runs has the same settings'}
        >
          Go live
        </button>
      ) : (
        <Go className="btn go" page="agents" rest={[name, 'versions']}>
          Go live
        </Go>
      )}
    </>
  );

  const screen = <Shown key={uid} item={part} props={{ agent, edit: edits.edit }} />;
  const building: Building = { ...edits, agents, kit, usual, stops, touched, tries, tried };
  return (
    <BuildingContext value={building}>
      <div className="bld" ref={box}>
        <Editor
          name="Agents"
          lead={`${plural(agents.length, 'agent')} in ${tenant}.`}
          add={{ name: 'New agent', rest: [NEW] }}
          back={overview ? 'Every agent' : name}
          up={overview ? undefined : [name]}
          list={
            <AgentList agents={agents} agent={agent} part={part.id}>
              <PartLinks agent={agent} kit={kit} parts={parts} part={part.id} found={found.found} />
            </AgentList>
          }
          tabs={
            overview || !phone
              ? tabs
              : tabs.map((t) => (t.name === name ? { ...t, name: isSchema ? 'Schema' : part.title } : t))
          }
          open={name}
          onClose={close}
          isChanged={changed || !version}
          state={isSaving ? 'Saving' : !version ? 'Draft. Nothing runs' : changed ? `Saved. ${runs}` : runs}
          actions={actions}
          about={
            !version
              ? `You made this one here, and it belongs to ${tenant}. Nothing runs until it goes live.`
              : changed
                ? `${runs}. You're changing draft ${draftOf(agent)}, and nothing uses it yet.`
                : `${runs}, with exactly these settings.${yours ? ' Change one, and that makes a draft.' : ''}`
          }
          facts={[...(agent.cost ? [agent.cost] : []), ...(waits ? [`${plural(waits, 'run')} waiting`] : [])]}
        >
          {overview ? (
            <div className="phl">
              {relief}
              {found.found.length > 0 && (
                <Go className={`phc ${found.found[0].level}`} page="agents" rest={[name, found.found[0].part]}>
                  <Sign of={stops.length ? 'close' : 'warn'} />
                  <span>
                    {stops.length
                      ? `${plural(stops.length, 'thing')} to fix before it can go live`
                      : `${plural(found.found.length, 'thing')} to look at`}
                  </span>
                  <Sign of="next" />
                </Go>
              )}
              <div className="tll">
                <PartLinks agent={agent} kit={kit} parts={parts} found={found.found}>
                  <ul className="pts" aria-label="What Lotaki writes">
                    <li>
                      <Go page="agents" rest={[name, SCHEMA]} data-part={SCHEMA}>
                        <Sign of="schema" />
                        <span>Schema</span>
                        <small>{plural(blocks(kit, agent).flatMap((b) => b.lines).length, 'line')}</small>
                      </Go>
                    </li>
                  </ul>
                </PartLinks>
              </div>
            </div>
          ) : phone && isSchema ? (
            <Schema agent={agent} />
          ) : part.whole ? (
            screen
          ) : (
            <div
              className="lwp"
              style={phone ? undefined : { gridTemplateRows: `minmax(0, 1fr) 1px min(${high}px, 100% - ${BELOW.rest}px)` }}
            >
              <div className="two" ref={settings}>
                <Scroll
                  key={`${uid} ${part.id}`}
                  className="prtv"
                  role="group"
                  aria-label={part.title}
                  onPointerOver={touch}
                  onPointerLeave={() => setTouched(null)}
                  onFocus={touch}
                  onBlur={() => setTouched(null)}
                >
                  {!phone && (
                    <h2 className="ph">
                      {part.title}. <span>{part.lead}</span>
                    </h2>
                  )}
                  {screen}
                </Scroll>
                {!phone && (
                  <aside className="rel" aria-label="The agent so far">
                    {relief}
                    <p>{touched ? sheetWords(kit, agent, touched) : part.caption}</p>
                  </aside>
                )}
              </div>
              {!phone && (
                <>
                  <Divider label="Height of the checks" across {...BELOW} value={high} onChange={setHigh} />
                  <Below agent={agent} parts={parts} part={part.id} found={found} view={below} onView={setBelow} />
                </>
              )}
            </div>
          )}
        </Editor>
      </div>
    </BuildingContext>
  );
}

/** A tab for each agent you opened. The address goes on with its name, and then with the part. */
function useAgentTabs(agents: Agent[]) {
  const { tabs, at, close, rename } = useTabs({
    has: ([name]) => agents.some((a) => a.name === name),
    first: [],
    tabOf: ([name]) => [name],
  });
  const [, asked] = useRest() as [string, string?];
  return {
    tabs: tabs.map((rest) => ({ rest, name: rest[0], isCode: true, of: 'agents' as const })),
    called: at[0],
    asked,
    close,
    rename,
  };
}

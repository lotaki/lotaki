'use client';

import {
  Detail,
  Field,
  Foot,
  Go,
  IconButton,
  IconGo,
  Part,
  Select,
  Sign,
  Table,
  useAct,
  useAsk,
  useService,
  useStudio,
  wordsFor,
} from '@lotaki/studio/ui';
import { useState } from 'react';
import { Ask } from './ask';
import { ALL_VERBS, dayAfter, dayName, MATRIX, type Held, type People, type Reach, type Who } from './share';

const ENDS = [
  { value: '', name: 'No end' },
  { value: '1', name: 'Until tomorrow' },
  { value: '7', name: 'For a week' },
  { value: '30', name: 'For 30 days' },
];

/** Somebody: what they may do, which roles that comes from, and a way to give them another one. */
export function OneWho({ who, all }: { who: Who; all: People }) {
  const { id, name, about, held, kind } = who;
  const { say } = useStudio();
  const service = useService('people');
  const act = useAct();
  const [giving, setGiving] = useState(false);
  const isYou = id === 'you';
  const inIt = all.whos.filter((w) => w.teams.includes(id));
  const take = async ({ id: entry, role, at, until }: Held) => {
    if (!(await act(() => service.take(entry)))) return;
    say(`${name} ${isYou ? 'no longer have' : 'no longer has'} ${role}. It counts from the next request.`, 'done', {
      name: 'Undo',
      do: () => act(() => service.give(id, role, { at, until }), `${name} ${isYou ? 'have' : 'has'} ${role} again.`),
    });
  };
  const end = giving ? (
    <Give who={who} all={all} onDone={() => setGiving(false)} />
  ) : (
    <Foot
      actions={
        <IconButton of="add" className="btn go" label="Give a role" onClick={() => setGiving(true)} />
      }
    >
      <p>
        {kind === 'team'
          ? 'Everybody in the team gets what you give it.'
          : 'What you give or take counts from the next request.'}
      </p>
    </Foot>
  );
  return (
    <Detail name={name} about={about} end={end}>
      <Ask who={who} tables={all.tables} />
      <section>
        <Part name="Roles" />
        {held.length ? (
          <div className="fg">
            <Table
              className="rls"
              head={['Role', 'Where', 'Until', 'Given by']}
              rows={held.map((h) => ({
                key: String(h.id),
                cells: [
                  <Go key="r" className="lk" page="people" rest={['role', h.role]}>
                    {h.role}
                  </Go>,
                  h.at ? `What belongs to ${h.at.name}` : 'Everywhere',
                  h.until ? dayName(h.until) : 'No end',
                  h.by,
                ],
                action: h.through ? (
                  <IconGo
                    of="people"
                    label={`${h.role} comes from a team`}
                    tip="It comes from a team"
                    page="people"
                    rest={['who', h.through]}
                  />
                ) : (
                  <IconButton of="revoke" label={`Take ${h.role} from ${name}`} tip="Take it away" onClick={() => take(h)} />
                ),
              }))}
            />
          </div>
        ) : (
          <p className="mu">No role yet, so everything is closed.</p>
        )}
      </section>
      {kind === 'team' && (
        <section>
          <Part name="Who's in it" />
          <Links whos={inIt} />
        </section>
      )}
      <Reached who={id} name={name} isYou={isYou} />
    </Detail>
  );
}

/** Names you can press, the first dozen of them. */
export const Links = ({ whos }: { whos: Pick<Who, 'id' | 'name'>[] }) => (
  <p className="row wls">
    {whos.slice(0, 12).map(({ id, name }) => (
      <Go key={id} page="people" rest={['who', id]}>
        {name}
      </Go>
    ))}
    {whos.length > 12 && <span>and {whos.length - 12} more</span>}
  </p>
);

const HOW = { all: 'Every row', some: 'Some rows' };
/** Every table they can do something in. */
function Reached({ who, name, isYou }: { who: string; name: string; isYou: boolean }) {
  const reach = useAsk('people', (s) => s.reach(who), [who]);
  if (reach.state !== 'ready') return reach.state === 'failed' && <p className="mu rch">{wordsFor(reach.error)}</p>;
  const cell = ({ verbs }: Reach, verb: (typeof ALL_VERBS)[number]) => {
    const how = verbs[verb];
    return (
      <span key={verb} className={how ?? 'no'} data-tip={how && HOW[how]}>
        {how && <Sign of="yes" />}
        <span className="sr">{how ? HOW[how] : 'No'}</span>
      </span>
    );
  };
  return (
    <section>
      <Part name={`Everything ${isYou ? 'you' : name} can reach`} />
      {reach.value.length ? (
        <div className="fg">
          <Table
            className="mtx"
            head={MATRIX}
            rows={reach.value.map((r) => ({
              key: r.table,
              cells: [
                <Go key="t" className="lk" page="tables" rest={[r.table]}>
                  {r.name}
                </Go>,
                ...ALL_VERBS.map((v) => cell(r, v)),
              ],
            }))}
          />
        </div>
      ) : (
        <p className="mu">Nothing at all.</p>
      )}
    </section>
  );
}

/** A role to give, for everywhere or for one customer, with an end or without one. */
function Give({ who, all, onDone }: { who: Who; all: People; onDone: () => void }) {
  const service = useService('people');
  const act = useAct();
  const customers = useAsk('people', (s) => (all.tables.some((t) => t.id === 'customer') ? s.rows('customer') : Promise.resolve([])));
  const [role, setRole] = useState('');
  const [where, setWhere] = useState('');
  const [days, setDays] = useState('');
  const gives = new Set(all.roles.flatMap((r) => r.gives ?? []));
  const give = async () => {
    const done = await act(
      () =>
        service.give(who.id, role, {
          ...(where && { at: { table: 'customer', key: where } }),
          ...(days && { until: dayAfter(all.today, Number(days)) }),
        }),
      `${who.name} ${who.id === 'you' ? 'have' : 'has'} ${role} now.`,
    );
    if (done) onDone();
  };
  return (
    <div className="ft gvr" role="group" aria-label={`Give ${who.name} a role`}>
      <Field label="Role">
        <Select
          label="Role"
          value={role}
          startOpen
          groups={[
            {
              options: all.roles
                .filter((r) => r.from === 'custom' || gives.has(r.id))
                .map((r) => ({ value: r.id, name: r.id, note: r.from === 'custom' ? 'Yours' : '' })),
            },
          ]}
          onPick={setRole}
        />
      </Field>
      <Field label="Where">
        <Select
          label="Where"
          value={where}
          groups={[
            { options: [{ value: '', name: 'Everywhere' }] },
            {
              title: 'What belongs to a customer',
              options: (customers.state === 'ready' ? customers.value : []).map((c) => ({ value: c.key, name: c.name })),
            },
          ]}
          onPick={setWhere}
        />
      </Field>
      <Field label="Until">
        <Select label="Until" value={days} groups={[{ options: ENDS }]} onPick={setDays} />
      </Field>
      <span className="row">
        <button className="btn" type="button" onClick={onDone}>
          Cancel
        </button>
        <button className="btn go" type="button" disabled={!role} onClick={give}>
          Give it
        </button>
      </span>
    </div>
  );
}

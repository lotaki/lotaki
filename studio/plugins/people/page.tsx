'use client';

import {
  Answer,
  Find,
  IconGo,
  Nothing,
  num,
  type PickItem,
  Segmented,
  Split,
  Title,
  useAsk,
  useFind,
  useGoTo,
  useRest,
} from '@lotaki/studio/ui';
import { useState } from 'react';
import './people.css';
import { OneRole } from './role';
import { listed, NEW, type People, type Role, type Who } from './share';
import { OneWho } from './who';

const KINDS: Record<Who['kind'], string> = { person: 'Person', team: 'Team', service: 'Service' };
const FROM: Record<Role['from'], string> = { schema: 'In your schema', global: 'From outside', custom: 'Yours' };
const LISTS = ['who', 'role'];

/** The address goes on with "who" and somebody's id, or with "role" and the name of a role. */
export default function PeoplePage() {
  const people = useAsk('people', (s) => s.list());
  return (
    <>
      <Title name="People." lead="Who has which role, and why.">
        <IconGo of="add" label="New role" className="btn go" page="people" rest={['role', NEW]} />
      </Title>
      <Answer of={people}>{(all) => <Lists all={all} />}</Answer>
    </>
  );
}

function Lists({ all }: { all: People }) {
  const { whos, roles } = all;
  const [kind, id] = useRest();
  const goTo = useGoTo();
  const { typed, field } = useFind('people-find', 'Find a person or a role', 'Find');
  /** The list you picked while nothing is open. What's open says which one it's in. */
  const [picked, setPicked] = useState('who');
  const list = LISTS.includes(kind) ? kind : picked;

  const items: ({ id: string; words: string } & PickItem)[] =
    list === 'who'
      ? whos.map((w) => {
          const has = [...new Set(w.held.map((h) => h.role))];
          return {
            id: w.id,
            name: w.name,
            about: has.length ? listed(has) : 'No role yet',
            note: w.outside ? 'From outside' : KINDS[w.kind],
            tone: w.outside ? 'a' : 'mu',
            words: [w.name, KINDS[w.kind], ...has].join(' '),
          };
        })
      : roles.map((r) => {
          const by = whos.filter((w) => w.held.some((h) => h.role === r.id && !h.through));
          return {
            id: r.id,
            name: r.id,
            about: by.length ? listed(by.map((w) => w.name)) : 'Nobody has it',
            note: FROM[r.from],
            tone: r.from === 'custom' ? 'k' : 'mu',
            words: `${r.id} ${r.about}`,
          };
        });
  const found = items.filter(({ words }) => typed.split(/\s+/).every((w) => words.toLowerCase().includes(w)));
  const open = (kind: string, id: string) => goTo('people', [kind, id], { replace: !!id });
  const who = list === 'who' && whos.find((w) => w.id === id);
  const role = list === 'role' && roles.find((r) => r.id === id);

  const right = () => {
    if (who) return <OneWho key={who.id} who={who} all={all} />;
    if (role || (list === 'role' && id === NEW)) return <OneRole key={id} role={role || undefined} all={all} />;
    return (
      <Nothing of="people" title={id ? `There's no ${list === 'who' ? 'one' : 'role'} called ${id}` : 'Nothing is open'}>
        {list === 'who'
          ? 'Pick somebody, and you see which roles they have and everything they can reach. You can also ask why.'
          : 'Pick a role, and you see what it opens and who has it.'}
      </Nothing>
    );
  };
  return (
    <Split
      label={list === 'who' ? 'People' : 'Roles'}
      back="Everyone"
      top={
        <>
          <Find low {...field} />
          <Segmented
            label="What to list"
            options={[
              <>
                People <small>{num(whos.length)}</small>
              </>,
              <>
                Roles <small>{num(roles.length)}</small>
              </>,
            ]}
            value={LISTS.indexOf(list)}
            onPick={(i) => {
              setPicked(LISTS[i]);
              if (LISTS[i] !== kind && id) goTo('people', []);
            }}
          />
        </>
      }
      none={`Nothing here matches “${field.words}”.`}
      options={found}
      value={found.findIndex((f) => f.id === id)}
      onPick={(i) => open(list, found[i].id)}
    >
      {right()}
    </Split>
  );
}

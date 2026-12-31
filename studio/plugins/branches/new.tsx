'use client';

import {
  cleaned,
  Field,
  Foot,
  Go,
  Select,
  Sign,
  TextField,
  useAct,
  useService,
  useStudio,
} from '@lotaki/studio/ui';
import { useState } from 'react';
import { useEnter } from './enter';
import { MAIN, openBranches, type Branch } from './share';

const TERMS = [
  { value: '1', name: 'In a day' },
  { value: '7', name: 'In 7 days' },
  { value: '30', name: 'In 30 days' },
  { value: '', name: 'Never', note: 'you keep it' },
];
/** The most letters in a name. */
const LONGEST = 28;

export function NewBranch({ all }: { all: Branch[] }) {
  const { branch: here } = useStudio();
  const service = useService('branches');
  const act = useAct();
  const enter = useEnter();
  const open = openBranches(all).filter((b) => !b.waits);
  const [typed, setTyped] = useState('');
  const [parent, setParent] = useState(open.some((b) => b.name === here) ? here : MAIN);
  const [days, setDays] = useState('7');
  const name = typed.replace(/-$/, '');
  const taken = ['new', MAIN].includes(name) || all.some((b) => b.name === name);
  const make = async () => {
    const made = { name, parent: parent === MAIN ? null : parent, days: days ? Number(days) : null };
    if (await act(() => service.make(made), `Made ${name}.`))
      enter(name, { page: 'branches', rest: [name] });
  };
  return (
    <form
      className="nbr win"
      onSubmit={(e) => {
        e.preventDefault();
        make();
      }}
    >
      <h2 className="hd2">A new branch</h2>
      <TextField
        id="branch-name"
        label="Name"
        value={typed}
        placeholder="try-new-prices"
        autoFocus
        aria-invalid={taken}
        aria-describedby="branch-note"
        onChange={(e) => setTyped(cleaned(e.target.value, LONGEST, '-'))}
      />
      <Field label="Starts as">
        <Select
          label="Starts as"
          value={parent}
          groups={[
            {
              options: [
                { value: MAIN, name: MAIN, note: 'the real rows' },
                ...open.map((b) => ({ value: b.name, name: b.name })),
              ],
            },
          ]}
          onPick={setParent}
        />
      </Field>
      <Field label="Goes away">
        <Select label="Goes away" value={days} groups={[{ options: TERMS }]} onPick={setDays} />
      </Field>
      <Foot
        actions={
          <>
            <button className="btn go" type="submit" disabled={!name || taken}>
              <Sign of="branches" />
              Make it
            </button>
            <Go className="btn" page="branches">
              Not now
            </Go>
          </>
        }
      >
        <p id="branch-note" className="mu">
          {taken
            ? `There's a branch called ${name} already, or Studio uses that word.`
            : 'It writes one record and takes no space until something changes. Jobs and agents don’t start on what you write in it.'}
        </p>
      </Foot>
    </form>
  );
}

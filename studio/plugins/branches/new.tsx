'use client';

import {
  cleaned,
  Detail,
  Field,
  Foot,
  Go,
  Select,
  TextField,
  useOnce,
  useService,
  useStudio,
} from '@lotaki/studio/ui';
import { useState } from 'react';
import { useEnter } from './enter';
import { MAIN, NEW, openBranches, type Branch } from './share';
import { TERMS } from './words';

/** The most letters in a name. */
const LONGEST = 28;

export function NewBranch({ all }: { all: Branch[] }) {
  const { branch: here } = useStudio();
  const service = useService('branches');
  const act = useOnce();
  const enter = useEnter();
  const open = openBranches(all).filter((b) => !b.waits);
  const [typed, setTyped] = useState('');
  const [parent, setParent] = useState(open.some((b) => b.name === here) ? here : MAIN);
  const [days, setDays] = useState('7');
  const name = typed.replace(/-$/, '');
  const taken = [NEW, MAIN].includes(name) || all.some((b) => b.name === name);
  const make = async () => {
    const made = { name, parent: parent === MAIN ? null : parent, days: days ? Number(days) : null };
    if (await act(() => service.make(made), `Made ${name}.`))
      enter(name, { page: 'branches', rest: [name] });
  };
  return (
    <Detail
      name="A new branch"
      about="It writes one record, and takes no space until something changes."
      end={
        <Foot
          actions={
            <>
              <Go className="btn" page="branches">
                Not now
              </Go>
              <button className="btn go" type="submit" form="branch" disabled={!name || taken}>
                Make it
              </button>
            </>
          }
        >
          <p id="branch-note">
            {taken
              ? `There's a branch called ${name} already, or Studio uses that word.`
              : 'Jobs and agents don’t start on what you write in it.'}
          </p>
        </Foot>
      }
    >
      <form
        id="branch"
        className="frm"
        onSubmit={(e) => {
          e.preventDefault();
          make();
        }}
      >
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
      </form>
    </Detail>
  );
}

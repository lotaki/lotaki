'use client';

import {
  cleaned,
  Confirm,
  Detail,
  flip,
  Foot,
  Go,
  IconButton,
  names,
  Part,
  plural,
  Sign,
  Table,
  TextField,
  useAct,
  useAsk,
  useGoTo,
  useService,
  wordsFor,
} from '@lotaki/studio/ui';
import { useState } from 'react';
import { ALL_VERBS, listed, MATRIX, mayOf, NEW, VERBS, type Effect, type Opens, type People, type Role, type Verb } from './share';
import { Links } from './who';

const FROM: Record<Role['from'], string> = {
  schema: "It's in your schema, so you change it in your code.",
  global: 'Whoever runs this server made it, for all of their customers.',
  custom: "It's yours, and only counts here.",
};

/** What a role opens and who has it. One of your own can be changed, and it says who that touches first. */
export function OneRole({ role, all }: { role?: Role; all: People }) {
  const service = useService('people');
  const act = useAct();
  const goTo = useGoTo();
  const [id, setId] = useState(role?.id ?? '');
  /** What you changed and isn't saved. */
  const [draft, setDraft] = useState<string[]>();
  const isMine = !role || role.from === 'custom';
  const was = role?.may ?? [];
  const may = isMine ? (draft ?? was) : [...mayOf(all.roles, role.id)];
  const on = new Set(may);
  const isChanged = !role || (draft && (draft.length !== was.length || draft.some((m) => !was.includes(m))));
  const has = all.whos.filter((w) => role && w.held.some((h) => h.role === role.id && !h.through));
  const isTaken = !role && all.roles.some((r) => r.id === id);

  const save = async () => {
    if (!(await act(() => service.saveRole({ id, may }, !role), role ? `Saved ${id}.` : `${id} is there. Nobody has it yet.`)))
      return;
    setDraft(undefined);
    if (!role) goTo('people', ['role', id], { replace: true });
  };
  const remove = async () => {
    if (await act(() => service.removeRole(id), `${id} is gone.`)) goTo('people', [], { replace: true });
  };
  const end = isMine ? (
    <Foot
      actions={
        <>
          {role && !isChanged && (
            <Confirm
              label={`Remove ${id}`}
              tip="Remove it"
              summary={<Sign of="remove" />}
              title={`Remove ${id}?`}
              yes={has.length ? undefined : { name: 'Remove it', do: remove }}
            >
              {has.length
                ? `${listed(has.map((w) => w.name))} ${has.length === 1 ? 'has' : 'have'} it. Take it away from them first.`
                : 'Nobody has it, so nobody loses anything.'}
            </Confirm>
          )}
          {role && isChanged && (
            <IconButton of="undo" className="btn" label="Put it back" onClick={() => setDraft(undefined)} />
          )}
          {isChanged && (
            <IconButton of="save" className="btn go" label="Save it" disabled={!id || isTaken} onClick={save} />
          )}
        </>
      }
    >
      {role && isChanged ? (
        <Touches role={{ id, may }} />
      ) : (
        <p>{role ? FROM.custom : 'A role does nothing until somebody has it.'}</p>
      )}
    </Foot>
  ) : (
    <Foot>
      <p>{FROM[role.from]}</p>
    </Foot>
  );
  return (
    <Detail name={role ? role.id : 'New role'} about={role ? role.about : 'For what the roles in your schema have no name for.'} end={end}>
      {!role && (
        <section>
          <TextField
            id="role-name"
            label="Name"
            placeholder="night_shift"
            value={id}
            aria-invalid={isTaken || undefined}
            onChange={(e) => setId(cleaned(e.target.value, 40).replace(new RegExp(`^${NEW}$`), ''))}
          >
            {isTaken && <small className="n">There&apos;s a role called {id} already.</small>}
          </TextField>
        </section>
      )}
      {role && (
        <section>
          <Part name="Who has it" />
          {has.length ? <Links whos={has} /> : <p className="mu">Nobody yet. You give it to somebody on their own page.</p>}
        </section>
      )}
      {!!role?.includes?.length && (
        <section>
          <Part name="It includes" />
          <p className="row wls">
            {role.includes.map((r) => (
              <Go key={r} page="people" rest={['role', r]}>
                {r}
              </Go>
            ))}
          </p>
        </section>
      )}
      <section>
        <Part name="What it opens" note={plural(on.size, 'permission')} />
        <div className="fg">
          <Table
            className={names('mtx', isMine && 'mine')}
            head={MATRIX}
            rows={all.tables
              .filter((t) => isMine || ALL_VERBS.some((v) => on.has(`${t.id}.${v}`)))
              .map((t) => ({
                key: t.id,
                cells: [
                  t.name,
                  ...ALL_VERBS.map((v) => (
                    <Cell key={v} table={t} verb={v} on={on.has(`${t.id}.${v}`)} onFlip={isMine ? (m) => setDraft(flip(may, m)) : undefined} />
                  )),
                ],
              }))}
          />
        </div>
      </section>
    </Detail>
  );
}

/** One permission. In a role of yours you press it, unless nobody here can give it. */
function Cell({
  table,
  verb,
  on,
  onFlip,
}: {
  table: Opens;
  verb: Verb;
  on: boolean;
  onFlip?: (permission: string) => void;
}) {
  const label = `${VERBS[verb]} ${table.name}`;
  if (onFlip && table.verbs.includes(verb))
    return (
      <IconButton
        of="yes"
        className="chk"
        label={label}
        tip={`${on ? 'Take out' : 'Put in'} “${label}”`}
        aria-pressed={on}
        onClick={() => onFlip(`${table.id}.${verb}`)}
      />
    );
  return (
    <span className={on ? 'all' : 'no'} data-tip={onFlip && 'You may not give this'}>
      {on && <Sign of="yes" />}
      <span className="sr">{on ? 'Yes' : 'No'}</span>
    </span>
  );
}

const count = (effects: Effect[], what: 'gains' | 'loses') => effects.filter((e) => e[what].length).map((e) => e.name);
/** Who gains and who loses, before you save. */
function Touches({ role }: { role: Pick<Role, 'id' | 'may'> }) {
  const effects = useAsk('people', (s) => s.tryRole(role), [role.id, ...role.may]);
  const words = () => {
    if (effects.state === 'waiting') return 'Working out who this touches.';
    if (effects.state === 'failed') return wordsFor(effects.error);
    const [gain, lose] = [count(effects.value, 'gains'), count(effects.value, 'loses')];
    const says = [gain.length && `${listed(gain)} would get more`, lose.length && `${listed(lose)} would lose something`];
    return says.some(Boolean) ? `${says.filter(Boolean).join(', and ')}.` : 'Nobody would notice, because nobody gets anything else from it.';
  };
  return <p role="status">{words()}</p>;
}

'use client';

import {
  Answer,
  Detail,
  Facts,
  Field,
  Find,
  Foot,
  IconButton,
  IconGo,
  Note,
  Nothing,
  Select,
  Split,
  TextField,
  Title,
  type Tone,
  useAsk,
  useFind,
  useGoTo,
  useOnce,
  useRest,
  useService,
} from '@lotaki/studio/ui';
import { useState } from 'react';
import './auth.css';
import { DAYS, isAddress, NEW, type Invitation, type Invitations, type InviteState } from './share';

const STATES: Record<InviteState, { name: string; tone: Tone; what: string }> = {
  lost: { name: 'Role is gone', tone: 'a', what: 'Somebody removed the role it gives, so it gives nothing. Withdraw it, and send one with another role.' },
  confirm: { name: 'Needs you', tone: 'a', what: 'They accepted, and whoever invited them had left by then. Somebody else has to stand behind it.' },
  waiting: { name: 'Sent', tone: 'mu', what: "It was sent, and they haven't accepted yet." },
  joining: { name: 'Joining', tone: 'k', what: 'They accepted. Their account is there, and the role follows in a moment.' },
  joined: { name: 'Joined', tone: 'k', what: 'They accepted, and they have the role.' },
  ended: { name: 'Ended', tone: 'mu', what: 'Nobody accepted it in time. You can send another one.' },
  withdrawn: { name: 'Withdrawn', tone: 'mu', what: 'Its link no longer works.' },
};
/** What still needs something from somebody comes first. */
const ORDER = Object.keys(STATES);
const ENDS = [1, DAYS, 30].map((d) => ({ value: String(d), name: d === 1 ? 'A day' : `${d} days` }));

/** The address goes on with the id of an invitation, or with "new". */
export default function InvitationsPage() {
  const invitations = useAsk('auth', (s) => s.invitations());
  return (
    <>
      <Title name="Invitations.">
        <IconGo of="add" label="Invite somebody" className="btn go" page="signing-in/invitations" rest={[NEW]} />
      </Title>
      <Answer of={invitations} shape="split">{(all) => <Lists {...all} />}</Answer>
    </>
  );
}

function Lists({ all, roles }: Invitations) {
  const [id, email = ''] = useRest();
  const goTo = useGoTo();
  const { typed, field } = useFind('invitations-find', 'Find an invitation', 'Find');
  const found = all
    .filter((i) => `${i.email} ${i.role} ${i.by} ${STATES[i.state].name}`.toLowerCase().includes(typed))
    .toSorted((a, b) => ORDER.indexOf(a.state) - ORDER.indexOf(b.state));
  const one = all.find((i) => i.id === id);
  const right = () => {
    if (id === NEW) return <Inviting key={email} email={email} roles={roles} />;
    if (one) return <OneInvitation key={id} invitation={one} />;
    return (
      <Nothing of="people" title={id ? "There's no such invitation" : 'No invitation is open'}>
        Pick one, and you see who sent it and what it gives. An invitation gives its role in the name of whoever sent
        it, so it only gives what they could give themselves.
      </Nothing>
    );
  };
  return (
    <Split
      label="Invitations"
      back="Every invitation"
      top={<Find low {...field} />}
      none={typed ? `Nothing here matches “${field.words}”.` : 'Nobody was invited yet.'}
      options={found.map((i) => ({
        name: i.email,
        about: `${i.role}, from ${i.by}`,
        note: STATES[i.state].name,
        tone: STATES[i.state].tone,
      }))}
      value={found.findIndex((i) => i.id === id)}
      onPick={(i) => goTo('signing-in/invitations', [found[i].id], { replace: !!id })}
    >
      {right()}
    </Split>
  );
}

function OneInvitation({ invitation: { id, email, role, by, sent, until, state } }: { invitation: Invitation }) {
  const service = useService('auth');
  const act = useOnce();
  const open = ['lost', 'waiting', 'confirm'].includes(state);
  const isOver = state === 'ended' || state === 'withdrawn';
  return (
    <Detail
      name={email}
      about={`${role}, from ${by}`}
      end={
        <Foot
          actions={
            <>
              {open && (
                <IconButton
                  of="revoke"
                  className="btn"
                  label={`Withdraw the invitation for ${email}`}
                  tip="Withdraw it"
                  onClick={() => act(() => service.withdraw(id), `The link for ${email} no longer works.`)}
                />
              )}
              {state === 'confirm' && (
                <button
                  className="btn go"
                  type="button"
                  onClick={() => act(() => service.confirm(id), `${email} is joining as ${role}, in your name.`)}
                >
                  Let them in
                </button>
              )}
              {isOver && (
                <IconGo of="again" className="btn" label={`Invite ${email} again`} page="signing-in/invitations" rest={[NEW, email]} />
              )}
            </>
          }
        >
          <p role="status">{STATES[state].what}</p>
        </Foot>
      }
    >
      {state === 'confirm' && (
        <Note of="warn" asks>
          {by} isn&apos;t in this tenant any more, so nobody stands behind this role. If you let them in, it&apos;s you who
          gives it.
        </Note>
      )}
      <Facts
        className="fcs"
        of={[
          ['Gives the role', role],
          ['In the name of', by],
          ['Sent', sent],
          [open ? 'Counts until' : 'Counted until', until],
        ]}
      />
      {state === 'waiting' && (
        <p className="end">
          When they accept, Lotaki asks again whether {by === 'You' ? 'you' : by} may give this role, with the rules as they
          are at that moment.
        </p>
      )}
    </Detail>
  );
}

function Inviting({ email: first, roles }: { email: string; roles: string[] }) {
  const service = useService('auth');
  const act = useOnce();
  const goTo = useGoTo();
  const [email, setEmail] = useState(first);
  const [role, setRole] = useState('');
  const [days, setDays] = useState(String(DAYS));
  const fits = isAddress(email);
  const send = async () => {
    if (await act(() => service.invite(email.trim(), role, Number(days)), `The invitation for ${email.trim()} is on its way.`))
      goTo('signing-in/invitations', [], { replace: true });
  };
  return (
    <Detail
      name="Invite somebody"
      about="They get a link by email. If they have an account on this server already, they keep it."
      end={
        <Foot
          actions={
            <button className="btn go" type="submit" form="invite" disabled={!fits || !role}>
              Send it
            </button>
          }
        >
          <p>You give the role, so it can only be one you may give.</p>
        </Foot>
      }
    >
      <form
        id="invite"
        className="frm"
        onSubmit={(e) => {
          e.preventDefault();
          send();
        }}
      >
        <TextField id="invite-email" label="Their address" type="email" value={email} onChange={(e) => setEmail(e.target.value)} />
        <Field label="Role">
          <Select
            label="Role"
            empty="Pick a role"
            value={role}
            groups={[{ options: roles.map((r) => ({ value: r, name: r })) }]}
            onPick={setRole}
          />
        </Field>
        <Field label="Counts for">
          <Select label="Counts for" value={days} groups={[{ options: ENDS }]} onPick={setDays} />
        </Field>
      </form>
    </Detail>
  );
}

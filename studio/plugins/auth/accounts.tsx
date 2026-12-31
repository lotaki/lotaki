'use client';

import {
  Answer,
  Badge,
  Detail,
  Facts,
  Find,
  Foot,
  IconButton,
  IconGo,
  Nothing,
  num,
  Part,
  Segmented,
  Split,
  Step,
  Steps,
  Table,
  TextField,
  Title,
  useAct,
  useAsk,
  useFind,
  useGoTo,
  useOnce,
  useRest,
  useService,
  useStudio,
} from '@lotaki/studio/ui';
import { OPERATOR } from '@lotaki/studio/plugins/settings/share';
import { useState } from 'react';
import './auth.css';
import { WAYS, whoIs, type Account, type Session } from './share';

/** The address goes on with the id of an account, which is the same as on People. */
export default function AccountsPage() {
  const accounts = useAsk('auth', (s) => s.accounts());
  return (
    <>
      <Title name="Accounts." />
      <Answer of={accounts} shape="choice">{(all) => <Accounts all={all} />}</Answer>
    </>
  );
}

function Accounts({ all }: { all: Account[] }) {
  const [id] = useRest();
  const goTo = useGoTo();
  const { typed, field } = useFind('accounts-find', 'Find an account', 'Find');
  const [which, setWhich] = useState(0);
  const owe = all.filter((a) => a.owes);
  const found = (which ? owe : all).filter((a) => `${a.name} ${a.email}`.toLowerCase().includes(typed));
  const one = all.find((a) => a.id === id);
  return (
    <Split
      label="Accounts"
      back="Every account"
      top={
        <>
          <Find low {...field} />
          <Segmented
            label="Which accounts"
            options={[
              <>
                All <small>{num(all.length)}</small>
              </>,
              <>
                Need a factor <small>{num(owe.length)}</small>
              </>,
            ]}
            value={which}
            onPick={setWhich}
          />
        </>
      }
      none={typed ? `Nothing here matches “${field.words}”.` : 'Everybody who needs a second factor has one.'}
      options={found.map((a) => ({
        name: a.name,
        about: a.email,
        note: a.owes ? 'Needs a second factor' : a.ways.map((w) => WAYS[w.kind].name)[0],
        tone: a.owes ? 'a' : 'mu',
      }))}
      value={found.findIndex((a) => a.id === id)}
      onPick={(i) => goTo('signing-in/accounts', [found[i].id], { replace: !!id })}
    >
      {one ? (
        <OneAccount key={id} account={one} />
      ) : (
        <Nothing of="people" title={id ? `There's no account called ${id}` : 'No account is open'}>
          Pick one, and you see how they sign in, where they&apos;re signed in now and what was tried. What they may do is
          on People.
        </Nothing>
      )}
    </Split>
  );
}

function OneAccount({ account }: { account: Account }) {
  const { id, name, email, since, ways, factor, owes, signIns } = account;
  const { may } = useStudio();
  const service = useService('auth');
  const act = useAct();
  const sessions = useAsk('auth', async (s) => (await s.sessions()).filter((x) => x.who === id), [id]);
  const [helping, setHelping] = useState(false);
  const mine = sessions.state === 'ready' ? sessions.value : [];
  const others = mine.filter((s) => !s.yours).length;
  const isYou = id === 'you';
  const end = helping ? (
    <HelpForm account={account} onDone={() => setHelping(false)} />
  ) : (
    <Foot
      actions={
        <>
          <IconGo of="people" className="btn" label={`What ${isYou ? 'you' : name} may do`} page="people" rest={['who', id]} />
          {!isYou && may(OPERATOR) && (
            <button className="btn" type="button" onClick={() => setHelping(true)}>
              Sign in as {name}
            </button>
          )}
          <IconButton
            of="kill"
            className="btn"
            label={isYou ? 'End your other sessions' : `End every session of ${name}`}
            disabled={!others}
            onClick={() =>
              act(() => service.endAll(id), `${isYou ? "You're" : `${name} is`} signed out ${isYou ? 'everywhere else' : 'everywhere'}.`)
            }
          />
        </>
      }
    >
      <p>A session you end is refused from the next request on. {isYou ? 'You keep' : 'They keep'} the account and the roles.</p>
    </Foot>
  );
  return (
    <Detail name={name} about={email} end={end}>
      <Facts
        className="fcs"
        of={[
          ['Account since', since],
          [
            'Second factor',
            factor ?? (
              <span key="f" className={owes ? 'a' : undefined}>
                {owes ? 'None yet. The next time they sign in, they have to add one.' : "None, and they don't need one."}
              </span>
            ),
          ],
        ]}
      />
      <section>
        <Part name={`How ${isYou ? 'you sign' : 'they sign'} in`} />
        <div className="fg">
          <Table
            head={['With', 'Kind', 'Added', 'Last used']}
            rows={ways.map((w) => ({ key: w.id, cells: [w.name, WAYS[w.kind].name, w.added, w.last] }))}
          />
        </div>
      </section>
      <section>
        <Part name="Signed in now" />
        {mine.length ? (
          <div className="fg">
            <Devices sessions={mine} />
          </div>
        ) : (
          <p className="mu">Nowhere at the moment.</p>
        )}
      </section>
      <section>
        <Part name="Lately" />
        <Steps>
          {signIns.map((s) => (
            <Step key={s.id} color={s.ok ? '#3f9ea5' : '#ee7d52'} note={s.when} tone="mu">
              {s.what}, from {s.from}
            </Step>
          ))}
        </Steps>
      </section>
    </Detail>
  );
}

/** Devices of one account, or of everybody with `who`. */
export function Devices({ sessions, who }: { sessions: Session[]; who?: (session: Session) => React.ReactNode }) {
  const service = useService('auth');
  const act = useAct();
  return (
    <Table
      className="dvs"
      head={[...(who ? ['Who'] : []), 'Device', 'With', 'From', 'Last seen', ...(who ? ['Ends'] : [])]}
      rows={sessions.map((s) => ({
        key: s.id,
        cells: [
          ...(who ? [who(s)] : []),
          <span key="d" className="dvc">
            {s.device}
            {s.helper && <Badge of="shared" words={`${whoIs(s.helper)} signed in as ${s.name}`} />}
          </span>,
          <span key="h" className="dvc">
            {s.how}
            {s.sure && <Badge of="sealed" words="And a second factor" />}
          </span>,
          s.from,
          s.last,
          ...(who ? [s.until] : []),
        ],
        action: s.yours ? (
          <span className="mu">You&apos;re here</span>
        ) : (
          <IconButton
            of="kill"
            label={`End ${s.name}'s session on ${s.device}`}
            tip="End it"
            // the row under it moves up, and the second click of a double click isn't for that one
            onClick={({ detail }) => detail < 2 && act(() => service.endSession(s.id), `The next request from ${s.device} is refused.`)}
          />
        ),
      }))}
    />
  );
}

/** You sign in as them with a reason, and both names are in the log. */
function HelpForm({ account: { id, name }, onDone }: { account: Account; onDone: () => void }) {
  const service = useService('auth');
  const act = useOnce();
  const goTo = useGoTo();
  const [why, setWhy] = useState('');
  const start = async () => {
    if (await act(() => service.help(id, why), `You're signed in as ${name} for an hour. The log has both names.`)) {
      onDone();
      goTo('signing-in/helping');
    }
  };
  return (
    <form
      className="ft hlp"
      aria-label={`Sign in as ${name}`}
      onSubmit={(e) => {
        e.preventDefault();
        start();
      }}
    >
      <TextField
        id="help-why"
        label={`Why you need to be ${name}. They can read this.`}
        value={why}
        autoFocus
        onChange={(e) => setWhy(e.target.value)}
      />
      <span className="row">
        <button className="btn" type="button" onClick={onDone}>
          Cancel
        </button>
        <button className="btn go" type="submit" disabled={!why.trim()}>
          Sign in as {name}
        </button>
      </span>
    </form>
  );
}

'use client';

import { Answer, Go, IconButton, Step, Steps, Title, Toggle, useAct, useAsk, useService } from '@lotaki/studio/ui';
import './auth.css';
import { whoIs, type Help, type Helping } from './share';

/** Somebody who runs the server can sign in as one of your people to help, unless you don't want that. */
export default function HelpingPage() {
  const helping = useAsk('auth', (s) => s.helping());
  return (
    <>
      <Title name="Help from outside." />
      <Answer of={helping} shape="rows">{(now) => <All now={now} />}</Answer>
    </>
  );
}

function All({ now: { allowed, all } }: { now: Helping }) {
  const service = useService('auth');
  const act = useAct();
  return (
    <>
      <div className="win alw">
        <Toggle
          id="allow-help"
          name="Let whoever runs this server sign in as your people"
          note="They need a reason, and it ends after an hour. They can't give access, approve anything or change how somebody signs in."
          checked={allowed}
          onChange={(on) =>
            act(
              () => service.allowHelp(on),
              on ? 'They can help you again.' : 'Nobody from outside can sign in as your people now.',
            )
          }
        />
      </div>
      {all.length ? (
        all.map((h) => <One key={h.id} help={h} />)
      ) : (
        <p className="emp">Nobody was ever signed in as one of your people.</p>
      )}
    </>
  );
}

function One({ help: { id, helper, who, name, why, when, until, did } }: { help: Help }) {
  const service = useService('auth');
  const act = useAct();
  return (
    <section className="win hlps" aria-label={`${helper} as ${name}, ${when}`}>
      <div className="bdh">
        <div>
          <h2 className="hd2">
            {helper} as{' '}
            <Go page="signing-in/accounts" rest={[who]} className="lk tap">
              {name}
            </Go>
          </h2>
          <p>
            {why} <span className="mu">{when}</span>
          </p>
        </div>
        <span className="row">
          <em className={until ? 'a' : 'mu'}>{until ? `Ends ${until}` : 'Over'}</em>
          {until && (
            <IconButton
              of="kill"
              label={`End it, so ${whoIs(helper)} out`}
              tip="End it"
              onClick={({ detail }) => detail < 2 && act(() => service.endHelp(id), `${whoIs(helper)} not signed in as ${name} any more.`)}
            />
          )}
        </span>
      </div>
      <Steps>
        {did.map((d) => (
          <Step key={d} color="#3f9ea5">
            {d}
          </Step>
        ))}
      </Steps>
    </section>
  );
}

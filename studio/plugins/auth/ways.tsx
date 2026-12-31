'use client';

import {
  Answer,
  Confirm,
  Go,
  num,
  Part,
  plural,
  Segmented,
  Sign,
  Title,
  Toggle,
  useAct,
  useAsk,
  useService,
  useStudio,
} from '@lotaki/studio/ui';
import { OPERATOR } from '@lotaki/studio/plugins/settings/share';
import './auth.css';
import { FACTORS, WAYS, type WayNow, type Ways } from './share';

/** Accounts belong to the whole server, so how people sign in is the same for every tenant on it. */
export default function WaysPage() {
  const ways = useAsk('auth', (s) => s.ways());
  return (
    <>
      <Title name="Ways to sign in." />
      <Answer of={ways} shape="rows">{(now) => <AllWays now={now} />}</Answer>
    </>
  );
}

function AllWays({ now: { ways, factor, accounts, withFactor } }: { now: Ways }) {
  const { may } = useStudio();
  const service = useService('auth');
  const act = useAct();
  const operator = may(OPERATOR);
  return (
    <div className="two">
      <section className="win">
        <Part name="What people sign in with" />
        <ul className="wys">
          {ways.map((w) => (
            <li key={w.kind}>
              <OneWay way={w} disabled={!operator} />
            </li>
          ))}
        </ul>
      </section>
      <section className="win">
        <Part name="Who needs a second factor" />
        <div className="fct">
          <Segmented
            label="Who needs a second factor"
            className="tri"
            options={FACTORS}
            value={factor}
            disabled={() => !operator}
            onPick={(i) =>
              act(
                () => service.setFactor(i),
                i ? `${FACTORS[i]} ${i === 1 ? 'need' : 'needs'} a second factor from the next time they sign in.` : 'Nobody needs a second factor now.',
              )
            }
          />
          <p>
            Set up for {num(withFactor)} of {plural(accounts, 'account')} here.{' '}
            <Go page="signing-in/accounts" className="lk tap">
              See who
            </Go>
          </p>
          <p>
            A rule in your schema can ask for it as well, for some tables only. Then somebody confirms once more when they
            get there, whatever you pick here.
          </p>
        </div>
      </section>
      <p className="lim">
        {operator
          ? 'The page people sign in on comes from the server, and never from Studio. A page that plugins can read shouldn’t ask for a password.'
          : `Changing this takes the right called ${OPERATOR}, because it counts for everybody on the server.`}
      </p>
    </div>
  );
}

/** What to know before you turn something off. */
export const NothingElse = ({ only }: { only: number }) =>
  `${plural(only, 'account')} here ${only === 1 ? 'has' : 'have'} nothing else to sign in with. They stay out until it's on again.`;

/** Turning a way off can lock people out, so it says how many first. */
function OneWay({ way: { kind, on, used, only }, disabled }: { way: WayNow; disabled: boolean }) {
  const { name, about } = WAYS[kind];
  const service = useService('auth');
  const act = useAct();
  const set = (to: boolean) => act(() => service.setWay(kind, to), `${name} is ${to ? 'on' : 'off'}.`);
  const locks = on && !!only;
  return (
    <>
      <Toggle
        id={`way-${kind}`}
        name={name}
        note={
          <>
            {about}
            <b>{used ? `Used by ${plural(used, 'account')} here.` : 'Nobody here uses it.'}</b>
          </>
        }
        checked={on}
        disabled={disabled || locks}
        onChange={set}
      />
      {locks && !disabled && (
        <Confirm
          label={`Turn off ${name}`}
          tip="Turn it off"
          summary={<Sign of="kill" />}
          title={`Turn off ${name}?`}
          yes={{ name: 'Turn it off', className: 'no', do: () => set(false) }}
        >
          <NothingElse only={only} />
        </Confirm>
      )}
    </>
  );
}

'use client';

import { Answer, Go, num, Rows, Title, type Tone, useAsk } from '@lotaki/studio/ui';
import './auth.css';
import type { Attempt } from './share';

const STATES: Record<Attempt['state'], { name: string; tone: Tone }> = {
  slowed: { name: 'Slowed down', tone: 'a' },
  stopped: { name: 'Stopped', tone: 'n' },
  over: { name: 'Over', tone: 'mu' },
};

/** The server counts, whichever plugin signs people in. */
export default function AttemptsPage() {
  const attempts = useAsk('auth', (s) => s.attempts());
  return (
    <>
      <Title name="Failed attempts." />
      <Answer of={attempts} shape="rows">
        {(all) =>
          all.length ? (
            <Rows
              label="Failed attempts"
              head={['On', 'Tries', 'When', 'Now', 'What that means']}
              rows={all.map((a) => ({
                key: a.id,
                cells: [
                  a.who ? (
                    <Go key="w" className="lk" page="signing-in/accounts" rest={[a.who]}>
                      {a.on}
                    </Go>
                  ) : (
                    <code key="w">{a.on}</code>
                  ),
                  num(a.tries),
                  a.when,
                  <em key="s" className={STATES[a.state].tone}>
                    {STATES[a.state].name}
                  </em>,
                  a.what,
                ],
              }))}
            />
          ) : (
            <p className="emp">Nobody typed too many wrong passwords.</p>
          )
        }
      </Answer>
      <p className="lim">
        The server counts by account and by where a try comes from. A device that signed in before isn&apos;t locked out by
        somebody else&apos;s tries, and a wrong password gets the same answer as an address nobody has.
      </p>
    </>
  );
}

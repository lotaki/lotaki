'use client';

import { Answer, Find, Go, Scroll, Title, useAsk, useFind } from '@lotaki/studio/ui';
import { Devices } from './accounts';
import './auth.css';

/** Every device somebody of this tenant is signed in on. */
export default function SessionsPage() {
  const sessions = useAsk('auth', (s) => s.sessions());
  const { typed, field } = useFind('sessions-find', 'Find a person or a device', 'Find');
  return (
    <>
      <Title name="Sessions." />
      <Answer of={sessions} shape="rows">
        {(all) => {
          const found = all.filter((s) => `${s.name} ${s.device} ${s.from} ${s.how}`.toLowerCase().includes(typed));
          return (
            <div className="win ses">
              <Find {...field} low />
              {found.length ? (
                <Scroll className="fg scx" role="group" aria-label="Sessions" tabIndex={0}>
                  <Devices
                    sessions={found}
                    who={(s) => (
                      <Go key="w" className="lk" page="signing-in/accounts" rest={[s.who]}>
                        {s.name}
                      </Go>
                    )}
                  />
                </Scroll>
              ) : (
                <p className="emp">Nothing here matches “{field.words}”.</p>
              )}
            </div>
          );
        }}
      </Answer>
      <p className="lim">A lost phone? End its session, and its next request is refused.</p>
    </>
  );
}

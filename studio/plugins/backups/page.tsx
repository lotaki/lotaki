'use client';

import { Answer, Moments, Title, useAct, useAsk, useService, useStudio } from '@lotaki/studio/ui';
import { useState } from 'react';

export default function Backups() {
  const moments = useAsk('backups', (s) => s.moments());
  return (
    <>
      <Title name="Backups." lead="Pick any moment in the last 7 days." />
      <Answer of={moments}>
        {(all) =>
          all.length ? <Restore moments={all} /> : <p className="emp">There&apos;s no backup yet.</p>
        }
      </Answer>
    </>
  );
}

function Restore({ moments }: { moments: string[] }) {
  const { tenant } = useStudio();
  const service = useService('backups');
  const act = useAct();
  // null is the last one, also when a new one comes in
  const [picked, setPicked] = useState<string | null>(null);
  const [done, setDone] = useState('');
  const at = picked === null ? moments.length - 1 : Math.max(0, moments.indexOf(picked));
  const moment = moments[at];
  const restore = (what: 'everything' | 'tenant') =>
    act(async () => setDone(await service.restore(moment, what)), '');
  return (
    <div className="win">
      <Moments
        id="backup-moment"
        moments={moments}
        value={at}
        onChange={(i) => {
          setPicked(moments[i]);
          setDone('');
        }}
      />
      <ul className="mem">
        <li>
          <span>
            Everything
            <small>Restores next to the live database, so you can look first</small>
          </span>
          <button className="btn" type="button" onClick={() => restore('everything')}>
            Restore a copy<span className="sr"> of everything</span>
          </button>
        </li>
        <li>
          <span>
            Only {tenant}
            <small>Other tenants aren&apos;t touched</small>
          </span>
          <button className="btn" type="button" onClick={() => restore('tenant')}>
            Restore a copy<span className="sr"> of {tenant}</span>
          </button>
        </li>
      </ul>
      <p className="nt" role="status">
        {done || 'In a restored copy no run carries on and no agent starts until you say so.'}
      </p>
    </div>
  );
}

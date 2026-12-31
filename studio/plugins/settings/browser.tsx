'use client';

import { Foot, forget, keptNames, Pop, Sign, useStudio } from '@lotaki/studio/ui';
import { useState } from 'react';

/** What this browser keeps for Studio, in words, and a way to forget all of it. */
export default function Browser() {
  const { items, say } = useStudio();
  const [names, setNames] = useState(keptNames);
  const known = items('settings/kept');
  const isKnown = (name: string, starts: string[]) => starts.some((s) => name.startsWith(s));
  const lines = [
    ...known.filter((k) => names.some((n) => isKnown(n, k.starts))).map((k) => k.title),
    ...(names.some((n) => !known.some((k) => isKnown(n, k.starts))) ? ['Something from another page'] : []),
  ];
  return (
    <>
      {lines.length ? (
        <ul className="kpt">
          {lines.map((line) => (
            <li key={line}>{line}</li>
          ))}
        </ul>
      ) : (
        <p className="nt">Nothing yet. Pin a table or pick a theme, and it stands here.</p>
      )}
      {lines.length > 0 && (
        <Foot>
          <Pop
            label="Forget all of it"
            className="cfm lft"
            summary={
              <>
                <Sign of="remove" />
                <span>Forget all of it</span>
              </>
            }
          >
            <h3>Forget all of it</h3>
            <p>Studio starts here as if you&apos;d never been. Your data and the server&apos;s settings stay.</p>
            <button
              type="button"
              className="btn"
              onClick={() => {
                forget(names);
                setNames(keptNames());
                say('This browser has forgotten it.');
              }}
            >
              Forget it
            </button>
          </Pop>
        </Foot>
      )}
    </>
  );
}

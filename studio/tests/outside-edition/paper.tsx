'use client';

import { pile, RAMP, RED, Relief, solid, SUN, TEAL, type Picture } from '@lotaki/studio/paper';
import { useMemo, useState } from 'react';

const COLORS = [...TEAL, ...SUN, ...RED];

/** Reliefs in every state one can be in. */
export default function Paper() {
  const [sheets, setSheets] = useState(6);
  const [other, setOther] = useState(false);
  const [hidden, setHidden] = useState(false);
  const [gone, setGone] = useState(false);
  const [pointed, setPointed] = useState('nothing');
  const [picked, setPicked] = useState('nothing');
  const main = useMemo<Picture>(
    () => ({
      sheets: pile(sheets, (i) => ({ c: other ? COLORS[i] : RAMP[i], lift: other ? 0.1 : 0 })),
      view: (width) => (width > 500 ? { rx: 0.3, seed: other ? 3 : 2 } : {}),
    }),
    [sheets, other],
  );
  const odd = useMemo<Picture>(
    () => ({
      sheets: [
        ...pile(1, () => ({ c: RAMP[0] })),
        ...pile(2, (i) => ({ c: RAMP[i + 3], hidden: !i, outline: !!i, x: 0.1, y: 0.1 }), 0.5, 10),
        { id: 'far', t: 1, c: RAMP[8] },
      ],
      view: { x: 0.4, y: 0.5, rx: 0.4, ry: 0.4, scale: 1, seed: 4 },
    }),
    [],
  );
  return (
    <>
      <h1>Paper</h1>
      <p id="solid">{solid(odd.sheets)}</p>
      <p id="pointed">{pointed}</p>
      <p id="picked">{picked}</p>
      {[
        { name: 'One more', run: () => setSheets(sheets + 1) },
        { name: 'One less', run: () => setSheets(sheets - 1) },
        { name: 'Another look', run: () => setOther(!other) },
        { name: 'Hide it', run: () => setHidden(!hidden) },
        { name: 'Take it away', run: () => setGone(!gone) },
      ].map(({ name, run }) => (
        <button key={name} className="btn" type="button" onClick={run}>
          {name}
        </button>
      ))}
      <style>{'canvas { display: block; width: 100%; height: 300px }'}</style>
      {!gone && (
        <div hidden={hidden}>
          <Relief
            picture={main}
            className="main"
            onPoint={(id) => setPointed(`${id}`)}
            onPick={(id) => setPicked(`${id}`)}
          />
        </div>
      )}
      <Relief picture={odd} className="odd" />
    </>
  );
}

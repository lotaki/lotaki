'use client';

import { useWhole } from '@lotaki/studio/ui';
import { useState } from 'react';

/** Crashes until the test says it's mended. */
export default function Crash() {
  if (!(globalThis as { mended?: boolean }).mended) throw new Error('Crashed on purpose');
  return <Mended />;
}
function Mended() {
  const [, setWhole] = useWhole();
  const [again, setAgain] = useState(false);
  if (again) throw new Error('Crashed on purpose');
  return (
    <>
      <h1>Mended</h1>
      <button className="btn" type="button" onClick={() => setWhole(true)}>
        Whole window
      </button>
      <button className="btn" type="button" onClick={() => setAgain(true)}>
        Break it
      </button>
    </>
  );
}

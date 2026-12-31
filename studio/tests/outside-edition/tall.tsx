'use client';

import { IconButton, Scroll, Title, useWhole } from '@lotaki/studio/ui';

export default function Tall() {
  const [whole, setWhole] = useWhole();
  return (
    <>
      <Title name="Tall." lead="As tall as the window." />
      <IconButton
        of={whole ? 'shrink' : 'expand'}
        label={whole ? 'Bring the menu back' : 'Use the whole window'}
        onClick={() => setWhole(!whole)}
      />
      <Scroll id="long" className="win" tabIndex={0} role="group" aria-label="Long" style={{ flex: 1 }}>
        <div style={{ height: 3000, width: 3000 }}>Long</div>
      </Scroll>
    </>
  );
}

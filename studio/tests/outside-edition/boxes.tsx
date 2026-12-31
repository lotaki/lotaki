'use client';

import { Icon, plural, Shown, Slot, useStudio } from '@lotaki/studio/ui';

const HOOK = { path: 'M4 12l6 6L20 6' };

export default function Boxes() {
  const [cell] = useStudio().items('trouble/cell');
  return (
    <>
      <h1>Boxes</h1>
      <p>
        {plural(1, 'cell')}, {plural(1200, 'row')}: <Shown item={cell} props={{}} broken="plain" />
      </p>
      <p id="icons">
        <Icon name={HOOK} />
        <Icon name={HOOK} moves="shimmer" color="tomato" pace={3} />
        <Icon name="save" mood="error" moves="pulse" />
        <Icon name="save" mood="loading" />
      </p>
      <Slot point="trouble/box" props={{}} />
    </>
  );
}

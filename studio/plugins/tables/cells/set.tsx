'use client';

import type { CellProps } from '../points';

export default function Words({ words }: CellProps) {
  return (
    <span className="set">
      {words.split(', ').map((w) => (
        <span key={w}>{w}</span>
      ))}
    </span>
  );
}

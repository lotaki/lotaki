'use client';

import type { CSSProperties } from 'react';
import type { CellProps } from '../points';

export default function Choice({ column, value, words }: CellProps) {
  return (
    <span className="cho" style={{ '--c': column.choices?.[value] } as CSSProperties}>
      {words}
    </span>
  );
}

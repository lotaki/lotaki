'use client';

import type { CellProps } from '../points';

/** Money and dates are only words. They're here so a plugin can show them its own way. */
export default function Plain({ words }: CellProps) {
  return words;
}

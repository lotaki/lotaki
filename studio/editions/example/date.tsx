'use client';

import type { CellProps } from '@lotaki/studio/plugins/tables';

export default function KeptDate({ value }: CellProps) {
  return <code>{value}</code>;
}

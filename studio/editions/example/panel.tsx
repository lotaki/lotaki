'use client';

import type { Table } from '@lotaki/studio/plugins/tables';
import { plural } from '@lotaki/studio/ui';

export default function Sealed({ table }: { table: Table }) {
  const sealed = table.columns.filter((c) => c.sealed).map((c) => c.name);
  return (
    <p className="nt">
      The example edition added this box. {table.name} has {plural(table.columns.length, 'column')}
      {sealed.length ? `, and ${sealed.join(', ')} is sealed.` : ', and none of them is sealed.'}
    </p>
  );
}

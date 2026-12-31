'use client';

import { Badge, Shown, Sign, useStudio } from '@lotaki/studio/ui';
import { keysOf, KINDS, type Column, type Db, type TableKind, type Value as Kept } from '../share';
import './value.css';

/** One value, the way it looks in the grid. A plugin can draw a kind of its own. */
export function Value({
  db,
  table,
  column,
  value,
}: {
  db: Db;
  table: string;
  column: Column;
  value: Kept;
}) {
  const cell = useStudio()
    .items('tables/cell')
    .find((c) => c.id === column.kind);
  const words = db.shown(table, column, value);
  if (column.sealed)
    return (
      <span className="vl sealed">
        <Sign of="sealed" />
        {words}
      </span>
    );
  if (value === null || value === undefined || !words)
    return <span className="vl none">{words || 'Empty'}</span>;
  return (
    <span className="vl">
      {cell ? <Shown item={cell} props={{ column, value, words }} broken={words} /> : words}
    </span>
  );
}

/** What a column is for: PK, FK and so on, with what that means. */
export const KeyTags = ({ db, table, column }: { db: Db; table: string; column: Column }) =>
  keysOf(db, table, column).map(([tag, about]) => (
    <span key={tag} className="pfk" data-tip={about}>
      {tag}
      <span className="sr">, {about}</span>
    </span>
  ));

/** What kind of table it is. An ordinary one has no mark. */
export const KindBadge = ({ kind }: { kind: TableKind }) =>
  kind === 'rows' ? null : <Badge of={KINDS[kind].of} words={KINDS[kind].tag} />;

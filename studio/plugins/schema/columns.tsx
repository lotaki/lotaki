'use client';

import { Go, IconButton, names, Scroll, Sign, Table as Grid, useStudio } from '@lotaki/studio/ui';
import { KeyTags } from '@lotaki/studio/plugins/tables/pieces';
import { fieldIcon, keysOf, MERGES, type Column, type Db, type Table } from '@lotaki/studio/plugins/tables/share';
import type { ReactNode } from 'react';
import { columnsIn, editOn, editsOf, isFor, isIndexed, isKey, type SchemaEdit, type SchemaView } from './share';
import { typeOf } from './types';

const HEAD = ['Column', 'What it is', 'Keys', 'Two edits at once', 'Who writes it', 'Used by'];
/** The ones there's room for next to the map. */
const FEW = 3;

/** Every column of a table, and what this branch does to it. */
export function Columns({
  db,
  table: shape,
  view: { edits, own, users },
  few,
  at,
  onPoint,
  actionOf,
  onKeep,
}: {
  db: Db;
  table: Table;
  view: SchemaView;
  /** Only the first few facts about each. */
  few?: boolean;
  at?: string | null;
  onPoint?: (id: string | null) => void;
  /** What you can do with one, when you can change it here. */
  actionOf?: (column: Column) => ReactNode;
  /** Takes back that a column was dropped. */
  onKeep?: (edit: SchemaEdit) => void;
}) {
  const { id: table } = shape;
  const { branch } = useStudio();
  const isChanged = (column: Column) =>
    editsOf(own, table, 'add').some((e) => e.field.id === column.id) ||
    !!editOn(own, table, 'seal', column) ||
    !!editOn(own, table, 'unique', column);
  // one that was for another column with the same name did nothing
  const dropped = editsOf(own, table, 'drop').filter((e) => shape.gone!.some((c) => c.id === e.id && isFor(e, c)));
  const cut = <T,>(cells: T[]) => (few ? cells.slice(0, FEW) : cells);
  const nameOf = (sign: ReactNode, id: string) => (
    <span className="scn">
      {sign}
      <b>{id}</b>
    </span>
  );
  return (
    <Scroll className="fg scl" role="group" aria-label={`The columns of ${shape.name}`} tabIndex={0}>
      <Grid
        className="act"
        head={cut(HEAD)}
        rows={[
          ...columnsIn(shape).map((column) => {
            const { id, merge, sealed, outside, to } = column;
            const isUnique = !!editOn(edits, table, 'unique', column);
            const hasIndex = isIndexed(shape, column) && !isKey(shape, id);
            return {
              key: id,
              line: {
                className: names(isChanged(column) && 'new', at === id && 'hot'),
                onPointerEnter: () => onPoint?.(id),
                onPointerLeave: () => onPoint?.(null),
              },
              action: actionOf?.(column) ?? <></>,
              cells: cut([
                nameOf(<Sign of={fieldIcon(column)} />, id === 'key' ? 'id' : id),
                <>
                  {to ? (
                    <Go className="lk" page="schema" rest={[to]}>
                      Link to {db.tableOf(to).name}
                    </Go>
                  ) : id === 'key' ? (
                    'ID'
                  ) : (
                    typeOf(column.kind)
                  )}
                  {sealed && ', personal'}
                </>,
                (hasIndex || isUnique || keysOf(db, table, column).length > 0) && (
                  <span className="sct">
                    <KeyTags db={db} table={table} column={column} />
                    {isUnique && <span className="pfk">unique</span>}
                    {hasIndex && (
                      <span className="pfk" data-tip="Looking it up is quick">
                        index
                      </span>
                    )}
                  </span>
                ),
                merge ? MERGES[merge] : <span className="mu">The second one is refused</span>,
                outside ? 'Outsiders too' : <span className="mu">Your people</span>,
                users[`${table}.${id}`].join(', '),
              ]),
            };
          }),
          ...dropped.map((e) => ({
            key: `drop ${e.id}`,
            off: true,
            line: { className: 'gone' },
            action: onKeep ? (
              <IconButton of="undo" label={`Keep ${e.id}`} tip="Keep it" onClick={() => onKeep(e)} />
            ) : (
              <></>
            ),
            cells: cut([nameOf(<Sign of="remove" />, e.id), `Dropped in ${branch}`, '', '', '', '']),
          })),
        ]}
      />
    </Scroll>
  );
}

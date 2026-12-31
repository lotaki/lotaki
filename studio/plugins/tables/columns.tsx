'use client';

import { num, Pop, Sign, Toggle } from '@lotaki/studio/ui';
import {
  columnFilteringFeature,
  columnResizingFeature,
  columnSizingFeature,
  columnVisibilityFeature,
  createFilteredRowModel,
  createSortedRowModel,
  globalFilteringFeature,
  rowSelectionFeature,
  rowSortingFeature,
  sortFn_alphanumeric,
  sortFn_basic,
  tableFeatures,
  type ColumnDef,
} from '@tanstack/react-table';
import { isNumber, keysOf, type Column, type Db, type Row, type Value } from './share';

const PICK_WIDTH = 48;
/** The column with the boxes you tick. */
export const PICK = 'pick';

export const features = tableFeatures({
  columnFilteringFeature,
  globalFilteringFeature,
  rowSortingFeature,
  columnVisibilityFeature,
  columnSizingFeature,
  columnResizingFeature,
  rowSelectionFeature,
  filteredRowModel: createFilteredRowModel(),
  sortedRowModel: createSortedRowModel(),
  sortFns: { alphanumeric: sortFn_alphanumeric, basic: sortFn_basic },
});
type GridColumn = ColumnDef<typeof features, Row, unknown>;

/** Choices sort in the order they have in the schema, and links by the name you see. */
const sortValue = (db: Db, table: string, field: Column, value: Value) => {
  if (field.kind === 'choice') return Object.keys(field.choices!).indexOf(String(value));
  return field.kind === 'link' ? db.shown(table, field, value) : value;
};

export const columnsOf = (db: Db, table: string): GridColumn[] => [
  {
    id: PICK,
    size: PICK_WIDTH,
    enableSorting: false,
    enableResizing: false,
    enableHiding: false,
  },
  ...db.gridFields(table).map(
    (field): GridColumn => ({
      id: field.id,
      // an empty cell always comes last, whichever way you sort
      accessorFn: (row) => row[field.id] ?? undefined,
      // room for the tags of a key, and for how the choices are split
      size: field.width + keysOf(db, table, field).length * 34 + (field.choices ? 34 : 0),
      minSize: 84,
      maxSize: 640,
      enableHiding: field.id !== 'key',
      enableSorting: !field.sealed,
      // the most linked rows first
      sortDescFirst: !!field.of,
      sortUndefined: 'last',
      sortFn: (a, b) => {
        const [x, y] = [a, b].map((r) => sortValue(db, table, field, r.original[field.id]));
        return typeof x === 'number' && typeof y === 'number'
          ? x - y
          : String(x).localeCompare(String(y), 'en', { numeric: true });
      },
    }),
  ),
];
/** The columns a grid starts without. */
export const hiddenAtFirst = (db: Db, table: string) =>
  Object.fromEntries(db.gridFields(table).filter((f) => f.hidden).map((f) => [f.id, false]));

/** The two ways to sort a column, first the one that goes up. */
const ORDERS = {
  words: ['Sort A to Z', 'Sort Z to A'],
  number: ['Smallest first', 'Largest first'],
  date: ['Oldest first', 'Newest first'],
};
/** A whole column in a few words. */
export function sumUp(db: Db, table: string, field: Column, rows: Row[]) {
  if (field.sealed) return 'Sealed. Your rules decide who reads it.';
  const values = rows.map((r) => r[field.id]).filter((v) => v !== null && v !== '');
  if (!values.length) return 'Nothing in it.';
  if (isNumber(field)) {
    const total = values.reduce<number>((sum, v) => sum + Number(v), 0);
    const say = (n: number) =>
      field.kind === 'money' ? db.shown(table, field, n) : num(Math.round(n * 10) / 10);
    return `${say(total)} in all, ${say(total / values.length)} on average`;
  }
  if (field.kind === 'date') {
    const days = values.map(String).toSorted();
    return `From ${db.dayName(days[0])} to ${db.dayName(days.at(-1)!)}`;
  }
  const empty = rows.length - values.length;
  return `${num(new Set(values).size)} different${empty ? `, ${num(empty)} empty` : ''}`;
}
/** What sorting by a column is called. */
export const ordersOf = (field: Column) =>
  ORDERS[isNumber(field) ? 'number' : field.kind === 'date' ? 'date' : 'words'];

const NAMES: Record<string, string | undefined> = {
  choice: 'Choice',
  money: 'Money',
  date: 'Date',
  link: 'Link',
  set: 'Set',
  count: 'Counter',
};
/** Which columns are shown. Sealed and outside ones say so. */
export function Columns({
  columns,
}: {
  columns: { field: Column; on: boolean; flip: () => void }[];
}) {
  const on = columns.filter((c) => c.on).length;
  return (
    <Pop label={`Columns, ${on} of ${columns.length} shown`} summary={<Sign of="columns" />}>
      {columns.map(({ field, on, flip }) => (
        <Toggle
          key={field.id}
          name={field.name}
          checked={on}
          onChange={flip}
          note={
            field.sealed
                  ? 'Personal, so it stays sealed'
                  : field.of
                    ? `Links here by ${field.of.field}, one to many`
                    : field.outside
                    ? 'Outsiders can write this'
                    : field.edit
                      ? 'You can change this'
                      : (NAMES[field.kind] ?? 'Text')
          }
        />
      ))}
    </Pop>
  );
}


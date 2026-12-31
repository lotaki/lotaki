'use client';

import {
  Divider,
  IconButton,
  Menu,
  names,
  useKeptSize,
  useRoom,
  useStudio,
  type MenuPart,
} from '@lotaki/studio/ui';
import type { Column, Db, Table } from '@lotaki/studio/plugins/tables/share';
import { useState, type CSSProperties, type ReactNode } from 'react';
import { NewColumn } from './column';
import { Columns } from './columns';
import { Facets, PLAN } from './facets';
import {
  columnsIn,
  editOn,
  editsOf,
  isKey,
  sameEdit,
  whyTaken,
  withoutColumn,
  type SchemaEdit,
  type SchemaView,
} from './share';

/** How high the part below is, and what the columns need over it. */
const LOW = { start: 300, range: [120, 640] as [number, number], rest: 160 };

/** One table: every column on top, and what else there is to know about it under a line you can move. */
export function TableSchema({
  table: shape,
  db,
  view,
  steps,
  adding,
  onAdded,
  onChange,
}: {
  table: Table;
  db: Db;
  view: SchemaView;
  /** What the changes would do. */
  steps: ReactNode;
  adding: boolean;
  onAdded: () => void;
  onChange: (own: SchemaEdit[]) => Promise<boolean>;
}) {
  const { id: table, name } = shape;
  const { edits, own, locked } = view;
  const { branch } = useStudio();
  const phone = useRoom() !== 'both';
  /** Whether you can change it here. */
  const open = !!branch && !locked;
  const [low, setLow] = useKeptSize('lotaki-studio-schema-height', LOW.start);
  /** The column you point at, in the grid or in the code. */
  const [at, setAt] = useState<string | null>(null);
  const [look, setLook] = useState(0);
  const [menu, setMenu] = useState<{ column: Column; at: { x: number; y: number } } | null>(null);
  const columns = columnsIn(shape);
  // somebody can take it out while you look at it
  const asked = columns.find((c) => c.id === menu?.column.id);
  const set = async (own: SchemaEdit[], stay?: boolean) => {
    if (!(await onChange(own))) return false;
    // what it would do comes first, unless you're going through the limits
    if (!stay) setLook(PLAN);
    return true;
  };
  const change = (edit: SchemaEdit) =>
    set(
      own.some((e) => sameEdit(e, edit)) ? own.filter((e) => !sameEdit(e, edit)) : [...own, edit],
      edit.kind === 'limit',
    );
  /** Everything else this branch does. */
  const without = (column: Column) => withoutColumn(own, table, column);
  const menuOf = (column: Column): MenuPart[] => {
    const { id, name, sealed } = column;
    if (editsOf(own, table, 'add').some((e) => e.field.id === id))
      return [
        {
          title: name,
          items: [{ of: 'remove', name: 'Take it out again', do: () => void set(without(column)) }],
        },
      ];
    const ticks = [
      { edit: { table, kind: 'unique', id }, name: 'Unique', has: !!editOn(edits, table, 'unique', column) },
      { edit: { table, kind: 'seal', id }, name: 'Personal', has: !!sealed },
    ] as const;
    return [
      {
        title: name,
        // what the branch started with stays
        items: ticks.flatMap(({ edit, name, has }) => {
          const mine = editOn(own, table, edit.kind, column);
          return mine || !has ? [{ name, on: !!mine, do: () => void change(mine ?? edit) }] : [];
        }),
      },
      {
        items: [
          {
            of: 'remove',
            name: 'Drop it',
            // nothing else you changed about the column counts after that
            do: () => void set([...without(column), { table, kind: 'drop', id }]),
          },
        ],
      },
    ];
  };

  return (
    <section
      className={names('sdt', !phone && 'two1')}
      aria-label={name}
      style={{ '--low': `${low}px` } as CSSProperties}
    >
      <div className="pne">
        {adding && open && (
          <NewColumn
            whyNot={(id) => whyTaken(shape, id)}
            onAdd={async (field) => {
              if (await change({ table, kind: 'add', field })) onAdded();
            }}
          />
        )}
        <Columns
          db={db}
          table={shape}
          view={view}
          at={at}
          onPoint={setAt}
          actionOf={
            open
              ? (column) =>
                  isKey(shape, column.id) ? undefined : (
                    <IconButton
                      of="more"
                      label={`Change ${column.id}`}
                      tip="Change it"
                      aria-haspopup="menu"
                      onClick={(e) => {
                        const { left, bottom } = e.currentTarget.getBoundingClientRect();
                        setMenu({ column, at: { x: left, y: bottom + 4 } });
                      }}
                    />
                  )
              : undefined
          }
          onKeep={open ? (e) => void change(e) : undefined}
        />
      </div>
      {!phone && (
        <Divider
          label="Height of the part below"
          across
          grows={-1}
          {...LOW}
          value={low}
          onChange={setLow}
        />
      )}
      <Facets
        db={db}
        table={shape}
        view={view}
        steps={steps}
        look={look}
        onLook={setLook}
        at={at}
        onPoint={setAt}
        onChange={open ? (e) => void change(e) : undefined}
      />
      {menu && asked && (
        <Menu
          label={`Change ${asked.name}`}
          at={menu.at}
          parts={menuOf(asked)}
          onClose={() => setMenu(null)}
        />
      )}
    </section>
  );
}

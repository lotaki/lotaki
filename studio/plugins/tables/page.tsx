'use client';

import {
  Answer,
  Divider,
  Editor,
  IconGo,
  names,
  plural,
  Title,
  useAct,
  useAsk,
  useGoTo,
  useHasPage,
  useKeptSize,
  useMotion,
  useRest,
  useRoom,
  useService,
  useStudio,
  useTabs,
} from '@lotaki/studio/ui';
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties } from 'react';
import { TablesContext } from './db';
import { TableFacts } from './facts';
import { EVERYTHING, type Group } from './filter';
import { Grid, type View } from './grid';
import { TableList } from './list';
import { readPins, writePins } from './pins';
import { RowView } from './row';
import { Db, KINDS, type Moment, type Relation, type Row, type Table, type Value } from './share';
import './tables.css';

/** The address goes on with the table and then the key of a row: /tables/#Acme/ticket/1042 */
export default function TablesPage() {
  const { tenant } = useStudio();
  const tables = useAsk('tables', (s) => s.list());
  return (
    <Answer of={tables}>
      {(all) =>
        all.length ? (
          <Tables tables={all} />
        ) : (
          <>
            <Title name="Tables." lead={`0 tables in ${tenant}.`} />
            <p className="emp">Nothing in {tenant} yet.</p>
          </>
        )
      }
    </Answer>
  );
}

/** The row next to the grid, and what the grid needs. */
const ROW = { start: 440, range: [340, 760] as [number, number], rest: 420 };

function Tables({ tables }: { tables: Table[] }) {
  const { tenant, branch } = useStudio();
  const phone = useRoom() !== 'both';
  const hasSchema = useHasPage('schema');
  const goTo = useGoTo();
  const [, row] = useRest();
  const { tabs, open, close } = useTabs({
    has: ([id]) => tables.some((t) => t.id === id),
    first: [tables[0].id],
    tabOf: ([id]) => [id],
  });
  const table = tables.find((t) => t.id === open);
  const [pinned, setPinned] = useState(() => readPins(tenant, tables));
  /** Where the grid puts how many rows it has and what you filter by. */
  const [foot, setFoot] = useState<HTMLElement | null>(null);
  const changed = `Changed in ${branch}`;
  const many = plural(tables.length, 'table');
  return (
    <Editor
      name="Tables"
      lead={branch ? `${many}, as they are in ${branch}.` : `${many} in ${tenant}.`}
      back="Every table"
      list={
        <TableList
          table={open}
          tables={tables}
          pinned={pinned}
          onPin={(pins) => {
            setPinned(pins);
            writePins(tenant, pins);
          }}
          onPick={(id) => goTo('tables', [id])}
        />
      }
      hidesList={!!row}
      tabs={tabs.map((rest) => {
        const { name, kind, changed: isChanged } = tables.find((t) => t.id === rest[0])!;
        return { rest, name, of: KINDS[kind].of, mark: isChanged ? changed : undefined };
      })}
      open={open}
      onClose={close}
      isChanged
      state={table?.changed ? changed : undefined}
      actions={
        table &&
        hasSchema && (
          <IconGo of="schema" label="See the schema" className="btn" page="schema" rest={[table.id]} />
        )
      }
      foot={<div className="gf" ref={setFoot} />}
      keys={[
        { name: 'Enter', does: 'On a cell: open its row' },
        { name: 'F2', does: 'On a cell: change it. It saves when you leave it' },
        { name: 'Space', does: 'On a cell: pick its row' },
      ]}
    >
      {table ? (
        <Contents table={table} foot={foot} phone={phone} />
      ) : (
        <p className="emp">
          {open ? `There's no table called ${open} here.` : 'Open one from the list.'}
        </p>
      )}
    </Editor>
  );
}

/** A table at one moment. The last one stays on screen while another day is on its way. */
function useMoment(table: string, day: string | null) {
  const asked = useAsk('tables', (s) => s.read(table, day ?? undefined), [table, day ?? '']);
  const [last, setLast] = useState<{ table: string; moment: Moment }>();
  if (asked.state === 'ready' && last?.moment !== asked.value)
    setLast({ table, moment: asked.value });
  if (asked.state === 'waiting' && last?.table === table)
    return { state: 'ready', value: last.moment } as const;
  return asked;
}

/** The grid, and next to it the row you opened. On a small screen the row takes the grid's place. */
function Contents({
  table: { id: table },
  foot,
  phone,
}: {
  table: Table;
  foot: HTMLElement | null;
  phone: boolean;
}) {
  /** Looking back at a day, in every table. */
  const [day, setDay] = useState<string | null>(null);
  const moment = useMoment(table, day);
  const [filters, setFilters] = useState<Record<string, Group>>({});
  const filterBy = (id: string, filter: Group) => setFilters((all) => ({ ...all, [id]: filter }));
  /** How you left each grid, for when you come back to its tab. */
  const views = useRef<Record<string, View>>({});
  // it starts by itself, unless you asked for less movement
  const [live, setLive] = useState(useMotion());
  const { branch } = useStudio();
  const [, open] = useRest();
  const goTo = useGoTo();
  const act = useAct();
  const service = useService('tables');
  const [width, setWidth] = useKeptSize('lotaki-studio-row-width', ROW.start);
  const [holds, setHolds] = useState(0);
  const hold = useCallback((by: 1 | -1) => setHolds((n) => n + by), []);
  const now = moment.state === 'ready' ? moment.value : undefined;
  const context = useMemo(() => now && { db: new Db(now), hold }, [now, hold]);

  // a branch keeps what it started with, so only main changes by itself
  const watches = live && !day && !branch && !holds;
  const watch = useRef(service.watch);
  useEffect(() => (watches ? watch.current(table) : undefined), [watches, table]);

  const openLinked = (of: Relation, key: string) => {
    // what you searched for there could hide them
    delete views.current[of.from];
    filterBy(of.from, { ...EVERYTHING, rules: [{ id: 1, path: of.field, op: 'is', values: [key] }] });
    goTo('tables', [of.from]);
  };
  const edit = (row: Row, field: string, to: Value) => {
    const { db } = context!;
    const column = db.fieldOf(table, field);
    act(
      () => service.write({ table, key: row.key, field, from: row[field] ?? null, to }),
      `${column.name} of ${row.key} is now ${db.shown(table, column, to) || 'empty'}.`,
    );
  };

  const [order, setOrder] = useState<string[]>([]);
  const box = useRef<HTMLDivElement>(null);
  /** You came with the keyboard, so the focus goes to the row. */
  const enter = useRef(false);
  const focusRow = () =>
    box.current!.querySelector<HTMLElement>('.rv')!.focus({ preventScroll: true });
  const drawn = !!context;
  useLayoutEffect(() => {
    if (!open || !drawn) return;
    // a grid that's hidden can't keep the focus
    const hidden = getComputedStyle(box.current!.querySelector('.grd')!).visibility === 'hidden';
    const inside = box.current!.querySelector('.rv')!.contains(document.activeElement);
    if (enter.current || (hidden && !inside)) focusRow();
    enter.current = false;
  }, [open, drawn]);
  const index = order.indexOf(open);

  return (
    <div className="tbs">
      <div
        className={names('tbw', !!open && 'two2')}
        style={{ '--row-width': `${width}px` } as CSSProperties}
        ref={box}
      >
        <Answer of={moment}>
          {() => (
            <TablesContext value={context!}>
              <Grid
                key={table}
                table={table}
                filter={filters[table] ?? EVERYTHING}
                onFilter={(filter) => filterBy(table, filter)}
                views={views}
                day={day}
                onDay={setDay}
                live={live}
                onLive={setLive}
                onLinked={openLinked}
                open={open}
                onOrder={setOrder}
                onOpen={(to, withFocus) => {
                  enter.current = withFocus;
                  // moving from row to row is one step back, however many you looked at
                  goTo('tables', [table, to], { replace: !!open });
                  if (to === open && withFocus) focusRow();
                }}
                onEdit={edit}
                foot={foot}
              >
                <TableFacts key={`facts ${table}`} table={table} onOpen={(to) => goTo('tables', [to])} />
              </Grid>
              {open && (
                <>
                  {!phone && (
                    <Divider label="Width of the row" {...ROW} grows={-1} value={width} onChange={setWidth} />
                  )}
                  <RowView
                    table={table}
                    open={open}
                    day={day}
                    onLinked={openLinked}
                    place={[index, order.length]}
                    onStep={(by) => goTo('tables', [table, order[index + by]], { replace: true })}
                    onClose={() => goTo('tables', [table])}
                    onNow={() => setDay(null)}
                    onEdit={edit}
                  />
                </>
              )}
            </TablesContext>
          )}
        </Answer>
      </div>
    </div>
  );
}

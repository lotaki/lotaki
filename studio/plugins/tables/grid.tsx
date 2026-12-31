'use client';

import {
  Find,
  flip,
  Go,
  IconButton,
  Live,
  Menu,
  names,
  num,
  plural,
  Pop,
  Scroll,
  Sign,
  Slider,
  useGoTo,
  useStudio,
  type MenuPart,
  useSize,
} from '@lotaki/studio/ui';
import { useTable, type TableState } from '@tanstack/react-table';
import { useVirtualizer } from '@tanstack/react-virtual';
import { createPortal } from 'react-dom';
import {
  Fragment,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type KeyboardEvent,
  type ReactNode,
  type RefObject,
} from 'react';
import { Columns, columnsOf, features, hiddenAtFirst, ordersOf, PICK, sumUp } from './columns';
import { useDb, useHold } from './db';
import { Related, relatedHeight } from './facts';
import {
  countRules,
  describe,
  EVERYTHING,
  isGroup,
  joined,
  lastId,
  matcher,
  newRule,
  rulesFor,
  whole,
  without,
  withRule,
  type Group,
  type Rule,
} from './filter';
import { FilterPanel } from './filter-panel';
import { lastWrite, useFresh } from './fresh';
import {
  fieldIcon,
  isNumber,
  KINDS,
  MERGES,
  type Column,
  type Db,
  type Relation,
  type Row,
  type Value as Kept,
} from './share';
import { Editor, KeyTags, Value } from './value';

const ROW_HEIGHT = 45;
const many = (rows: number) => `${num(rows)} ${rows === 1 ? 'row' : 'rows'}`;
const HEAD_HEIGHT = 45;
/** How far back you can go here. Lotaki goes as far as the log is kept. */
const DAYS = 30;
type Place = { row: number; column: number };
type Target = { at: { x: number; y: number }; column: string; row?: string };
/** What you did with a grid besides its filter, and how far down you were. */
export type View = { state: ReturnType<typeof stateOf>; top: number };
type Props = {
  table: string;
  filter: Group;
  onFilter: (filter: Group) => void;
  /** How you left the grid of each table. */
  views: RefObject<Record<string, View>>;
  /** The day you look back to, or null for now. */
  day: string | null;
  onDay: (day: string | null) => void;
  /** Whether you see writes as they happen. */
  live: boolean;
  onLive: (live: boolean) => void;
  /** Opens the other table with the rows that link to this one. */
  onLinked: (of: Relation, key: string) => void;
  /** The row whose details are open. */
  open?: string;
  /** `enter` is when the focus should go along. */
  onOpen: (key: string, enter: boolean) => void;
  /** The rows you see, in the order you see them. */
  onOrder: (keys: string[]) => void;
  onEdit: (row: Row, field: string, to: Kept) => void;
  /** Comes first in the bar on top. */
  children?: ReactNode;
  /** The line at the bottom of the page, once it's there. */
  foot: HTMLElement | null;
};

/** What there is to keep of a grid you leave. The rest is only for while you drag. */
const stateOf = ({ sorting, columnVisibility, columnSizing, globalFilter, rowSelection }: TableState<typeof features>) => ({
  sorting,
  columnVisibility,
  columnSizing,
  globalFilter,
  rowSelection,
});

/** What a filter's part says, on the line under the grid. */
const partName = (db: Db, table: string, r: Rule | Group) =>
  isGroup(r)
    ? `${plural(countRules(r), 'condition')}, ${r.any ? 'any' : 'all'} of them`
    : describe(db, table, r);

/**
 * A grid over one table. TanStack Table works out which rows and columns to show, and TanStack Virtual
 * only draws the rows that are in view. The keyboard works like in a spreadsheet: one cell has the focus
 * and the arrows move it.
 */
export function Grid({
  table: id,
  filter,
  onFilter,
  views,
  day,
  onDay,
  live,
  onLive,
  onLinked,
  open,
  onOpen,
  onOrder,
  onEdit,
  children,
  foot,
}: Props) {
  const db = useDb();
  const { lsn, differs } = db.now;
  const { say } = useStudio();
  const goTo = useGoTo();
  const { name, kind } = db.tableOf(id);
  /** The last days, with today first. */
  const days = Array.from({ length: DAYS + 1 }, (_, n) => db.dayBack(n));
  const box = useRef<HTMLDivElement>(null);
  const [at, setAt] = useState<Place>({ row: 0, column: 1 });
  const [editing, setEditing] = useState<{ key: string; field: string } | null>(null);
  /** The cell moved with the keyboard, so the focus has to follow once it's drawn. */
  const follow = useRef(false);
  const [panel, setPanel] = useState(false);
  /** The rows that link to one row, unfolded under it. */
  const [unfolded, setUnfolded] = useState<{ key: string; of: Relation } | null>(null);

  const all = useMemo(() => {
    const counts = Object.entries(db.countLinks(id));
    return db.rowsOf(id).map(
      (r): Row => ({ ...r, ...Object.fromEntries(counts.map(([of, n]) => [of, n.get(r.key) ?? 0])) }),
    );
  }, [id, db]);
  /** Everything you filter by, as one group. */
  const conditions = useMemo(() => whole(db, id, joined(filter)), [db, id, filter]);
  const data = useMemo(
    () => all.filter(matcher(db, id, conditions)),
    [db, id, all, conditions],
  );

  const [left] = useState(() => views.current[id]);
  // another branch can have other columns, and then the grid starts anew
  const [own] = useState(() => columnsOf(db, id));
  const table = useTable({
    features,
    data,
    columns: own,
    getRowId: (row) => row.key,
    initialState: left?.state ?? { columnVisibility: hiddenAtFirst(db, id) },
    columnResizeMode: 'onChange',
    getColumnCanGlobalFilter: (column) => column.id !== PICK && !!!db.fieldOf(id, column.id).sealed,
    globalFilterFn: (row, column, words: string) =>
      db.shown(id, db.fieldOf(id, column), row.original[column]).toLowerCase().includes(words),
  });
  const { rows } = table.getRowModel();
  const columns = table.getVisibleLeafColumns();
  const picked = Object.keys(table.state.rowSelection).length;
  const words = String(table.state.globalFilter ?? '');
  const filters = countRules(conditions);
  const fresh = useFresh(db, id);
  const related = unfolded && rows.find((r) => r.id === unfolded.key);
  const under = related ? relatedHeight(Number(related.original[unfolded!.of.id])) : 0;

  const virtual = useVirtualizer({
    count: rows.length,
    getScrollElement: () => box.current,
    estimateSize: (i) => ROW_HEIGHT + (rows[i].id === unfolded?.key ? under : 0),
    getItemKey: (i) => rows[i].id,
    overscan: 8,
    // the names of the columns lie on top of the rows
    scrollMargin: HEAD_HEIGHT,
    scrollPaddingStart: HEAD_HEIGHT,
    useFlushSync: false,
    initialOffset: left?.top,
  });
  // the heights are remembered by row, and one of them just changed
  useLayoutEffect(() => virtual.measure(), [virtual, unfolded, under]);
  const state = useRef(table.state);
  useLayoutEffect(() => {
    state.current = table.state;
  });
  useLayoutEffect(() => {
    const scroller = box.current!;
    const all = views.current;
    if (left) scroller.scrollTop = left.top;
    return () => {
      all[id] = { state: stateOf(state.current), top: scroller.scrollTop };
    };
  }, [id, left, views]);
  const drawn = virtual.getVirtualItems();
  const before = (drawn[0]?.start ?? HEAD_HEIGHT) - HEAD_HEIGHT;
  const after = virtual.getTotalSize() - ((drawn.at(-1)?.end ?? HEAD_HEIGHT) - HEAD_HEIGHT);
  const width = columns.reduce((sum, c) => sum + c.getSize(), 0);

  // the cell with the focus may have been filtered or scrolled away, and Tab has to land somewhere
  const row = Math.min(at.row, rows.length - 1);
  const column = Math.min(at.column, columns.length - 1);
  const stop = drawn.some((d) => d.index === row) ? row : drawn[0]?.index;

  useLayoutEffect(() => {
    if (!follow.current) return;
    const cell = box.current!.querySelector<HTMLElement>(`[data-at="${row} ${column}"]`);
    if (!cell) return;
    follow.current = false;
    cell.focus({ preventScroll: true });
    cell.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  });
  const move = (to: Place) => {
    const next = {
      row: Math.max(0, Math.min(rows.length - 1, to.row)),
      column: Math.max(0, Math.min(columns.length - 1, to.column)),
    };
    follow.current = true;
    setAt(next);
    virtual.scrollToIndex(next.row);
  };
  useEffect(() => onOrder(rows.map((r) => r.id)), [rows, onOrder]);
  // a new row moves the others down. What you're looking at stays where it is, unless you're at the top
  const last = useRef({ lsn, keys: [] as string[] });
  useLayoutEffect(() => {
    const before = last.current;
    last.current = { lsn, keys: rows.map((r) => r.id) };
    if (before.lsn === lsn) return;
    const moved = (index: number) => {
      const now = rows.findIndex((r) => r.id === before.keys[index]);
      return now < 0 ? 0 : now - index;
    };
    if (moved(at.row)) setAt({ ...at, row: at.row + moved(at.row) });
    const { scrollTop } = box.current!;
    const top = Math.floor(scrollTop / ROW_HEIGHT);
    if (scrollTop > ROW_HEIGHT / 2 && moved(top)) box.current!.scrollTop += moved(top) * ROW_HEIGHT;
  }, [rows, lsn, at]);
  // the row you open comes into view, and closing it takes you back to it
  const lastOpen = useRef<string | undefined>(undefined);
  useLayoutEffect(() => {
    const closed = open ? undefined : lastOpen.current;
    lastOpen.current = open;
    const index = rows.findIndex((r) => r.id === (open ?? closed));
    if (index < 0) return;
    if (closed) move({ row: index, column });
    else {
      setAt({ row: index, column });
      virtual.scrollToIndex(index);
    }
    // only when another row opens, so sorting and filtering leave the scroll position alone
  }, [open]);
  /**
   * Opening a row moves the grid, and then the second click of a double one would land on another cell. So a
   * cell you can change waits for that click first.
   */
  const opening = useRef<ReturnType<typeof setTimeout>>(undefined);
  useEffect(() => () => clearTimeout(opening.current), []);
  const click = (row: Row, field: Column, clicks: number) => {
    clearTimeout(opening.current);
    if (field.of) return unfold(row, field.of);
    if (clicks > 1) return;
    if (field.edit && !day) opening.current = setTimeout(() => onOpen(row.key, false), 300);
    else onOpen(row.key, false);
  };
  const startEdit = (row: Row, field: string) => {
    if (day || !db.fieldOf(id, field)?.edit) return;
    setEditing({ key: row.key, field });
  };
  const stopEdit = () => {
    setEditing(null);
    follow.current = true;
  };

  const unfold = (row: Row, of: Relation) => {
    if (unfolded?.key === row.key && unfolded.of === of) setUnfolded(null);
    else if (row[of.id]) setUnfolded({ key: row.key, of });
  };
  /** What Enter does depends on the cell: it unfolds linked rows, and opens the row everywhere else. */
  const enter = (row: Row, column: string, jump: boolean) => {
    const field = db.fieldOf(id, column);
    if (field?.of) unfold(row, field.of);
    else if (jump && field?.to && row[column]) goTo('tables', [field.to, String(row[column])]);
    else onOpen(row.key, true);
  };
  const onKey = (e: KeyboardEvent) => {
    if (e.key === 'ContextMenu' || (e.key === 'F10' && e.shiftKey)) return openUnder(e);
    if (!(e.target as HTMLElement).dataset.at || e.altKey) return;
    const page = Math.max(1, Math.floor((box.current!.clientHeight - ROW_HEIGHT) / ROW_HEIGHT) - 1);
    const jump = e.ctrlKey || e.metaKey;
    const current = rows[row];
    const steps: Record<string, () => void> = {
      ArrowUp: () => move({ row: jump ? 0 : row - 1, column }),
      ArrowDown: () => move({ row: jump ? rows.length : row + 1, column }),
      ArrowLeft: () => move({ row, column: jump ? 0 : column - 1 }),
      ArrowRight: () => move({ row, column: jump ? columns.length : column + 1 }),
      Home: () => move({ row: jump ? 0 : row, column: 0 }),
      End: () => move({ row: jump ? rows.length : row, column: columns.length }),
      PageUp: () => move({ row: row - page, column }),
      PageDown: () => move({ row: row + page, column }),
      Enter: () => enter(current.original, columns[column].id, jump),
      F2: () => startEdit(current.original, columns[column].id),
      ' ': () => current.toggleSelected(),
    };
    const step = steps[e.key];
    if (!step) return;
    e.preventDefault();
    step();
  };

  /** Rows as JSON, without what's sealed. */
  const asJson = (some: Row[]) => {
    const own = db.fieldsOf(id).filter((f) => !f.sealed);
    return some.map((r) =>
      Object.fromEntries(own.map((f) => [f.id === 'key' ? 'id' : f.id, r[f.id]])),
    );
  };
  const write = async (text: string, what: string) => {
    try {
      await navigator.clipboard.writeText(text);
      say(`Copied ${what}.`);
      return true;
    } catch {
      say("Your browser didn't allow copying.", 'error');
      return false;
    }
  };
  const copyPicked = async () => {
    const chosen = asJson(all.filter((r) => table.state.rowSelection[r.key]));
    const what = `${plural(chosen.length, 'row')} as JSON`;
    if (await write(JSON.stringify(chosen, null, 2), what)) setCopied(true);
  };
  const [copied, setCopied] = useState(false);
  useEffect(() => {
    if (!copied) return;
    const timer = setTimeout(() => setCopied(false), 1800);
    return () => clearTimeout(timer);
  }, [copied]);

  const clear = () => {
    table.setGlobalFilter('');
    onFilter(EVERYTHING);
  };
  /** For each column with choices, how many rows have each one, among the rows that match everything else. */
  const choices = useMemo(() => {
    const readable = db.gridFields(id).filter((f) => !f.sealed);
    const found = (row: Row) =>
      readable.some((f) => db.shown(id, f, row[f.id]).toLowerCase().includes(words));
    return db.fieldsOf(id)
      .filter((f) => f.choices)
      .map((field) => {
        const rest = { ...filter, picks: { ...filter.picks, [field.id]: [] } };
        const matches = matcher(db, id, joined(rest));
        const counts = new Map<string, number>();
        for (const row of all) {
          if (!matches(row) || !found(row)) continue;
          const choice = String(row[field.id]);
          counts.set(choice, (counts.get(choice) ?? 0) + 1);
        }
        return { field, counts };
      });
  }, [db, id, all, filter, words]);
  const tick = (column: string, choice: string) =>
    onFilter({
      ...filter,
      picks: { ...filter.picks, [column]: flip(filter.picks?.[column] ?? [], choice) },
    });
  /** The parts of the filter you can take off again, on the line under the grid. */
  const parts =
    conditions.any && conditions.rules.length > 1 ? [conditions] : conditions.rules;
  /** The condition that gets the focus when the filter opens. */
  const [start, setStart] = useState<number | null>(null);
  const section = useRef<HTMLElement>(null);

  /** What the menu is about: a column, and one row of it unless you're at its name. */
  const [menu, setMenu] = useState<Target | null>(null);
  const cameFrom = useRef<HTMLElement | null>(null);
  const openMenu = (e: { target: EventTarget; preventDefault: () => void }, x: number, y: number) => {
    const target = e.target as HTMLElement;
    const cell = target.closest<HTMLElement>('[data-at], th[data-column]');
    // the browser's own menu has the spelling and pasting that a field needs
    if (!cell || target.closest('.ed')) return;
    e.preventDefault();
    const [r, c] = (cell.dataset.at ?? '').split(' ').map(Number);
    cameFrom.current = cell.dataset.at ? cell : cell.querySelector('button');
    setMenu({
      at: { x, y },
      column: cell.dataset.column ?? columns[c].id,
      row: cell.dataset.at ? rows[r].id : undefined,
    });
  };
  /** Under a cell or a button, for when there's no mouse to open it at. */
  const openUnder = (e: { target: EventTarget; preventDefault: () => void }) => {
    const { left, bottom } = (e.target as HTMLElement).getBoundingClientRect();
    openMenu(e, left, bottom + 4);
  };
  useHold(!!menu);
  const closeMenu = (back: boolean) => {
    setMenu(null);
    if (back) cameFrom.current?.focus({ preventScroll: true });
  };
  const columnMenu = (column: string): MenuPart[] => {
    const field = db.fieldOf(id, column);
    const own = table.getColumn(column)!;
    const sorted = own.getIsSorted();
    const split = choices.find((c) => c.field === field);
    const [up, down] = ordersOf(field);
    const sealed = field.sealed;
    return [
      split
        ? {
            title: field.name,
            items: Object.entries(field.choices!).map(([choice, color]) => ({
              name: choice,
              color,
              count: split.counts.get(choice) ?? 0,
              on: !!filter.picks?.[column]?.includes(choice),
              do: () => tick(column, choice),
            })),
          }
        : { title: field.name, note: sumUp(db, id, field, rows.map((r) => r.original)), items: [] },
      {
        items: sealed
          ? []
          : [
              { of: 'up', name: up, do: () => own.toggleSorting(false) },
              { of: 'down', name: down, do: () => own.toggleSorting(true) },
              ...(sorted
                ? [{ of: 'close' as const, name: "Don't sort", do: () => own.clearSorting() }]
                : []),
            ],
      },
      {
        items: [
          ...(sealed || (column === 'key' && db.tableOf(id).keys)
            ? []
            : [
                {
                  of: 'filter' as const,
                  name: `Add a condition on ${field.name}`,
                  do: () => {
                    const rule = newRule(db, id, lastId(filter) + 1, column);
                    setStart(rule.id);
                    onFilter({ ...filter, rules: [...filter.rules, rule] });
                    section.current!.querySelector<HTMLDetailsElement>('.ftp')!.open = true;
                  },
                },
              ]),
          ...(own.getCanHide()
            ? [
                {
                  of: 'columns' as const,
                  name: 'Hide this column',
                  do: () => {
                    own.toggleVisibility(false);
                    // its name had the focus
                    follow.current = true;
                  },
                },
              ]
            : [
                {
                  of: 'copy' as const,
                  name: 'Copy every one you see',
                  do: () =>
                    void write(rows.map((r) => r.id).join('\n'), plural(rows.length, 'key')),
                },
              ]),
        ],
      },
    ];
  };
  const cellMenu = (key: string, column: string): MenuPart[] => {
    // the tenant and the branch, the way they are in the address
    const [scope] = location.hash.split('/');
    const r = rows.find((r) => r.id === key)!;
    const row = r.original;
    const field = column === PICK ? undefined : db.fieldOf(id, column);
    const value = field ? row[column] : null;
    const words = field ? db.shown(id, field, value) : '';
    const { of, to } = field ?? {};
    const rules = field ? rulesFor(db, id, column, value) : [];
    return [
      {
        title: `${db.tableOf(id).one} ${db.keyName(id, key)}`,
        items: [
          { of: 'readable', name: 'Open it', keys: of ? undefined : 'Enter', do: () => onOpen(key, true) },
          ...(to && value
            ? [
                {
                  of: 'link' as const,
                  name: `Go to ${words}`,
                  keys: 'Ctrl Enter',
                  do: () => goTo('tables', [to, String(value)]),
                },
              ]
            : []),
          ...(of && value
            ? [
                {
                  of: 'rows' as const,
                  name: unfolded?.key === key && unfolded.of === of ? 'Fold them up' : 'Unfold them here',
                  keys: 'Enter',
                  do: () => unfold(row, of),
                },
                {
                  of: 'tables' as const,
                  name: `Open them in ${db.tableOf(of.from).name}`,
                  do: () => onLinked(of, key),
                },
              ]
            : []),
          ...(field?.edit && !day
            ? [
                {
                  of: 'change' as const,
                  name: `Change ${field.name}`,
                  keys: 'F2',
                  do: () => startEdit(row, column),
                },
              ]
            : []),
        ],
      },
      {
        title: 'Only rows where',
        items: rules.map((rule) => ({
          of: 'filter',
          name: describe(db, id, { ...rule, id: 0 }),
          do: () =>
            onFilter(
              rule.op === 'in'
                ? { ...filter, picks: { ...filter.picks, [column]: rule.values } }
                : withRule(filter, rule),
            ),
        })),
      },
      {
        items: [
          ...(field && value !== null && value !== '' && !field.sealed
            ? [{ of: 'copy' as const, name: 'Copy the cell', do: () => void write(words, words) }]
            : []),
          {
            of: 'schema',
            name: 'Copy the row as JSON',
            do: () => void write(JSON.stringify(asJson([row])[0], null, 2), '1 row as JSON'),
          },
          {
            of: 'link',
            name: 'Copy a link to it',
            do: () =>
              void write(
                `${location.origin}${location.pathname}${[scope, id, key].join('/')}`,
                'a link to the row',
              ),
          },
          {
            of: 'yes',
            name: r.getIsSelected() ? "Don't pick it" : 'Pick it',
            keys: 'Space',
            do: () => r.toggleSelected(),
          },
        ],
      },
    ];
  };
  const sorted = table.state.sorting[0];
  const news = lastWrite(db, id);
  const phone = useSize() === 'phone';

  // over the grid, or on a phone under it, where your thumb is
  const tools = (
    <>
      <Pop
        className={day ? 'pst old' : 'pst'}
        label={day ? `As it was on ${db.dayName(day)}` : 'Look back in time'}
        summary={<Sign of="past" />}
      >
        <h3>{day ? `As it was on ${db.dayName(day)}` : 'As it is now'}</h3>
        <Slider
          id="days-back"
          label="Days back"
          range={[0, DAYS, 1]}
          value={day ? days.indexOf(day) : 0}
          format={(n) => (n ? plural(n, 'day') : 'Now')}
          onChange={(n) => onDay(n ? days[n] : null)}
        />
        <p>
          The rows, the numbers of linked rows and your filter are all from the same moment. You
          can&apos;t change what&apos;s past.
        </p>
      </Pop>
      <Live
        on={live && !day}
        disabled={!!day}
        tip={live ? 'Stop showing writes as they happen' : 'Show writes as they happen'}
        onChange={() => onLive(!live)}
      />
      <Columns
        columns={table
          .getAllLeafColumns()
          .filter((c) => c.getCanHide())
          .map((c) => ({
            field: db.fieldOf(id, c.id),
            on: c.getIsVisible(),
            flip: () => c.toggleVisibility(),
          }))}
      />
    </>
  );

  return (
    <section className="grd" aria-label={name} ref={section}>
      <div className="gt">
        {children}
        <Find
          low
          id="row-filter"
          label="Search rows"
          placeholder={`Search ${name.toLowerCase()}`}
          words={words}
          onWords={(typed) => table.setGlobalFilter(typed.toLowerCase())}
        />
        <Pop
          className="ftp"
          label={filters ? `Filter, ${plural(filters, 'condition')}` : 'Filter'}
          tip="Filter by any column"
          onToggle={(on) => {
            setPanel(on);
            if (!on) setStart(null);
          }}
          summary={
            <>
              <Sign of="filter" />
              {filters > 0 && <small>{filters}</small>}
            </>
          }
        >
          {panel && (
            <FilterPanel
              table={id}
              filter={filter}
              onChange={onFilter}
              choices={choices.map((c) => ({ ...c, flip: (choice) => tick(c.field.id, choice) }))}
              start={start}
              sort={sorted && !db.fieldOf(id, sorted.id).of ? sorted : undefined}
              extra={[
                ...(day ? ['reading an earlier moment'] : []),
                ...(words ? ['what you typed in the search field'] : []),
              ]}
            />
          )}
        </Pop>
        {!phone && tools}
      </div>
      <Scroll
        className="gb"
        style={{ '--key': `${table.getColumn('key')!.getSize()}px` } as CSSProperties}
        ref={box}
      >
        <table
          role="grid"
          aria-label={name}
          aria-rowcount={rows.length + 1}
          aria-colcount={columns.length}
          aria-multiselectable="true"
          style={{ minWidth: width }}
          onKeyDown={onKey}
          onContextMenu={(e) => openMenu(e, e.clientX, e.clientY)}
        >
          <colgroup>
            {columns.map((c) => (
              <col key={c.id} style={{ width: c.getSize() }} />
            ))}
            <col />
          </colgroup>
          <thead>
            <tr aria-rowindex={1}>
              {table.getHeaderGroups()[0].headers.map((h) => {
                if (h.column.id === PICK)
                  return (
                    <th key={h.id} className="tcb" scope="col">
                      <label>
                        <input
                          type="checkbox"
                          aria-label="Pick every row"
                          checked={rows.length > 0 && table.getIsAllRowsSelected()}
                          ref={(box) => {
                            if (box) box.indeterminate = table.getIsSomeRowsSelected();
                          }}
                          onChange={table.getToggleAllRowsSelectedHandler()}
                        />
                      </label>
                    </th>
                  );
                const field = db.fieldOf(id, h.column.id);
                const sorted = h.column.getIsSorted();
                const split = choices.find((c) => c.field === field);
                const ticked = filter.picks?.[field.id] ?? [];
                const head = (
                  <>
                    <Sign of={fieldIcon(field)} />
                    <span>{field.name}</span>
                    {field.merge && (
                      <span className="mgs" data-tip={MERGES[field.merge]}>
                        <Sign of="merge" />
                        <span className="sr">, merges. {MERGES[field.merge]}</span>
                      </span>
                    )}
                    <KeyTags table={id} column={field} />
                  </>
                );
                return (
                  <th
                    key={h.id}
                    scope="col"
                    data-column={field.id}
                    className={h.column.id === 'key' ? 'ky' : isNumber(field) ? 'amt' : undefined}
                    aria-sort={
                      sorted ? (sorted === 'asc' ? 'ascending' : 'descending') : undefined
                    }
                    // what's selected doesn't come along when you pull the edge
                    onDragStart={(e) => e.preventDefault()}
                  >
                    {h.column.getCanSort() ? (
                      <button type="button" onClick={h.column.getToggleSortingHandler()}>
                        {head}
                        {sorted && <Sign of={sorted === 'asc' ? 'up' : 'down'} />}
                      </button>
                    ) : (
                      <div>{head}</div>
                    )}
                    {split && (
                      <button
                        type="button"
                        className="shr"
                        aria-haspopup="menu"
                        aria-label={`Filter by ${field.name}`}
                        data-tip={`Filter by ${field.name}`}
                        onClick={openUnder}
                      >
                        {Object.entries(field.choices!).map(([choice, color]) => (
                          <i
                            key={choice}
                            className={ticked.length && !ticked.includes(choice) ? 'off' : undefined}
                            style={{ background: color, flexGrow: split.counts.get(choice) ?? 0 }}
                          />
                        ))}
                      </button>
                    )}
                    <i
                      className={h.column.getIsResizing() ? 'rz on' : 'rz'}
                      aria-hidden="true"
                      onMouseDown={h.getResizeHandler()}
                      onTouchStart={h.getResizeHandler()}
                      onDoubleClick={() => h.column.resetSize()}
                    />
                  </th>
                );
              })}
              <td aria-hidden="true" />
            </tr>
          </thead>
          <tbody>
            {before > 0 && (
              <tr className="sp" aria-hidden="true" style={{ height: before }}>
                <td colSpan={columns.length + 1} />
              </tr>
            )}
            {drawn.map(({ index }) => {
              const r = rows[index];
              const isNew = fresh.has(`${r.id} key`);
              return (
                <Fragment key={r.id}>
                  <tr
                    aria-rowindex={index + 2}
                    aria-selected={r.getIsSelected()}
                    className={names(r.id === open && 'on', isNew && 'nwr')}
                  >
                    {r.getVisibleCells().map((cell, i) => {
                      const place = {
                        'data-at': `${index} ${i}`,
                        tabIndex: index === stop && i === column ? 0 : -1,
                        onFocus: () => setAt({ row: index, column: i }),
                      };
                      if (cell.column.id === PICK)
                        return (
                          <td key={cell.id} className="tcb" {...place}>
                            <label>
                              <input
                                type="checkbox"
                                tabIndex={-1}
                                aria-label={`Pick ${r.id}`}
                                checked={r.getIsSelected()}
                                onChange={r.getToggleSelectedHandler()}
                              />
                            </label>
                          </td>
                        );
                      const field = db.fieldOf(id, cell.column.id);
                      const value = r.original[field.id];
                      const edits = editing?.key === r.id && editing.field === field.id;
                      // a new row has the name next to its key, where there's more room
                      const by = fresh.get(`${r.id} ${isNew && i === 2 ? 'key' : field.id}`);
                      const spot = `${id} ${r.id} ${field.id}`;
                      const isChanged = spot in differs;
                      const isKey = field.id === 'key';
                      const isOut = unfolded?.key === r.id && unfolded.of === field.of;
                      return (
                        <td
                          key={cell.id}
                          {...place}
                          className={
                            [
                              field.id === 'key' && 'ky',
                              isNumber(field) && 'amt',
                              by && 'fsh',
                              isChanged && 'dif',
                              edits && 'ing',
                              menu?.row === r.id && menu.column === field.id && 'mnc',
                            ]
                              .filter(Boolean)
                              .join(' ') || undefined
                          }
                          title={
                            field.edit && !edits && !day && !isChanged
                              ? 'Double-click to change it, or press F2'
                              : undefined
                          }
                          data-tip={isChanged ? `Was ${db.shown(id, field, differs[spot])}` : undefined}
                          aria-expanded={field.of && value ? isOut : undefined}
                          onClick={(e) => {
                            if (!edits) click(r.original, field, e.detail);
                          }}
                          onDoubleClick={() => startEdit(r.original, field.id)}
                        >
                          {edits ? (
                            <Editor
                              column={field}
                              value={value}
                              label={`${field.name} of ${r.id}`}
                              onCancel={stopEdit}
                              onSave={(to) => {
                                stopEdit();
                                onEdit(r.original, field.id, to);
                              }}
                            />
                          ) : (
                            <>
                              {field.of ? (
                                <span className={value ? 'vl rlc' : 'vl none'}>
                                  {num(Number(value))}
                                  {!!value && <Sign of="rows" />}
                                </span>
                              ) : field.to && value ? (
                                <Go
                                  className="vl fkl"
                                  page="tables" rest={[field.to, String(value)]}
                                  tabIndex={-1}
                                  onClick={(e) => e.stopPropagation()}
                                >
                                  {db.shown(id, field, value)}
                                </Go>
                              ) : (
                                <Value table={id} column={field} value={value} />
                              )}
                              {isChanged && <span className="sr">, changed in this branch</span>}
                              {by && !isKey && (
                                <span className="by" aria-hidden="true">
                                  {by}
                                </span>
                              )}
                            </>
                          )}
                        </td>
                      );
                    })}
                    <td aria-hidden="true" />
                  </tr>
                  {related?.id === r.id && (
                    <tr className="unf" role="row" style={{ height: under }}>
                      <td role="gridcell" colSpan={columns.length + 1}>
                        <Related
                          of={unfolded!.of}
                          row={r.id}
                          title={db.titleOf(id, r.original)}
                          onAll={() => onLinked(unfolded!.of, r.id)}
                        />
                      </td>
                    </tr>
                  )}
                </Fragment>
              );
            })}
            {after > 0 && (
              <tr className="sp" aria-hidden="true" style={{ height: after }}>
                <td colSpan={columns.length + 1} />
              </tr>
            )}
          </tbody>
        </table>
        {!rows.length && (
          <div className="gn0">
            <p>
              0 rows. Nothing in {name.toLowerCase()} matches
              {words ? ` "${words}"` : ''}
              {words && filters ? ' and' : ''}
              {filters ? ` your ${filters === 1 ? 'filter' : 'filters'}` : ''}.
            </p>
            <button className="btn" type="button" onClick={clear}>
              Show every row
            </button>
          </div>
        )}
      </Scroll>
      {foot && createPortal(
        <>
        {picked ? (
          <>
            <span>{plural(picked, 'row')} picked</span>
            <IconButton
              of={copied ? 'yes' : 'copy'}
              label={copied ? 'Copied' : 'Copy as JSON'}
              onClick={copyPicked}
            />
            <IconButton
              of="close"
              label="Pick none"
              onClick={() => table.resetRowSelection(true)}
            />
          </>
        ) : (
          <>
            <span role="status">
              {rows.length === all.length
                ? many(all.length)
                : `${num(rows.length)} of ${many(all.length)}`}
            </span>
            {(parts.length > 0 || day) && (
              <Scroll className="fc" role="group" aria-label="What you filter by">
                {day && (
                  <span className="fcc past">
                    As it was on {db.dayName(day)}
                    <IconButton of="close" label="Back to now" onClick={() => onDay(null)} />
                  </span>
                )}
                {parts.map((r) => {
                  const what = partName(db, id, r);
                  return (
                    <span className="fcc" key={r.id}>
                      {what}
                      <IconButton
                        of="close"
                        label={`Remove: ${what}`}
                        tip="Remove"
                        onClick={() => onFilter(without(filter, r))}
                      />
                    </span>
                  );
                })}
              </Scroll>
            )}
            {live && !day && news ? (
              <span className="hint lvn">{news}</span>
            ) : (
              !parts.length && !day && <span className="hint">
                <span>{`${KINDS[kind].name}.`}</span>
                <span className="mre">{KINDS[kind].about}</span>
              </span>
            )}
          </>
        )}
        {phone ? tools : <span className="lsn">LSN {num(lsn)}</span>}
        </>,
        foot,
      )}
      {menu && (!menu.row || rows.some((r) => r.id === menu.row)) && (
        <Menu
          key={`${menu.row} ${menu.column}`}
          label={
            menu.row
              ? `${db.tableOf(id).one} ${db.keyName(id, menu.row)}`
              : db.fieldOf(id, menu.column).name
          }
          at={menu.at}
          parts={menu.row ? cellMenu(menu.row, menu.column) : columnMenu(menu.column)}
          onClose={closeMenu}
        />
      )}
    </section>
  );
}

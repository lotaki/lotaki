'use client';

import {
  Divider,
  Go,
  Icon,
  IconButton,
  IconGo,
  names,
  num,
  Scroll,
  Sign,
  useKeptSize,
  useRoom,
} from '@lotaki/studio/ui';
import { KINDS, type Db, type Table } from '@lotaki/studio/plugins/tables/share';
import {
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type KeyboardEvent,
  type PointerEvent,
} from 'react';
import { Columns } from './columns';
import { Links } from './links';
import { mapOf, type SchemaView } from './share';

/** How high a card is, and from the top of one to the top of the next. */
const CARD = 38;
const STEP = CARD + 8;
/** Between a card and the edge or the zoom buttons, and how much of the map always stays in sight. */
const EDGE = 24;
const STAYS = 90;
const ZOOM = [0.3, 2.2];
/** The columns of the drawing, how many cards are on a line under it at most, and what one of those needs. */
const COLUMNS = 4;
const ALONE = 5;
const LEAST = 196;
/** How wide the details are, and what the map keeps next to them. */
const SIDE = { start: 440, range: [280, 620] as [number, number], rest: 320 };

type Box = { x: number; y: number; w: number };
type See = { x: number; y: number; k: number };

const within = (value: number, [least, most]: number[]) => Math.max(least, Math.min(most, value));

/** Where every card goes in a drawing this wide, on whole pixels so its lines are sharp. */
function drawingOf(db: Db, width: number) {
  const { links } = db;
  const { middle, left, hubs, far, alone } = mapOf(db.now.tables, links);
  const gap = Math.round(within(width * 0.08, [56, 110]));
  const w = Math.floor((width - gap * (COLUMNS - 1)) / COLUMNS);
  /** The last column ends where the drawing does. */
  const xOf = (column: number) => Math.round((column * (width - w)) / (COLUMNS - 1));
  const at = new Map<string, Box>();
  const high = links.length ? Math.max(left.length, far.length, hubs.length, 1) * STEP - (STEP - CARD) : 0;
  const put = (cards: (readonly [table: string, y: number])[], column: number) => {
    for (const [t, y] of cards) at.set(t, { x: xOf(column), y: Math.round(y), w });
  };
  /** Columns with fewer cards are in the middle. */
  const spread = (tables: string[]) =>
    tables.map((t, i) => [t, (high - (tables.length - 1) * STEP - CARD) / 2 + i * STEP] as const);
  if (links.length) {
    // a hub is next to the tables that link to it
    const farAt = spread(far);
    const hubAt = hubs.map((h) => {
      const tops = farAt.filter(([t]) => links.some((l) => l.from === t && l.to === h)).map(([, y]) => y);
      return [h, (Math.min(...tops) + Math.max(...tops)) / 2] as const;
    });
    // two hubs can have the same neighbours
    hubAt.forEach((hub, i) => {
      if (i && hub[1] < hubAt[i - 1][1] + STEP) hubAt[i] = [hub[0], hubAt[i - 1][1] + STEP];
    });
    put(spread(left), 0);
    put([[middle, (high - CARD) / 2]], 1);
    put(hubAt, 2);
    put(farAt, 3);
  }
  // the ones without a link are under it, with a line over them
  const free = links.length ? alone : db.now.tables.map((t) => t.id);
  const under = high && high + 84;
  const many = Math.min(ALONE, Math.floor((width + 12) / LEAST));
  const edge = (i: number) => Math.round((i * (width + 12)) / many);
  free.forEach((t, i) => {
    const x = edge(i % many);
    at.set(t, { x, y: under + Math.floor(i / many) * STEP, w: edge((i % many) + 1) - 12 - x });
  });
  return {
    at,
    middle: links.length ? middle : undefined,
    hasLine: high > 0 && free.length > 0,
    lineAt: high + 36,
    width,
    height: Math.max(...[...at.values()].map((b) => b.y)) + CARD,
  };
}

/** What's on a card: the kind of table, its name, whether you changed it and how many rows it has. */
const Card = ({ table: { id, name, kind, count }, view }: { table: Table; view: SchemaView }) => (
  <>
    {kind !== 'rows' && <Sign of={KINDS[kind].of} />}
    <span className="ln1">{name}</span>
    {view.own.some((e) => e.table === id) && <i className="chd" />}
    <small>{num(count)}</small>
  </>
);

/** Every table with a line for each link, and what's in the one you pick. A phone has them under each other. */
export function SchemaMap({ db, view }: { db: Db; view: SchemaView }) {
  const phone = useRoom() !== 'both';
  const [picked, setPicked] = useState<string>();
  const [side, setSide] = useKeptSize('lotaki-studio-details-width', SIDE.start);
  const table = view.tables.find((t) => t.id === picked);
  if (phone)
    return (
      <div className="smp">
        {view.tables.map((t) => (
          <Go key={t.id} className="smc" page="schema" rest={[t.id]}>
            <Card table={t} view={view} />
          </Go>
        ))}
      </div>
    );
  return (
    <div
      className={names('smp', table && 'two1')}
      style={{ '--details': `${side}px` } as CSSProperties}
    >
      <Drawing db={db} view={view} picked={table?.id} onPick={setPicked} />
      {table && (
        <>
          <Divider
            label="Width of the details"
            grows={-1}
            {...SIDE}
            value={side}
            onChange={setSide}
          />
          <section className="pne smd" aria-label={table.name}>
            <div className="pnh">
              <h2>{table.name}</h2>
              <IconGo of="schema" label="Open in a tab" page="schema" rest={[table.id]} />
              <IconButton of="close" label="Close the details" onClick={() => setPicked(undefined)} />
            </div>
            <Scroll className="sfs">
              <Columns db={db} table={table} view={view} few />
              <Links db={db} table={table} />
            </Scroll>
          </section>
        </>
      )}
    </div>
  );
}

function Drawing({
  db,
  view,
  picked,
  onPick,
}: {
  db: Db;
  view: SchemaView;
  picked?: string;
  onPick: (table?: string) => void;
}) {
  const box = useRef<HTMLDivElement>(null);
  /** The room for the map and the details together, so opening those doesn't move the cards. */
  const [room, setRoom] = useState({ w: 0, h: 0 });
  const drawing = useMemo(
    () => drawingOf(db, within(room.w - 2 * EDGE, [800, 1500])),
    [db, room.w],
  );
  const { at, width, height, middle } = drawing;
  const [see, setSee] = useState<See>({ x: EDGE, y: EDGE, k: 1 });
  /** You moved it, so another size of the window leaves it where it is. */
  const moved = useRef(false);
  const [glides, setGlides] = useState(false);
  const [over, setOver] = useState<string>();

  const now = () => ({ w: box.current!.clientWidth, h: box.current!.clientHeight });
  /** In the middle, or from its first corner when it doesn't fit. */
  const placed = (k: number, { w, h }: { w: number; h: number }): See => ({
    k,
    x: Math.round(Math.max(EDGE, (w - width * k) / 2)),
    y: Math.round(Math.max(EDGE, (h - height * k) / 2)),
  });
  useLayoutEffect(() => {
    const all = box.current!.parentElement!;
    const look = () => setRoom({ w: all.clientWidth, h: all.clientHeight });
    const size = new ResizeObserver(look);
    size.observe(all);
    look();
    return () => size.disconnect();
  }, []);
  useLayoutEffect(() => {
    if (!moved.current) setSee(placed(1, room));
    // `placed` is about the size of the drawing, and that's here
  }, [room, width, height]);

  const change = (to: (see: See) => See) => {
    moved.current = true;
    const { w, h } = now();
    setSee((was) => {
      const { x, y, k } = to(was);
      return { k, x: within(x, [STAYS - width * k, w - STAYS]), y: within(y, [STAYS - height * k, h - STAYS]) };
    });
  };
  const pan = (x: number, y: number) => change((see) => ({ ...see, x: see.x + x, y: see.y + y }));
  /** What's at a point of the window stays there. Without one that's the middle. */
  const zoom = (by: number, point?: { x: number; y: number }) => {
    const { w, h } = now();
    const { left, top } = box.current!.getBoundingClientRect();
    const [px, py] = point ? [point.x - left, point.y - top] : [w / 2, h / 2];
    change((see) => {
      const k = within(see.k * by, ZOOM);
      return { k, x: px - ((px - see.x) / see.k) * k, y: py - ((py - see.y) / see.k) * k };
    });
  };
  const showAll = () => {
    const { w, h } = now();
    const k = within(Math.min((w - 2 * EDGE) / width, (h - 2 * EDGE) / height, 1), ZOOM);
    change(() => placed(k, { w, h }));
  };
  /** Moves a card into sight when it's outside the map. */
  const reveal = (table: string) => {
    const { x, y, w: wide } = at.get(table)!;
    const { w, h } = now();
    const inside = (from: number, size: number, most: number) => from >= 8 && from + size <= most - 8;
    if (inside(see.x + x * see.k, wide * see.k, w) && inside(see.y + y * see.k, CARD * see.k, h)) return;
    setGlides(true);
    change(({ k }) => ({ k, x: w / 2 - (x + wide / 2) * k, y: h / 2 - (y + CARD / 2) * k }));
  };
  useLayoutEffect(() => {
    // the details can lie over the one you picked
    if (picked) reveal(picked);
  }, [picked]);

  useLayoutEffect(() => {
    const map = box.current!;
    // the page doesn't scroll or zoom with it, and only a listener of our own can stop that
    const wheel = (e: WheelEvent) => {
      e.preventDefault();
      setGlides(false);
      if (e.ctrlKey || e.metaKey) zoom(Math.exp(-e.deltaY / 160), { x: e.clientX, y: e.clientY });
      else pan(-e.deltaX, -e.deltaY);
    };
    map.addEventListener('wheel', wheel, { passive: false });
    return () => map.removeEventListener('wheel', wheel);
  });

  /** The mouse, or the fingers on it. Two of them zoom. */
  const held = useRef(new Map<number, { x: number; y: number }>());
  const dragged = useRef(0);
  const onMove = (e: PointerEvent) => {
    const was = held.current.get(e.pointerId);
    if (!was) return;
    const to = { x: e.clientX, y: e.clientY };
    const other = [...held.current].find(([id]) => id !== e.pointerId)?.[1];
    dragged.current += Math.abs(to.x - was.x) + Math.abs(to.y - was.y);
    held.current.set(e.pointerId, to);
    if (other) {
      const far = (p: { x: number; y: number }) => Math.max(1, Math.hypot(p.x - other.x, p.y - other.y));
      zoom(far(to) / far(was), { x: (to.x + other.x) / 2, y: (to.y + other.y) / 2 });
    } else if (dragged.current > 4) {
      e.currentTarget.setPointerCapture(e.pointerId);
      pan(to.x - was.x, to.y - was.y);
    }
  };
  const letGo = (e: PointerEvent) => held.current.delete(e.pointerId);

  const glide = (step: () => void) => () => {
    setGlides(true);
    step();
  };
  const onKey = (e: KeyboardEvent) => {
    const step = {
      '+': () => zoom(1.2),
      '=': () => zoom(1.2),
      '-': () => zoom(1 / 1.2),
      '0': showAll,
      ArrowLeft: () => pan(60, 0),
      ArrowRight: () => pan(-60, 0),
      ArrowUp: () => pan(0, 60),
      ArrowDown: () => pan(0, -60),
    }[e.key];
    if (!step || e.ctrlKey || e.metaKey) return;
    e.preventDefault();
    glide(step)();
  };

  const { links } = db;
  const near = over ?? picked;
  const isLit = (t: string) =>
    !near || t === near || links.some((l) => (l.from === near && l.to === t) || (l.to === near && l.from === t));
  return (
    <div
      ref={box}
      className="smw"
      role="group"
      aria-label="The map of your tables"
      onKeyDown={onKey}
      // the browser scrolls to what has the focus, and the map moves by itself
      onScroll={(e) => e.currentTarget.scrollTo(0, 0)}
      // what's selected on the page stays there, and only the map moves
      onDragStart={(e) => e.preventDefault()}
      onPointerDown={(e) => {
        if (e.button || (e.target as Element).closest('.zms')) return;
        held.current.set(e.pointerId, { x: e.clientX, y: e.clientY });
        dragged.current = 0;
        setGlides(false);
      }}
      onPointerMove={onMove}
      onPointerUp={letGo}
      onPointerCancel={letGo}
      onClick={(e) => {
        const to = e.target as Element;
        if (to.closest('.zms')) return;
        // the end of a drag isn't a click
        if (dragged.current <= 4) onPick(to.closest<HTMLElement>('.smc')?.dataset.table);
        dragged.current = 0;
      }}
    >
      <div
        className={names('sml', glides && 'gl')}
        style={{ transform: `translate(${Math.round(see.x)}px, ${Math.round(see.y)}px) scale(${see.k})`, width, height }}
      >
        <svg width={width} height={height} aria-hidden="true">
          {links.map(({ id, from, to }) => {
            const [a, b] = [at.get(from)!, at.get(to)!];
            const right = a.x < b.x;
            const [x1, x2] = right ? [a.x + a.w, b.x] : [a.x, b.x + b.w];
            const [y1, y2] = [a.y + CARD / 2, b.y + CARD / 2];
            const bend = (x1 + x2) / 2;
            return (
              <path
                key={id}
                d={`M${x1} ${y1}C${bend} ${y1} ${bend} ${y2} ${x2} ${y2}`}
                className={near ? (from === near || to === near ? 'on' : 'dim') : undefined}
              />
            );
          })}
        </svg>
        {drawing.hasLine && (
          <p className="sma" style={{ top: drawing.lineAt }}>
            Linked to nothing
          </p>
        )}
        {view.tables.map((t) => {
          const { x, y, w } = at.get(t.id)!;
          return (
            <button
              key={t.id}
              type="button"
              className={names('smc', !isLit(t.id) && 'dim', t.id === middle && 'cen', t.id === picked && 'on')}
              style={{ left: x, top: y, width: w }}
              data-table={t.id}
              aria-pressed={t.id === picked}
              onPointerEnter={(e) => e.pointerType === 'mouse' && setOver(t.id)}
              onPointerLeave={() => setOver(undefined)}
              onFocus={(e) => {
                if (!e.currentTarget.matches(':focus-visible')) return;
                setOver(t.id);
                reveal(t.id);
              }}
              onBlur={() => setOver(undefined)}
            >
              <Card table={t} view={view} />
            </button>
          );
        })}
      </div>
      <div className="zms" role="group" aria-label="Zoom">
        <button
          type="button"
          className="ib"
          aria-label="Zoom out"
          data-tip="Zoom out"
          onClick={glide(() => zoom(1 / 1.2))}
        >
          <Icon name={{ path: 'M5 12h14' }} />
        </button>
        <button type="button" className="pct" data-tip="Back to 100%" onClick={glide(() => zoom(1 / see.k))}>
          {Math.round(see.k * 100)}%
        </button>
        <IconButton of="add" label="Zoom in" onClick={glide(() => zoom(1.2))} />
        <IconButton of="expand" label="Show all of it" onClick={glide(showAll)} />
      </div>
    </div>
  );
}

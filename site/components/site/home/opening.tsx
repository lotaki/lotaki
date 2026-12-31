'use client';

import Link from 'next/link';
import { useReducer, useRef, type CSSProperties } from 'react';
import { Icon, Mark, type IconName } from '../icon';
import { RAMP } from '../paper/colors';
import { Relief } from '../paper/relief';
import type { Picture } from '../paper/types';
import { Marked, MotionButton, num, plural, useEvery } from '../ui';
import {
  clock,
  deskReducer,
  openDesk,
  QUERIES,
  rowsAt,
  STATUSES,
  TICKETS,
  type Desk,
  type Row,
} from './desk-state';

/** What it does until you touch it: three changes, then a look back. */
const DEMO = [
  { ticket: 2, status: 0, who: 'Jo' },
  { ticket: 3, status: 0, who: 'triage' },
  { ticket: 0, status: 3, who: 'Mika' },
  null,
  { ticket: 2, status: 3, who: 'Jo' },
  { ticket: 3, status: 3, who: 'triage' },
  { ticket: 0, status: 1, who: 'Mika' },
  null,
];

const color = (desk: Desk, i: number) => RAMP[(i + desk.folded + 2) % RAMP.length];

/** A sheet for each of the latest records, on two that were there before. */
function picture(desk: Desk): Picture {
  const shown = Math.min(12, desk.log.length);
  const from = desk.log.length - shown;
  const height = (i: number) => 0.05 + (0.79 * i) / (shown + 1);
  return {
    sheets: [
      { id: 'a', t: height(0), c: '#0f3140' },
      { id: 'b', t: height(1), c: '#123a4d' },
      ...desk.log.slice(from).map((r, i) => ({
        id: r.lsn,
        t: from + i < desk.at ? height(i + 2) : 1.2,
        c: color(desk, from + i),
      })),
    ],
    view: (w) => (w > 620 ? { x: 0.6, rx: 0.58, seed: 3 } : { x: 0.52, rx: 0.5, seed: 3 }),
  };
}

function track(desk: Desk) {
  const n = desk.log.length;
  const stops = desk.log.map((_, i) => {
    const end = ((i + 1) / n) * 100;
    return `${color(desk, i)}${i < desk.at ? '' : '38'} ${(i / n) * 100}% calc(${end}% - 2px), #0000 0 ${end}%`;
  });
  return `linear-gradient(90deg, ${stops.join()})`;
}

function Status({ status }: { status: number }) {
  const s = STATUSES[status];
  return (
    <span className="st" style={{ '--c': s.color } as CSSProperties}>
      {s.name}
    </span>
  );
}

/** How many of the rows you see have which status, as a bar. */
function share(rows: Row[]) {
  let end = 0;
  const parts = STATUSES.map(({ color }, i) => {
    const from = end;
    end += (rows.filter((r) => r.status === i).length / rows.length) * 100;
    return `${color} ${from}% ${end}%`;
  });
  return `linear-gradient(90deg, ${parts.join()})`;
}

const MENU: [part: string, items: [icon: IconName, name: string, count?: number][]][] = [
  [
    'Work',
    [
      ['bot', 'Agents', 3],
      ['inbox', 'Approvals', 3],
      ['history', 'Runs', 6],
    ],
  ],
  [
    'Data',
    [
      ['table-2', 'Tables', 30],
      ['text-search', 'Queries', 6],
      ['square-function', 'Functions', 4],
      ['braces', 'Schema'],
      ['git-branch', 'Branches', 4],
    ],
  ],
  [
    'Access',
    [
      ['users', 'People', 9],
      ['key-round', 'Keys', 3],
    ],
  ],
];

/** The menu of Studio. It's a picture, so nothing in it can be pressed. */
function Menu({ on }: { on: string }) {
  return (
    <div className="side">
      <p className="logo">
        <Mark />
        Lotaki Studio
      </p>
      <p className="who">
        <b>Acme</b>
        <Icon name="git-branch" />
        main
        <Icon name="chevrons-up-down" />
      </p>
      {MENU.map(([part, items]) => (
        <div key={part}>
          <p>{part}</p>
          <ul>
            {items.map(([icon, name, count]) => (
              <li key={name} className={name === on ? 'on' : undefined}>
                <Icon name={icon} />
                {name}
                {count && <em className={name === 'Approvals' ? 'wait' : undefined}>{count}</em>}
              </li>
            ))}
          </ul>
        </div>
      ))}
    </div>
  );
}

export function Opening() {
  const [desk, act] = useReducer(deskReducer, null, openDesk);
  const slider = useRef<HTMLInputElement>(null);
  const demo = useRef({ step: 0, back: 0 });

  useEvery(
    3600,
    () => {
      if (scrollY > innerHeight * 1.2) return;
      const next = DEMO[demo.current.step++ % DEMO.length];
      if (next) act({ type: 'write', ...next });
      else demo.current.back = 9;
    },
    !desk.touched,
  );
  useEvery(
    170,
    () => {
      if (!demo.current.back) return;
      demo.current.back--;
      act({ type: 'go', at: desk.at - 1 });
    },
    !desk.touched,
  );

  const { log, at } = desk;
  const live = at === log.length;
  const rows = rowsAt(desk);
  const { lsn, minute } = at ? log[at - 1] : desk.start;
  const changed = at ? log[at - 1].ticket : -1;
  const found = TICKETS.map((_, i) => i).filter((i) => QUERIES[desk.query].match(rows[i], i));
  const lastShown = Math.min(log.length, Math.max(at + 2, 5));
  const touch = () => act({ type: 'touch' });

  return (
    <>
      <div className="top home">
        <div>
          <h1>
            Your data, and how it got there.
            <span>
              A Rust database for people and AI agents. It&apos;s still in design, and nothing is
              built yet.
            </span>
          </h1>
          <div className="row">
            <Link className="btn go" href="/how-it-works">
              How it&apos;ll work
            </Link>
          </div>
        </div>
        <div className="hill">
          <Relief picture={picture(desk)} />
        </div>
      </div>

      <div
        className={live ? 'win app' : 'win app past'}
        onFocusCapture={touch}
        onPointerDownCapture={touch}
      >
        <Menu on={desk.query ? 'Queries' : 'Tables'} />

        <div className="qs" role="group" aria-label="Query">
          {QUERIES.map((q, i) => (
            <button
              key={q.name}
              type="button"
              aria-pressed={i === desk.query}
              onClick={() => act({ type: 'query', query: i })}
            >
              <Icon name={i ? 'text-search' : 'table-2'} />
              {i ? <code>{q.name}</code> : q.name}
            </button>
          ))}
        </div>

        <div className="scr">
          <Icon name="clock" />
          <label htmlFor="log-position">
            <b>LSN {num(lsn)}</b>
            <small>{live ? `${clock(minute)}, now` : clock(minute)}</small>
          </label>
          <div className="log">
            <div className="trk" style={{ background: track(desk) }} />
            <input
              ref={slider}
              type="range"
              id="log-position"
              min={0}
              max={log.length}
              step={1}
              value={at}
              aria-valuetext={`Log position ${lsn}, ${clock(minute)}${live ? ', now' : ''}`}
              onChange={(e) => act({ type: 'go', at: +e.target.value })}
            />
          </div>
          <button
            className="btn"
            type="button"
            disabled={live}
            onClick={() => {
              act({ type: 'go', at: log.length });
              slider.current?.focus({ preventScroll: true });
            }}
          >
            Back to now
          </button>
        </div>

        <div className="mid">
          <p className="dq">
            <Marked text={QUERIES[desk.query].text} />
          </p>
          <div className="cols" aria-hidden="true">
            <span>
              <Icon name="hash" />
              Ticket <kbd>PK</kbd>
            </span>
            <span>
              <Icon name="type" />
              Subject
            </span>
            <span>
              <Icon name="circle-dot" />
              Status
              {found.length > 0 && <i style={{ background: share(found.map((i) => rows[i])) }} />}
            </span>
            <span>
              <Icon name="link" />
              Customer <kbd>FK</kbd>
            </span>
            <span>LSN</span>
          </div>
          <div className="tk" role="group" aria-label="Tickets">
            {found.map((i) => (
              <button
                key={TICKETS[i].id}
                type="button"
                aria-pressed={i === desk.ticket}
                className={i === changed ? 'hot' : undefined}
                onClick={() => act({ type: 'ticket', ticket: i })}
              >
                <code>{TICKETS[i].id}</code>
                <span>{TICKETS[i].subject}</span>
                <span className="cell">
                  <Status status={rows[i].status} />
                  {i === changed && <b>{log[at - 1].who}</b>}
                </span>
                <small>{TICKETS[i].customer}</small>
                <em>{num(rows[i].lsn)}</em>
              </button>
            ))}
            {!found.length && <p>0 rows. No ticket was open at this moment.</p>}
          </div>
        </div>

        <div className="ins">
          <h2>
            <small>
              Ticket {TICKETS[desk.ticket].id}, {TICKETS[desk.ticket].customer}
            </small>
            {TICKETS[desk.ticket].subject}
            <span>{plural(rows[desk.ticket].made, 'record')} made it what it is.</span>
          </h2>
          <div className="sg" role="group" aria-label="Ticket status">
            {STATUSES.map((s, i) => (
              <button
                key={s.name}
                type="button"
                aria-pressed={i === rows[desk.ticket].status}
                disabled={!live}
                onClick={() =>
                  i !== rows[desk.ticket].status &&
                  act({ type: 'write', ticket: desk.ticket, status: i, who: 'You' })
                }
              >
                {s.name}
              </button>
            ))}
          </div>
          {/* the slider already says which moment it's at, so this only says that you left now */}
          <p className="sr" role="status">
            {desk.touched && !live && "You're looking back, so it's read-only."}
          </p>
          <p>
            {live
              ? 'Change the status and it lands in the log below. Then drag the slider back to see the tickets as they were.'
              : `You're reading ${clock(minute)}. Rows, totals and search all come from that moment, and it's read-only.`}
          </p>
          <div className="lg">
            <h3>Change log</h3>
            <div role="group" aria-label="Change log records">
              {log
                .slice(lastShown - 5, lastShown)
                .map((r, i) => {
                  const position = lastShown - 4 + i;
                  return (
                    <button
                      key={r.lsn}
                      type="button"
                      className={position === at ? 'at' : position > at ? 'no' : undefined}
                      aria-current={position === at ? 'true' : undefined}
                      onClick={() => act({ type: 'record', at: position })}
                    >
                      <code>{num(r.lsn)}</code>
                      <span>
                        {TICKETS[r.ticket].id} to {STATUSES[r.status].name.toLowerCase()}
                      </span>
                      <small>{r.who}</small>
                    </button>
                  );
                })
                .reverse()}
            </div>
          </div>
        </div>

        <p className="ftr">
          <span>{plural(found.length, 'row')}</span>
          {at > 0 && (
            <span>
              {log[at - 1].who} set Status of {TICKETS[changed].id} to{' '}
              {STATUSES[log[at - 1].status].name}
            </span>
          )}
          <span>{live ? 'Live' : 'Read-only'}</span>
        </p>
      </div>

      <div className="cap">
        <span>
          Each sheet of paper is one record in the log. Drag back and they lift off, and the tickets
          go back too. This is Lotaki Studio, and it&apos;s in design as well. Everything you can
          click on this page is a simulation with example data.
        </span>
        <MotionButton />
      </div>
    </>
  );
}

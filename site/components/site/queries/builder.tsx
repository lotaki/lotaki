'use client';

import Link from 'next/link';
import { useRef, useState } from 'react';
import { RAMP, TEAL } from '../paper/colors';
import type { Picture } from '../paper/types';
import { Hero } from '../page-parts';
import { Code, plural, Segmented, useEvery } from '../ui';

type Ticket = { id: number; subject: string; customer: string; status: string; score: number };
const TICKETS: Ticket[] = (
  [
    ['Charged twice for December', 'Northwind', 'Open', 97],
    ['Second payment not refunded', 'Northwind', 'Open', 81],
    ['Two charges on one card', 'Contoso', 'Waiting', 76],
    ['December invoice paid twice', 'Northwind', 'Open', 88],
    ["Can't add an admin", 'Alpine Foods', 'Open', 0],
    ['Export is missing rows', 'Lakeside Clinic', 'Waiting', 0],
    ['Card charged again after refund', 'Contoso', 'Open', 64],
    ['Invoice went to the wrong inbox', 'Northwind', 'Solved', 0],
  ] as const
).map(([subject, customer, status, score], id) => ({ id, subject, customer, status, score }));
/** Comes and goes while the query is live. */
const ARRIVAL: Ticket = {
  id: 8,
  subject: 'Charged twice, then once more',
  customer: 'Contoso',
  status: 'Open',
  score: 92,
};

type Steps = { where: boolean; match: boolean; with: boolean; sort: boolean };
const STEPS: { key: keyof Steps; name: string; what: string }[] = [
  { key: 'where', name: 'Only open ones', what: 'Filter on status' },
  { key: 'match', name: 'About double charges', what: 'Search the text' },
  { key: 'with', name: 'Bring the customer', what: 'Follow the link' },
  { key: 'sort', name: 'Best match first', what: 'Needs a search' },
];

const LANGUAGES = ['Rust', 'TypeScript', 'Python', 'DQL', 'SQL'];
const DQL = 3;
const SQL = 4;

function write(language: number, steps: Steps, limit: number, live: boolean) {
  const { where, match, with: join } = steps;
  const sort = match && steps.sort;
  const sqlWhere = [
    where && "t.status = 'open'",
    match && "match(t.text, 'charged twice')",
  ].filter(Boolean);

  const lines = [
    [
      'let tickets = acme.from::<Ticket>()',
      where && '    .<b>filter</b>(|t| t.status.eq(Open))',
      match && '    .<b>matching</b>("charged twice")',
      join && '    .<b>with</b>(|t| t.customer())',
      sort && '    .<b>sort</b>(|_| score().desc())',
      `    .<b>limit</b>(${limit});`,
      '',
      `tickets.<b>${live ? 'live' : 'all'}</b>().await?;`,
    ],
    [
      'const tickets = db.ticket',
      where && '  .<b>filter</b>({ status: "open" })',
      match && '  .<b>matching</b>("charged twice")',
      join && '  .<b>with</b>("customer")',
      sort && '  <i>// best match first</i>',
      `  .<b>limit</b>(${limit});`,
      '',
      live
        ? 'const { rows } = <b>useLive</b>(tickets);'
        : 'const rows = await tickets.<b>all</b>();',
    ],
    [
      'tickets = (db.ticket',
      where && '    .<b>filter</b>(status="open")',
      match && '    .<b>matching</b>("charged twice")',
      join && '    .<b>with_</b>("customer")',
      sort && '    <i># best match first</i>',
      `    .<b>limit</b>(${limit}))`,
      '',
      live
        ? 'async for change in tickets.<b>live</b>(): ...'
        : 'rows = await tickets.<b>all</b>()',
    ],
    [
      'source ticket',
      where && '| <b>where</b> status == "open"',
      match && '| <b>match</b> text for "charged twice"',
      join && '| <b>with</b> customer',
      sort && '| <b>sort</b> score desc',
      `| <b>limit</b> ${limit}`,
    ],
    [
      join ? '<b>SELECT</b> t.*, c.name AS customer' : '<b>SELECT</b> t.*',
      '<b>FROM</b> ticket t',
      join && '<b>LEFT JOIN</b> customer c ON c.id = t.customer_id',
      sqlWhere.length > 0 && `<b>WHERE</b> ${sqlWhere.join('\n  <b>AND</b> ')}`,
      sort && '<b>ORDER BY</b> score DESC',
      `<b>LIMIT</b> ${limit};`,
    ],
  ][language];
  return lines.filter((line) => line !== false).join('\n');
}

function answer(steps: Steps, arrived: boolean) {
  let rows = arrived ? [ARRIVAL, ...TICKETS] : TICKETS;
  if (steps.where) rows = rows.filter((t) => t.status === 'Open');
  if (steps.match) rows = rows.filter((t) => t.score > 0);
  if (steps.match && steps.sort) rows = rows.toSorted((a, b) => b.score - a.score);
  return rows;
}

/** Every ticket is a sheet, and the ones that match slide out on top. */
function draw(found: Ticket[]): Picture {
  const matches = new Set(found.map((t) => t.id));
  const order = [
    ...TICKETS.filter((t) => !matches.has(t.id)),
    ...TICKETS.filter((t) => matches.has(t.id)),
  ];
  const others = order.length - order.filter((t) => matches.has(t.id)).length;
  return {
    view: (w) =>
      w > 620 ? { x: 0.52, rx: 0.42, seed: 21, y: 0.5, ry: 0.4 } : { x: 0.46, rx: 0.4, seed: 21 },
    sheets: order.map((t, i) => ({
      id: t.id,
      t: 0.05 + i * 0.095,
      ...(matches.has(t.id)
        ? { c: RAMP[4 + ((i - others) % 6)], x: 0.3, y: 0.08, lift: 0.1 }
        : { c: TEAL[Math.min(5, i)] }),
    })),
  };
}

export function Builder() {
  const [steps, setSteps] = useState<Steps>({ where: true, match: true, with: false, sort: true });
  const [limit, setLimit] = useState(8);
  const [language, setLanguage] = useState(0);
  const [live, setLive] = useState(false);
  const [arrived, setArrived] = useState(false);
  const firstStep = useRef<HTMLInputElement>(null);
  useEvery(2600, () => setArrived(!arrived), live);

  const textQuery = language === DQL || language === SQL;
  const all = answer(steps, live && arrived);
  const rows = all.slice(0, limit);

  return (
    <>
      <Hero
        title="Query, pipe, and compute."
        lead="Typed SDKs, pipelines, SQL, and functions."
        action={
          <Link
            className="btn go"
            href="#build"
            onClick={() => firstStep.current?.focus({ preventScroll: true })}
          >
            Build one
          </Link>
        }
        picture={draw(rows)}
      />
      <section id="build" aria-label="Query builder">
        <div className="win qb">
          <div className="qsteps">
            <h2>Steps</h2>
            <div>
              {STEPS.map(({ key, name, what }, i) => {
                const off = key === 'sort' && !steps.match;
                return (
                  <label key={key} className={off ? 'sw dim' : 'sw'}>
                    <input
                      ref={i ? undefined : firstStep}
                      type="checkbox"
                      checked={steps[key]}
                      disabled={off}
                      onChange={(e) => setSteps({ ...steps, [key]: e.target.checked })}
                    />
                    <span>
                      {name}
                      <small>{what}</small>
                    </span>
                  </label>
                );
              })}
            </div>
            <div className="bud">
              <label htmlFor="query-limit">Limit</label>
              <input
                type="range"
                id="query-limit"
                min={1}
                max={8}
                step={1}
                value={limit}
                onChange={(e) => setLimit(+e.target.value)}
              />
              <output htmlFor="query-limit" aria-live="off">
                {limit}
              </output>
            </div>
          </div>
          <div className="qcode">
            <Segmented
              className="flat five"
              label="Language"
              options={LANGUAGES}
              value={language}
              onPick={(i) => {
                setLanguage(i);
                if (i === DQL || i === SQL) setLive(false);
              }}
            />
            <Code label="The query" text={write(language, steps, limit, live)} />
          </div>
          <div className="qres">
            <div className="wh">
              <span role="status" aria-live={live ? 'off' : 'polite'}>
                {plural(rows.length, 'ticket')}
                {all.length > rows.length && ` of ${all.length}`}
              </span>
              <button
                className="lv"
                type="button"
                aria-pressed={live}
                disabled={textQuery}
                onClick={() => {
                  setArrived(false);
                  setLive(!live);
                }}
              >
                Live
              </button>
            </div>
            <ul className="res">
              {rows.map((t) => (
                <li key={t.id} className={t === ARRIVAL ? 'nw' : undefined}>
                  <span>
                    {t.subject}
                    {steps.with && <small>{t.customer}</small>}
                  </span>
                  <span className="mu">
                    {t === ARRIVAL ? 'Just now' : steps.match ? `0.${t.score}` : t.status}
                  </span>
                </li>
              ))}
            </ul>
          </div>
        </div>
        <p className="cap">
          Interactive query sandbox running directly in your browser across Rust, TypeScript,
          Python, DQL, and SQL.
        </p>
      </section>
    </>
  );
}

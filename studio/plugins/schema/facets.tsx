'use client';

import { Coloured, IconButton, names, Pane, plural, Pop, Scroll, Sign, useStudio } from '@lotaki/studio/ui';
import type { Db, Table } from '@lotaki/studio/plugins/tables/share';
import type { ReactNode } from 'react';
import { Links } from './links';
import {
  asRust,
  difference,
  editsOf,
  hasEdit,
  LIMITS,
  type CodeLine,
  type SchemaEdit,
  type SchemaView,
} from './share';

/** The places of what there is to look at. */
const [CODE, RULES, LINKS] = [0, 1, 2];
export const PLAN = 3;

/** What else there is to know about a table: its code, who may do what, its links and what a change would do. */
export function Facets({
  db,
  table: shape,
  view: { edits, own, was, rules, plan, locked },
  steps,
  look,
  onLook,
  at,
  onPoint,
  onChange,
}: {
  db: Db;
  table: Table;
  view: SchemaView;
  steps: ReactNode;
  look: number;
  onLook: (look: number) => void;
  at: string | null;
  onPoint: (id: string | null) => void;
  /** Turns a change on or off, when you can change it here. */
  onChange?: (edit: SchemaEdit) => void;
}) {
  const { id: table, name } = shape;
  const { branch } = useStudio();
  const links = db.links.filter((l) => l.from === table || l.to === table).length;
  // without a change there's nothing it would do
  const now = look === PLAN && !steps ? CODE : look;
  const before = was?.tables.find((t) => t.id === table);
  return (
    <Pane
      label={`More about ${name}`}
      className="sfc"
      views={[
        was ? `Difference with ${was.branch || 'main'}` : 'In your code',
        'Who may do what',
        <>
          Links<small>{links}</small>
        </>,
        ...(steps
          ? [
              <>
                What it would do<small>{plan.length}</small>
              </>,
            ]
          : []),
      ]}
      value={now}
      onPick={onLook}
      note={
        locked
          ? 'This branch waits for your answer, so nothing in it changes until you give one.'
          : branch
            ? own.length
              ? `${plural(own.length, 'change')} in ${branch}`
              : `Nothing is different in ${branch} yet`
            : 'Your schema is in your code, so main only shows it. Make a branch to try a change here.'
      }
      actions={now === RULES && onChange && <AddLimit edits={edits} table={table} onAdd={onChange} />}
    >
      {now === CODE ? (
        <Sketch
          label={`${name} in Rust`}
          lines={before ? difference(asRust(before), asRust(shape)) : asRust(shape)}
          at={at}
          onPoint={onPoint}
        />
      ) : now === RULES ? (
        <Scroll className="sfs">
          <ul className="sub srl">
            {rules[table].map(({ verb, who, code }) => (
              <li key={verb}>
                <b>{verb}</b>
                <span className={code ? undefined : 'mu'}>{who}</span>
                <code>{code ? <Coloured text={code} language="rules" /> : 'no rule, so it’s closed'}</code>
              </li>
            ))}
            {limitsOf(edits, table).map((id) => {
              const mine = hasEdit(own, table, 'limit', id);
              return (
                <li key={id} className={names(mine && 'new')}>
                  <b>limit</b>
                  <span>
                    {LIMITS[id].name}
                    <small>{LIMITS[id].about}</small>
                  </span>
                  <code>
                    <Coloured text={LIMITS[id].code(shape)} language="rules" />
                  </code>
                  {mine && onChange && (
                    <IconButton
                      of="close"
                      label={`Take off: ${LIMITS[id].name}`}
                      tip="Take it off"
                      onClick={() => onChange({ table, kind: 'limit', id })}
                    />
                  )}
                </li>
              );
            })}
          </ul>
        </Scroll>
      ) : now === LINKS ? (
        <Scroll className="sfs">
          <Links db={db} table={shape} />
        </Scroll>
      ) : (
        <Scroll className="sfs">{steps}</Scroll>
      )}
    </Pane>
  );
}

const limitsOf = (edits: SchemaEdit[], table: string) => [
  ...new Set(editsOf(edits, table, 'limit').map((e) => e.id)),
];

/** The limits a table doesn't have yet. */
function AddLimit({
  edits,
  table,
  onAdd,
}: {
  edits: SchemaEdit[];
  table: string;
  onAdd: (edit: SchemaEdit) => void;
}) {
  const has = limitsOf(edits, table);
  const more = Object.entries(LIMITS).filter(([id]) => !has.includes(id));
  if (!more.length) return null;
  return (
    <Pop
      className="lmp sub"
      label="Add a limit"
      tip="A branch can hide more than its parent, and never less"
      summary={
        <>
          <Sign of="add" />
          <span>Add a limit</span>
        </>
      }
    >
      <ul>
        {more.map(([id, { name, about }]) => (
          <li key={id}>
            <button type="button" onClick={() => onAdd({ table, kind: 'limit', id })}>
              {name}
              <small>{about}</small>
            </button>
          </li>
        ))}
      </ul>
    </Pop>
  );
}

/** Lines of code with their numbers. What's new has a plus, and what's gone a minus and no number. */
function Sketch({
  label,
  lines,
  at,
  onPoint,
}: {
  label: string;
  lines: CodeLine[];
  at: string | null;
  onPoint: (id: string | null) => void;
}) {
  let number = 0;
  return (
    <Scroll className="sco" role="group" aria-label={label} tabIndex={0}>
      <pre>
        {lines.map(({ text, id, mark }, i) => (
          <span
            key={i}
            className={names(mark === '+' && 'new', mark === '-' && 'old', !!id && id === at && 'hot')}
            onPointerEnter={() => onPoint(id ?? null)}
            onPointerLeave={() => onPoint(null)}
          >
            <i>{mark === '-' ? '' : ++number}</i>
            <u>{mark}</u>
            <code>
              <Coloured text={text} language="rust" />
            </code>
          </span>
        ))}
      </pre>
    </Scroll>
  );
}

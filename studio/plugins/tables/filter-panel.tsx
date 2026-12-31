'use client';

import {
  Coloured,
  flip,
  IconButton,
  num,
  Select,
  Sign,
  useGoTo,
  useHasPage,
  useStudio,
  type Option,
} from '@lotaki/studio/ui';
import { useEffect, useRef, useState, type CSSProperties, type ReactNode } from 'react';
import { useDb, useHold } from './db';
import {
  asDql,
  countRules,
  EVERYTHING,
  fieldAt,
  filterFields,
  isGroup,
  joined,
  lastId,
  newRule,
  opsOf,
  type Group,
  type Rule,
} from './filter';
import { fieldIcon, inputOf, type Column } from './share';

/** The filter with one of its parts changed, or taken out. */
function put(group: Group, id: number, part: Rule | Group | null): Group {
  if (group.id === id) return part as Group;
  return {
    ...group,
    rules: group.rules.flatMap((r) => {
      if (r.id === id) return part ?? [];
      return isGroup(r) ? put(r, id, part) : r;
    }),
  };
}

/** Conditions on any column, on the rows it links to and on how many link to it, with the query they make. */
export function FilterPanel({
  table,
  filter,
  onChange,
  choices,
  start,
  sort,
  extra,
}: {
  table: string;
  filter: Group;
  onChange: (filter: Group) => void;
  /** Every column with choices, and how many rows have each one. */
  choices: { field: Column; counts: Map<string, number>; flip: (choice: string) => void }[];
  /** The condition to fill in first. */
  start: number | null;
  sort?: { id: string; desc: boolean };
  /** What else decides which rows you see, which isn't in the query. */
  extra: string[];
}) {
  const db = useDb();
  const { say } = useStudio();
  const hasQueries = useHasPage('queries');
  const goTo = useGoTo();
  // the rows and the numbers stay as they are while you choose
  useHold();
  const box = useRef<HTMLDivElement>(null);
  /** What gets the focus after a press: a new condition, or the button to add one. */
  const next = useRef<string | null>(
    start === null ? null : `[data-rule="${start}"] .fvs :is(input, button)`,
  );
  useEffect(() => {
    if (!next.current) return;
    box.current!.querySelector<HTMLElement>(next.current)!.focus();
    next.current = null;
  });
  const [copied, setCopied] = useState(false);
  const change = (id: number, part: Rule | Group | null) => {
    if (!part) next.current = '.fadd';
    onChange(put(filter, id, part));
  };
  const add = (to: Group, group: boolean) => {
    const id = lastId(filter) + 1;
    const rule = newRule(db, table, group ? id + 1 : id);
    next.current = `[data-rule="${rule.id}"] .slt`;
    onChange(put(filter, to.id, { ...to, rules: [...to.rules, group ? { id, any: true, rules: [rule] } : rule] }));
  };
  const { text, left } = asDql(db, table, joined(filter), sort);
  const missing = [...left, ...extra];

  /** What goes in front of a part: the first word, or how it goes together with the one before it. */
  const word = (g: Group, i: number) => {
    if (!i) return <span className="fwd">where</span>;
    if (i > 1) return <span className="fwd">{g.any ? 'or' : 'and'}</span>;
    return (
      <Select
        className="fwd"
        label="How these go together"
        value={g.any ? 'or' : 'and'}
        groups={[
          {
            options: [
              { value: 'and', name: 'and', note: 'every one is true' },
              { value: 'or', name: 'or', note: 'at least one is' },
            ],
          },
        ]}
        onPick={(to) => change(g.id, { ...g, any: to === 'or' })}
      />
    );
  };
  const part = (g: Group, inside: boolean) => (
    <div className="fgr" role="group" aria-label={inside ? 'Conditions together' : 'Conditions'}>
      {g.rules.map((r, i) => (
        <div className={isGroup(r) ? 'frw grp' : 'frw'} key={r.id}>
          {word(g, i)}
          {isGroup(r) ? (
            part(r, true)
          ) : (
            <Condition table={table} rule={r} onChange={(to) => change(r.id, to)} />
          )}
          <IconButton
            of="close"
            label={
              isGroup(r)
                ? 'Remove these conditions'
                : `Remove the condition on ${fieldAt(db, table, r.path).name}`
            }
            tip="Remove"
            onClick={() => change(r.id, null)}
          />
        </div>
      ))}
      <div className="fga">
        <button className="lk fadd" type="button" onClick={() => add(g, false)}>
          <Sign of="add" />
          Add a condition
        </button>
        {!inside && (
          <>
            <button className="lk" type="button" onClick={() => add(g, true)}>
              <Sign of="add" />
              Add a group
            </button>
            {countRules(joined(filter)) > 0 && (
              <button
                className="lk clr"
                type="button"
                onClick={() => {
                  next.current = '.fadd';
                  onChange(EVERYTHING);
                }}
              >
                Clear
              </button>
            )}
          </>
        )}
      </div>
    </div>
  );

  return (
    <div className="fpn" ref={box}>
      {choices.length > 0 && (
        <div className="fpk">
          {choices.map(({ field, counts, flip }) => (
            <div key={field.id} role="group" aria-label={field.name}>
              <span>{field.name}</span>
              <div>
                {Object.entries(field.choices!).map(([choice, color]) => (
                  <Chip
                    key={choice}
                    color={color}
                    on={!!filter.picks?.[field.id]?.includes(choice)}
                    onFlip={() => flip(choice)}
                  >
                    {choice} <small>{num(counts.get(choice) ?? 0)}</small>
                  </Chip>
                ))}
              </div>
            </div>
          ))}
        </div>
      )}
      {part(filter, false)}
      <div className="fdq" role="group" aria-label="As a query">
        <pre>
          <Coloured text={text} language="dql" />
        </pre>
        <IconButton
          of={copied ? 'yes' : 'copy'}
          label={copied ? 'Copied the query' : 'Copy the query'}
          tip={copied ? 'Copied' : 'Copy'}
          onBlur={() => setCopied(false)}
          onClick={() =>
            navigator.clipboard.writeText(text).then(
              () => {
                setCopied(true);
                say('Copied the query.');
              },
              () => say("Your browser didn't allow copying.", 'error'),
            )
          }
        />
        {hasQueries && (
          <IconButton
            of="queries"
            label="Open it in Queries"
            tip="Go on in Queries"
            onClick={() => goTo('queries', ['new', text])}
          />
        )}
        {missing.length > 0 && (
          <p>Not in the query, because the wording isn&apos;t settled yet: {missing.join(', ')}.</p>
        )}
      </div>
    </div>
  );
}

function Condition({
  table,
  rule,
  onChange,
}: {
  table: string;
  rule: Rule;
  onChange: (rule: Rule) => void;
}) {
  const db = useDb();
  const { field, name } = fieldAt(db, table, rule.path);
  const ops = opsOf(db, table, rule.path);
  const { takes } = ops[rule.op];
  return (
    <div className={takes === 'list' ? 'fru many' : 'fru'} data-rule={rule.id}>
      <Select
        label="Column"
        value={rule.path}
        groups={filterFields(db, table).map(([title, fields]) => ({
          title,
          options: fields.map((f) => ({
            value: f.path,
            name: f.name,
            of: fieldIcon(f.field),
          })),
        }))}
        onPick={(path) => onChange(newRule(db, table, rule.id, path))}
      />
      <Select
        label={`How ${name} compares`}
        value={rule.op}
        groups={[{ options: Object.entries(ops).map(([value, op]) => ({ value, name: op.name })) }]}
        onPick={(op) => {
          // what you filled in stays when the new one takes the same thing
          const values =
            ops[op].takes === takes || (takes === 'one' && ops[op].takes === 'two')
              ? rule.values
              : [];
          onChange({ ...rule, op, values: ops[op].takes === 'days' ? ['7'] : values });
        }}
      />
      <div className="fvs">
        <Values
          field={field}
          takes={takes}
          name={name}
          values={rule.values}
          table={table}
          onChange={(values) => onChange({ ...rule, values })}
        />
      </div>
    </div>
  );
}

/** One choice you can tick, in its own color. */
const Chip = ({
  color,
  on,
  onFlip,
  children,
}: {
  color: string;
  on: boolean;
  onFlip: () => void;
  children: ReactNode;
}) => (
  <button
    type="button"
    className="fch cho"
    style={{ '--c': color } as CSSProperties}
    aria-pressed={on}
    onClick={onFlip}
  >
    {children}
  </button>
);

function Values({
  table,
  field,
  takes,
  name,
  values,
  onChange,
}: {
  table: string;
  field: Column;
  takes: 'one' | 'two' | 'list' | 'days' | 'none';
  name: string;
  values: string[];
  onChange: (values: string[]) => void;
}) {
  const db = useDb();
  if (takes === 'none') return null;
  if (takes === 'list')
    return Object.entries(field.choices!).map(([choice, color]) => (
      <Chip
        key={choice}
        color={color}
        on={values.includes(choice)}
        onFlip={() => onChange(flip(values, choice))}
      >
        {choice}
      </Chip>
    ));
  if (field.to || field.kind === 'set') {
    const words = new Set(db.rowsOf(table).flatMap((r) => String(r[field.id]).split(', ')));
    const options: Option[] = field.to
      ? db.toPick(field.to)
      : [...words].toSorted().map((name) => ({ value: name, name }));
    return (
      <Select
        label={name}
        value={values[0] ?? ''}
        groups={[{ options }]}
        onPick={(to) => onChange([to])}
      />
    );
  }
  const input = (i: number, label: string) => (
    <input
      key={i}
      type={takes === 'days' ? 'number' : inputOf(field)}
      aria-label={label}
      min={takes === 'days' ? 1 : undefined}
      step={field.kind === 'money' ? 'any' : undefined}
      value={values[i] ?? ''}
      autoComplete="off"
      onChange={(e) => onChange(i ? [values[0] ?? '', e.target.value] : [e.target.value, ...values.slice(1)])}
    />
  );
  if (takes === 'two')
    return (
      <>
        {input(0, `${name}, from`)}
        <span>and</span>
        {input(1, `${name}, up to`)}
      </>
    );
  return (
    <>
      {input(0, name)}
      {takes === 'days' && <span>days</span>}
    </>
  );
}

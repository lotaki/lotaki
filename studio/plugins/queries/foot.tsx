'use client';

import { Select, TextField, Toggle, useAsk } from '@lotaki/studio/ui';
import { Db, inputOf, inSchema, type Column } from '@lotaki/studio/plugins/tables/share';
import type { OpenQuery } from './sheet';

/** Under the text: the name of a new one, what goes in for each $name, and whether it may write. */
export const QueryFoot = ({ q }: { q: OpenQuery }) => (
  <div className="qpr">
    {q.isNew && (
      <div className="qnm">
        <TextField
          id="query-name"
          label="Name"
          quiet
          value={q.typed}
          placeholder="name_it"
          aria-invalid={q.clash}
          aria-describedby="query-clash"
          onChange={(e) => q.nameIt(e.target.value)}
        />
        <p id="query-clash" role="status">
          {q.clash && 'That name is taken.'}
        </p>
      </div>
    )}
    {q.wanted.map(({ name, field }) => (
      <Parameter
        key={name}
        name={name}
        column={field}
        value={q.params[name] ?? ''}
        onChange={(value) => q.edit({ params: { ...q.params, [name]: value } })}
      />
    ))}
    <span
      className="qmy"
      data-tip={q.writes ? 'Whoever may use it can change rows with it' : 'Off, so handing it out is safe'}
    >
      <Toggle name="It may write" checked={q.writes} onChange={(writes) => q.edit({ writes })} />
    </span>
  </div>
);

/** What goes in for $name. What it's compared to says how you fill it in. */
function Parameter({
  name,
  column,
  value,
  onChange,
}: {
  name: string;
  column?: Column;
  value: string;
  onChange: (value: string) => void;
}) {
  const id = `parameter-${name}`;
  const pick = { label: `$${name}`, value, onPick: onChange };
  const picks = column?.to || column?.choices;
  return (
    <div className="qpa">
      {picks ? <span>${name}</span> : <label htmlFor={id}>${name}</label>}
      {column?.to ? (
        <RowSelect table={column.to} {...pick} />
      ) : column?.choices ? (
        <Select
          {...pick}
          groups={[
            {
              options: Object.entries(column.choices).map(([c, color]) => ({
                value: inSchema(c),
                name: c,
                color,
              })),
            },
          ]}
        />
      ) : (
        <input
          id={id}
          type={column ? inputOf(column) : 'text'}
          value={value}
          autoComplete="off"
          onChange={(e) => onChange(e.target.value)}
        />
      )}
    </div>
  );
}

/** Picks a row by what it's called. */
function RowSelect({
  table,
  ...select
}: {
  table: string;
  label: string;
  value: string;
  onPick: (key: string) => void;
}) {
  const now = useAsk('tables', (s) => s.read(table), [table]);
  const options = now.state === 'ready' ? new Db(now.value).toPick(table) : [];
  return <Select {...select} groups={[{ options }]} />;
}

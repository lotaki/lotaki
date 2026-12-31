'use client';

import { cleaned, Field, Select, TextField } from '@lotaki/studio/ui';
import type { Column } from '@lotaki/studio/plugins/tables/share';
import { useState } from 'react';
import { NEW_TYPES, TYPES } from './types';

const CHOICE_PAPER = ['#86d3c6', '#e9cf98', '#a9bfe0', '#f0a08a', '#c9a3e6', '#a3a3a9'];
/** The most letters in a name. */
const LONGEST = 24;

export function NewColumn({
  whyNot,
  onAdd,
}: {
  /** Why it can't have a name, if it can't. */
  whyNot: (id: string) => string;
  onAdd: (column: Column) => void;
}) {
  const [typed, setTyped] = useState('');
  const [kind, setKind] = useState('text');
  const [choices, setChoices] = useState('');
  const id = typed.replace(/_$/, '');
  const why = whyNot(id);
  const words = [...new Set(choices.split(',').map((w) => w.trim()).filter(Boolean))];
  const ready = id && !why && (kind !== 'choice' || words.length > 1);
  return (
    <form
      className="ncl"
      onSubmit={(e) => {
        e.preventDefault();
        const paper = (w: string, i: number) => [w, CHOICE_PAPER[i % CHOICE_PAPER.length]];
        onAdd({
          id,
          name: id[0].toUpperCase() + id.slice(1).replaceAll('_', ' '),
          kind,
          width: 150,
          edit: true,
          ...(kind === 'choice' && { choices: Object.fromEntries(words.map(paper)) }),
        });
      }}
    >
      <TextField
        id="column-name"
        label="Name"
        value={typed}
        placeholder="follow_up"
        autoFocus
        aria-invalid={!!why}
        onChange={(e) => setTyped(cleaned(e.target.value, LONGEST))}
      />
      <Field label="Kind">
        <Select
          label="Kind"
          value={kind}
          groups={[{ options: NEW_TYPES.map((t) => ({ value: t, name: TYPES[t], of: t })) }]}
          onPick={setKind}
        />
      </Field>
      {kind === 'choice' && (
        <TextField
          id="column-choices"
          label="Choices, with a comma between them"
          value={choices}
          placeholder="Low, Normal, High"
          onChange={(e) => setChoices(e.target.value)}
        />
      )}
      <button className="btn go" type="submit" disabled={!ready}>
        Add it
      </button>
      {why && <p role="status">{why}</p>}
    </form>
  );
}

'use client';

import { Select, useStudio } from '@lotaki/studio/ui';
import { useEffect, useRef, useState, type ComponentProps, type KeyboardEvent } from 'react';
import { useDb, useHold } from './db';
import { KeyTags as Tags, Value as Piece } from './pieces';
import { typedAs, type Column, type Value as Kept } from './share';

/** One value of the moment that's on screen. */
export const Value = (props: Omit<ComponentProps<typeof Piece>, 'db'>) => <Piece db={useDb()} {...props} />;
export const KeyTags = (props: Omit<ComponentProps<typeof Tags>, 'db'>) => <Tags db={useDb()} {...props} />;

/** Where to go once it's done: to the field before this one, the one after it, or nowhere. */
export type Step = -1 | 0 | 1;

/**
 * A field you can type in or pick from. It's saved when you leave it or press Enter. `long` gives text as
 * many lines as it needs, and with `steps` Tab goes on to the next field.
 */
export function Editor({
  column,
  value,
  label,
  long,
  steps,
  onSave,
  onCancel,
}: {
  column: Column;
  value: Kept;
  label: string;
  long?: boolean;
  steps?: boolean;
  onSave: (value: Kept, then: Step) => void;
  onCancel: (then: Step) => void;
}) {
  useHold();
  const db = useDb();
  const { say } = useStudio();
  const input = useRef<HTMLInputElement & HTMLTextAreaElement>(null);
  /** What it said when it opened. A field can show a value in its own way. */
  const first = useRef('');
  const [wrong, setWrong] = useState(false);
  const end = (then: Step) => {
    const { value: typed, validity } = input.current!;
    if (typed === first.current && !validity.badInput) return onCancel(then);
    const read = validity.badInput ? { wrong: 'That date is not finished.' } : typedAs(column, typed);
    if ('wrong' in read) {
      setWrong(true);
      return say(read.wrong, 'error');
    }
    if (read.value === (value ?? null)) onCancel(then);
    else onSave(read.value, then);
  };
  useEffect(() => {
    // the list of choices takes the focus itself
    if (!input.current) return;
    first.current = input.current.value;
    input.current.focus();
    if (column.kind !== 'date') input.current.select();
  }, []);
  if (column.choices || column.to) {
    const options = column.to
      ? db.toPick(column.to)
      : Object.entries(column.choices!).map(([c, color]) => ({ value: c, name: c, color }));
    // only a link that has a word for it can be empty
    const none = column.none ? [{ value: '', name: column.none }] : [];
    return (
      <Select
        className="ed"
        label={label}
        value={String(value ?? '')}
        empty="Empty"
        groups={[{ options: [...none, ...options] }]}
        startOpen
        onPick={(to) => (to === (value ?? '') ? onCancel(0) : onSave(to || null, 0))}
        onClose={() => onCancel(0)}
      />
    );
  }
  const field = {
    ref: input,
    className: 'ed',
    'aria-label': label,
    'aria-invalid': wrong || undefined,
    defaultValue: String(value ?? ''),
    maxLength: 4000,
    autoComplete: 'off',
    onInput: () => setWrong(false),
    onBlur: () => end(0),
    onKeyDown: (e: KeyboardEvent) => {
      e.stopPropagation();
      if (e.key === 'Escape') {
        e.preventDefault();
        onCancel(0);
      } else if (e.key === 'Enter' && !e.shiftKey) {
        e.preventDefault();
        end(0);
      } else if (e.key === 'Tab' && steps) {
        e.preventDefault();
        end(e.shiftKey ? -1 : 1);
      }
    },
  };
  if (long && column.kind === 'text') return <textarea rows={1} {...field} />;
  return (
    <input
      type={column.kind === 'date' ? 'date' : 'text'}
      inputMode={column.kind === 'money' ? 'decimal' : undefined}
      {...field}
    />
  );
}

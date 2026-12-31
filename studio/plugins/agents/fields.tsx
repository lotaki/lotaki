'use client';

import { names, Scroll, Select, Sign, Table, type Option } from '@lotaki/studio/ui';
import { useState, type ComponentProps, type MouseEvent, type ReactNode } from 'react';
import { flushSync } from 'react-dom';

/* What a setting of an agent is made of. */

export const Section = ({
  title,
  note,
  children,
}: {
  title: ReactNode;
  note?: ReactNode;
  children: ReactNode;
}) => (
  <section className="se">
    <h3>{title}</h3>
    {note && <p>{note}</p>}
    {children}
  </section>
);

/** One setting with its name next to it. With an `id` that's the name of the field. */
export const Row = ({
  id,
  label,
  help,
  children,
}: {
  id?: string;
  label: string;
  help?: ReactNode;
  children: ReactNode;
}) => (
  <div className="rw">
    {id ? (
      <label className="lb" htmlFor={id}>
        {label}
      </label>
    ) : (
      <span className="lb">{label}</span>
    )}
    <div>
      {children}
      {help && <small>{help}</small>}
    </div>
  </div>
);

/** One choice out of a few. */
export const Choose = ({
  options,
  ...rest
}: { options: Option[] } & Omit<ComponentProps<typeof Select>, 'groups'>) => (
  <div className="fl">
    <Select {...rest} groups={[{ options }]} />
  </div>
);

/** Adds something that isn't there yet. With nothing left to add it's gone. */
export const Add = ({
  label,
  options,
  onPick,
}: {
  label: string;
  options: Option[];
  onPick: (value: string) => void;
}) =>
  options.length > 0 && (
    <div className="ad">
      <Sign of="add" />
      <Select label={label} value="" empty={label} groups={[{ options }]} onPick={onPick} />
    </div>
  );
/** Takes something out. The button goes with it, so the focus goes to the one that adds. */
export const takeOut = (e: MouseEvent, change: () => void) => {
  const box = e.currentTarget.closest('.se')!;
  flushSync(change);
  box.querySelector<HTMLElement>('.ad button')!.focus({ preventScroll: true });
};

/** A number with its unit. It's kept while you type, as long as it's in the range. */
export function NumberField({
  id,
  label,
  unit,
  range: [least, most, step],
  value,
  onChange,
}: {
  id: string;
  /** Only when nothing around it says what it is. */
  label?: string;
  unit?: string;
  range: [least: number, most: number, step: number];
  value: number;
  onChange: (value: number) => void;
}) {
  const [typed, setTyped] = useState<string | null>(null);
  const read = (words: string) => {
    const n = Number(words);
    return words.trim() && Number.isFinite(n) ? Math.round(n / step) * step : null;
  };
  const fits = (n: number | null) => n !== null && n >= least && n <= most;
  const settle = () => {
    const n = read(typed ?? '');
    if (n !== null && !fits(n)) onChange(Math.min(most, Math.max(least, n)));
    setTyped(null);
  };
  return (
    <div className="fl nm">
      <input
        id={id}
        aria-label={label}
        inputMode="decimal"
        autoComplete="off"
        value={typed ?? value}
        aria-invalid={typed !== null && !fits(read(typed))}
        onChange={(e) => {
          setTyped(e.target.value);
          const n = read(e.target.value);
          if (fits(n)) onChange(n!);
        }}
        onKeyDown={(e) => e.key === 'Enter' && settle()}
        onBlur={settle}
      />
      {unit && <i>{unit}</i>}
    </div>
  );
}

/** A tick without words next to it, for in a table. */
export const Tick = ({
  label,
  ...input
}: { label: string } & Pick<ComponentProps<'input'>, 'id' | 'checked' | 'disabled' | 'onChange'>) => (
  <label className="tk">
    <input type="checkbox" {...input} />
    <span className="sr">{label}</span>
  </label>
);

/** One of a few, each with a line about it. */
export const Radio = ({
  name,
  title,
  note,
  ...input
}: { name: string; title: string; note: string } & Pick<
  ComponentProps<'input'>,
  'checked' | 'disabled' | 'onChange'
>) => (
  <label className="sw">
    <input type="radio" name={name} {...input} />
    <span>
      {title}
      <small>{note}</small>
    </span>
  </label>
);

/** A table of settings. */
export const Settings = ({
  label,
  className,
  ...table
}: { label: string } & ComponentProps<typeof Table>) => (
  <Scroll className={names('tb', className)} role="group" aria-label={label}>
    <Table {...table} />
  </Scroll>
);

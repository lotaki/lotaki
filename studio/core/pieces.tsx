'use client';

import { useContext, useEffect, useLayoutEffect, useRef, type ComponentProps, type CSSProperties, type ReactNode } from 'react';
import { StudioContext } from './context';
import { Sign, type Mood } from './icon';
import { Go, leads } from './route';
import { Scroll } from './scroll';
import type { Meaning } from './signs';
import { names } from './words';

/** The heading of a page: its name, a few words after it, and what you can do with all of it. */
export function Title({
  name,
  lead,
  children,
}: {
  name: string;
  /** Without it they're the ones of the page. */
  lead?: string;
  children?: ReactNode;
}) {
  const { page } = useContext(StudioContext);
  return (
    <div className="hd1">
      <h1>
        {name}
        <span> {lead ?? page!.lead}</span>
      </h1>
      {children}
    </div>
  );
}

/** A button with only an icon. Its name shows when you point at it, see tips.tsx. */
export const IconButton = ({
  of,
  label,
  tip = label,
  mood,
  className,
  children,
  ...rest
}: {
  of: Meaning;
  /** What a screen reader says, such as "Revoke billing". */
  label: string;
  /** What everybody else sees, when that can be shorter. */
  tip?: string;
  /** What's going on with it, which moves the lines of its icon. */
  mood?: Mood;
} & Omit<ComponentProps<'button'>, 'aria-label'>) => (
  <button type="button" aria-label={label} data-tip={tip} className={names('ib', className)} {...rest}>
    <Sign of={of} mood={mood} />
    {children}
  </button>
);

/** The same, for a link to a page. If that page isn't there for you, neither is this. */
export function IconGo({
  of,
  label,
  tip = label,
  className,
  ...rest
}: { of: Meaning; label: string; tip?: string } & Omit<ComponentProps<typeof Go>, 'aria-label' | 'children'>) {
  const { pages } = useContext(StudioContext);
  if (!leads(pages, rest.page)) return null;
  return (
    <Go aria-label={label} data-tip={tip} className={names('ib', className)} {...rest}>
      <Sign of={of} />
    </Go>
  );
}

/**
 * What a box under a button does: a press somewhere else closes it, and so does Escape, which also puts
 * the focus back on the button.
 */
export function useDetails() {
  const ref = useRef<HTMLDetailsElement>(null);
  useEffect(() => {
    const away = (e: PointerEvent) => {
      if (!ref.current!.contains(e.target as Node)) ref.current!.open = false;
    };
    addEventListener('pointerdown', away);
    return () => removeEventListener('pointerdown', away);
  }, []);
  const close = () => {
    ref.current!.open = false;
    ref.current!.querySelector('summary')!.focus();
  };
  const onKeyDown = (e: React.KeyboardEvent) => {
    if (e.key !== 'Escape' || !ref.current!.open) return;
    // what's around it can close with Escape too
    e.stopPropagation();
    close();
  };
  return { close, box: { ref, onKeyDown } };
}

/** A button with a box under it. */
export function Pop({
  label,
  tip = label,
  summary,
  className,
  onToggle,
  children,
}: {
  label: string;
  tip?: string;
  summary: ReactNode;
  className?: string;
  onToggle?: (open: boolean) => void;
  children: ReactNode;
}) {
  const { box } = useDetails();
  return (
    <details
      {...box}
      className={names('cl', className)}
      onToggle={(e) => {
        // where the button is, for a box that's wider than the room next to it
        e.currentTarget.style.setProperty('--x', `${e.currentTarget.offsetLeft}px`);
        onToggle?.(e.currentTarget.open);
      }}
    >
      <summary className="btn ib" aria-label={label} data-tip={tip}>
        {summary}
      </summary>
      <Scroll>{children}</Scroll>
    </details>
  );
}

/** A checkbox with words next to it. */
export const Toggle = ({
  id,
  name,
  note,
  checked,
  disabled,
  onChange,
}: {
  id?: string;
  name: ReactNode;
  note?: ReactNode;
  checked: boolean;
  disabled?: boolean;
  onChange: (on: boolean) => void;
}) => (
  <label className="sw">
    <input
      id={id}
      type="checkbox"
      checked={checked}
      disabled={disabled}
      onChange={(e) => onChange(e.target.checked)}
    />
    <span>
      {name}
      {note && <small>{note}</small>}
    </span>
  </label>
);

type RangeProps = {
  id: string;
  range: [min: number, max: number, step: number];
  value: number;
  /** The value in words, for a screen reader. */
  words: string;
  onChange: (value: number) => void;
};
const Range = ({ id, range: [min, max, step], value, words, onChange }: RangeProps) => (
  <input
    type="range"
    id={id}
    min={min}
    max={max}
    step={step}
    value={value}
    aria-valuetext={words}
    onChange={(e) => onChange(+e.target.value)}
  />
);

/** A slider with its value written out. */
export const Slider = ({
  label,
  format,
  ...range
}: {
  label: string;
  format: (value: number) => string;
} & Omit<RangeProps, 'words'>) => {
  const words = format(range.value);
  return (
    <div className="bud">
      <label htmlFor={range.id}>{label}</label>
      <Range {...range} words={words} />
      <output htmlFor={range.id} aria-live="off">
        {words}
      </output>
    </div>
  );
};

/** A slider over moments, with the one you're at as its name. It goes on top of a box. */
export const Moments = ({
  id,
  moments,
  value,
  onChange,
}: {
  id: string;
  /** What each one is called, the oldest first. */
  moments: string[];
  value: number;
  onChange: (i: number) => void;
}) => (
  <div className="scr">
    <label htmlFor={id}>{moments[value]}</label>
    <Range
      id={id}
      range={[0, moments.length - 1, 1]}
      value={value}
      words={moments[value]}
      onChange={onChange}
    />
  </div>
);

type ChoiceProps<T> = {
  label: string;
  options: T[];
  value: number;
  onPick: (i: number) => void;
  className?: string;
};
/** Buttons to pick one thing with. `draw` says what's in each. */
const Choice = <T,>({
  label,
  options,
  value,
  onPick,
  className,
  disabled,
  name,
  draw,
}: ChoiceProps<T> & {
  disabled?: (i: number) => boolean;
  /** What each is called, when `draw` has no words. */
  name?: (option: T) => string;
  draw: (option: T) => ReactNode;
}) => (
  <div className={className} role="group" aria-label={label}>
    {options.map((o, i) => (
      <button
        key={i}
        type="button"
        aria-label={name?.(o)}
        data-tip={name?.(o)}
        aria-pressed={i === value}
        disabled={disabled?.(i)}
        onClick={() => onPick(i)}
      >
        {draw(o)}
      </button>
    ))}
  </div>
);

/** Choices side by side. */
export const Segmented = ({
  className,
  ...rest
}: ChoiceProps<ReactNode> & { disabled?: (i: number) => boolean }) => (
  <Choice {...rest} className={names('sg', className)} draw={(o) => o} />
);

/** The same with an icon for each, for ways to look at something. */
export const IconChoice = (props: Omit<ChoiceProps<{ of: Meaning; name: string }>, 'className'>) => (
  <Choice {...props} className="sg ics" name={(o) => o.name} draw={(o) => <Sign of={o.of} />} />
);

/** What to look at in a part of the screen, as words in a row. The one you're at has a line under it. */
export function Views(props: Omit<ChoiceProps<ReactNode>, 'className'>) {
  const box = useRef<HTMLDivElement>(null);
  const { value } = props;
  // with more of them than there's room for, the one you're at is in view
  useLayoutEffect(() => {
    const row = box.current!;
    const { left, right } = row.getBoundingClientRect();
    const on = row.querySelector('[aria-pressed="true"]')?.getBoundingClientRect();
    if (on && (on.left < left || on.right > right)) row.scrollLeft += on.right - right + 24;
  }, [value]);
  return (
    <Scroll className="vwb" ref={box}>
      <Choice {...props} className="vws" draw={(o) => o} />
    </Scroll>
  );
}

/** The color of a note: green, red, yellow or gray. */
export type Tone = 'k' | 'n' | 'a' | 'mu';
export type PickItem = {
  name: ReactNode;
  /** A line under the name. */
  about?: ReactNode;
  note?: ReactNode;
  tone?: Tone;
};

/** A list to pick one thing from, with a word about each on the right. `bx` as the class puts a box around it. */
export const Picks = ({ className, ...rest }: ChoiceProps<PickItem>) => (
  <Choice
    {...rest}
    className={names('try', className)}
    draw={({ name, about, note, tone }) => (
      <>
        <span>
          {name}
          {about !== undefined && <small>{about}</small>}
        </span>
        {note !== undefined && <em className={tone}>{note}</em>}
      </>
    )}
  />
);

/** Turns following changes on and off. */
export const Live = ({
  on,
  tip,
  disabled,
  onChange,
}: {
  on: boolean;
  /** What a press does, or why it can't be on. */
  tip: string;
  disabled: boolean;
  onChange: (on: boolean) => void;
}) => (
  <IconButton
    of="live"
    className="btn lvb"
    label="Live"
    tip={tip}
    mood={on ? 'live' : undefined}
    aria-pressed={on}
    disabled={disabled}
    onClick={() => onChange(!on)}
  />
);

/** What was done, one step after another. */
export const Steps = ({ children }: { children: ReactNode }) => <ol className="tr">{children}</ol>;
export const Step = ({
  color,
  note,
  tone,
  children,
}: {
  color: string;
  /** On the right. */
  note?: ReactNode;
  tone?: Tone;
  children: ReactNode;
}) => (
  <li style={{ '--c': color } as CSSProperties}>
    <span>{children}</span>
    {note !== undefined && <em className={tone}>{note}</em>}
  </li>
);

/** The end of a box: a few words, and what you can do about them. */
export const Foot = ({
  className,
  actions,
  children,
}: {
  className?: string;
  actions?: ReactNode;
  children: ReactNode;
}) => (
  <div className={names('ft', className)}>
    {children}
    {actions && <span className="row">{actions}</span>}
  </div>
);

/** A button with a box that asks once more. Without `yes` it only says why you can't. */
export const Confirm = ({
  title,
  yes,
  children,
  ...pop
}: {
  title: string;
  yes?: { name: string; className?: string; do: () => void };
  children: ReactNode;
} & Pick<ComponentProps<typeof Pop>, 'label' | 'tip' | 'summary'>) => (
  <Pop {...pop} className="cfm">
    <h3>{title}</h3>
    <p>{children}</p>
    {yes && (
      <button className={names('btn', yes.className)} type="button" onClick={yes.do}>
        {yes.name}
      </button>
    )}
  </Pop>
);

/** Text with <b>, <i> and <u> in it, for code. Only for text you wrote, never for what someone typed. */
export const Marked = ({ text }: { text: string }) =>
  text.split(/(<b>.*?<\/b>|<i>.*?<\/i>|<u>.*?<\/u>)/s).map((part, i) => {
    const tag = /^<([biu])>(.*)<\/\1>$/s.exec(part);
    if (!tag) return part;
    const Tag = tag[1] as 'b' | 'i' | 'u';
    return <Tag key={i}>{tag[2]}</Tag>;
  });

/** Code you can scroll with the keyboard. */
export const Code = ({
  label,
  text,
  children,
  ...rest
}: { label: string; text?: string } & Omit<ComponentProps<'pre'>, 'aria-label'>) => (
  <pre tabIndex={0} role="group" aria-label={label} {...rest}>
    <code>{text === undefined ? children : <Marked text={text} />}</code>
  </pre>
);

type TableProps = {
  head: ReactNode[];
  rows: {
    key: string;
    cells: ReactNode[];
    /** What you can do with it, on the right. */
    action?: ReactNode;
    /** It doesn't work any more, so its name is crossed out. */
    off?: boolean;
    /** What else the line has, such as a class, or what to do when you point at it. */
    line?: ComponentProps<'tr'>;
  }[];
  /** `ids` when the first column is what things are called in code. */
  className?: string;
};

/** Only a table, for in a box with more than that. The box has the class `fg`. */
export const Table = ({ head, rows, className }: TableProps) => {
  const acts = rows.some((r) => r.action);
  return (
    <table className={names(className, acts && 'act')} role="table">
      <thead role="rowgroup">
        <tr role="row">
          {head.map((h, i) => (
            <th key={i} scope="col" role="columnheader">
              {h}
            </th>
          ))}
          {acts && (
            <th scope="col" role="columnheader">
              <span className="sr">Action</span>
            </th>
          )}
        </tr>
      </thead>
      <tbody role="rowgroup">
        {rows.map(({ key, cells, action, off, line }) => (
          <tr key={key} role="row" {...line}>
            {cells.map((cell, i) => (
              // a table that's laid out as something else isn't one to a screen reader any more
              <td key={i} role="cell" data-head={head[i]}>
                {off && !i ? <s>{cell}</s> : cell}
              </td>
            ))}
            {acts && <td role="cell">{action}</td>}
          </tr>
        ))}
      </tbody>
    </table>
  );
};

/** A table that scrolls sideways when it has to. */
export const Rows = ({ label, ...table }: { label: string } & TableProps) => (
  <Scroll className="fg win scx" role="group" aria-label={label} tabIndex={0}>
    <Table {...table} />
  </Scroll>
);

/** What something is, as names with a value each. */
export const Facts = ({ of, className }: { of: [name: string, value: ReactNode][]; className?: string }) => (
  <dl className={className}>
    {of.map(([name, value]) => (
      <div key={name}>
        <dt>{name}</dt>
        <dd>{value}</dd>
      </div>
    ))}
  </dl>
);

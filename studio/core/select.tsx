'use client';

import {
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type CSSProperties,
  type KeyboardEvent,
} from 'react';
import { Sign } from './icon';
import { useOutside } from './menu';
import { num } from './words';
import { Scroll } from './scroll';
import type { Meaning } from './signs';

export type Option = {
  value: string;
  name: string;
  /** Next to it, like the key of a row. You can search for it too. */
  note?: string;
  of?: Meaning;
  color?: string;
};
export type Options = { title?: string; options: Option[] }[];

/** How many it shows at first, and how many more each time you get to the end. */
const PAGE = 30;
/** Up to this many you can see at a glance, so there's no field to search in. */
const FEW = 7;

/** One choice out of a list. A long list has a field to search in, and shows a page at a time. */
export function Select({
  label,
  value,
  groups,
  empty = 'Pick one',
  className = '',
  startOpen = false,
  onPick,
  onClose,
}: {
  label: string;
  value: string;
  groups: Options;
  /** What it says when nothing is picked. */
  empty?: string;
  className?: string;
  startOpen?: boolean;
  onPick: (value: string) => void;
  /** It closed without a pick. */
  onClose?: () => void;
}) {
  const [open, setOpen] = useState(startOpen);
  const button = useRef<HTMLButtonElement>(null);
  const now = groups.flatMap((g) => g.options).find((o) => o.value === value);
  const close = (back: boolean) => {
    setOpen(false);
    if (back) button.current!.focus({ preventScroll: true });
  };
  return (
    <>
      <button
        type="button"
        className={`slt ${className}`.trim()}
        ref={button}
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-label={`${label}: ${now?.name ?? empty}`}
        onClick={() => setOpen(!open)}
        onKeyDown={(e) => {
          if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
          e.preventDefault();
          setOpen(true);
        }}
      >
        <span className={now ? undefined : 'none'}>{now?.name ?? empty}</span>
        <Sign of="choose" />
      </button>
      {open && (
        <List
          label={label}
          value={value}
          groups={groups}
          under={button}
          onPick={(to) => {
            close(true);
            onPick(to);
          }}
          onClose={(back) => {
            close(back);
            onClose?.();
          }}
        />
      )}
    </>
  );
}

function List({
  label,
  value,
  groups,
  under,
  onPick,
  onClose,
}: {
  label: string;
  value: string;
  groups: Options;
  under: { current: HTMLButtonElement | null };
  onPick: (value: string) => void;
  /** `back` is when the focus has to go back to the button. */
  onClose: (back: boolean) => void;
}) {
  const id = useId();
  const box = useRef<HTMLDivElement>(null);
  const [words, setWords] = useState('');
  const every = groups.flatMap((g) => g.options.map((o) => ({ ...o, title: g.title })));
  const searches = every.length > FEW;
  const found = every.filter((o) =>
    `${o.name} ${o.note ?? ''}`.toLowerCase().includes(words.toLowerCase()),
  );
  const [at, setAt] = useState(() => Math.max(0, every.findIndex((o) => o.value === value)));
  const [count, setCount] = useState(PAGE);
  // the one you're at always shows, with some after it
  const shown = found.slice(0, Math.max(count, at + PAGE / 2));

  const [place, setPlace] = useState<CSSProperties>({});
  useLayoutEffect(() => {
    const list = box.current!;
    const button = under.current!.getBoundingClientRect();
    list.showPopover();
    const { width, height } = list.getBoundingClientRect();
    const wide = Math.max(width, button.width);
    // under its button, or over it when there's no room
    const fits = button.bottom + 4 + height < innerHeight - 8;
    setPlace({
      minWidth: wide,
      left: Math.max(8, Math.min(button.left, innerWidth - wide - 8)),
      ...(fits ? { top: button.bottom + 4 } : { bottom: innerHeight - button.top + 4 }),
    });
    list.querySelector<HTMLElement>('[data-focus]')!.focus({ preventScroll: true });
  }, [under]);
  useOutside(box, (e) => {
    // a press on its own button closes it there
    if (!(e.target instanceof Node && under.current!.contains(e.target))) onClose(false);
  });
  // the one you're at stays in view, but a list you scroll with the wheel stays where it is
  const moved = useRef(true);
  useEffect(() => {
    if (!moved.current) return;
    moved.current = false;
    box.current!.querySelector('.at')?.scrollIntoView({ block: 'nearest' });
  });

  const move = (to: number) => {
    moved.current = true;
    setAt(Math.max(0, Math.min(found.length - 1, to)));
  };
  const onKey = (e: KeyboardEvent) => {
    // what's around it listens to the same keys
    e.stopPropagation();
    const steps: Record<string, () => void> = {
      ArrowDown: () => move(at + 1),
      ArrowUp: () => move(at - 1),
      PageDown: () => move(at + 7),
      PageUp: () => move(at - 7),
      Enter: () => found[at] && onPick(found[at].value),
      Escape: () => onClose(true),
      // the browser goes on from the button
      Tab: () => onClose(true),
    };
    const step = steps[e.key];
    if (step) {
      if (e.key !== 'Tab') e.preventDefault();
      return step();
    }
    if (searches || e.key.length > 1) return;
    e.preventDefault();
    if (e.key === ' ') return steps.Enter();
    const starts = (o: Option) => o.name.toLowerCase().startsWith(e.key.toLowerCase());
    const next = found.findIndex((o, i) => i > at && starts(o));
    move(next < 0 ? Math.max(found.findIndex(starts), 0) : next);
  };
  const focus = {
    'data-focus': true,
    'aria-label': label,
    'aria-activedescendant': found[at] && `${id}-${at}`,
  };

  return (
    <div
      className="pkr"
      popover="manual"
      ref={box}
      style={place}
      onKeyDown={onKey}
      onClick={(e) => e.stopPropagation()}
      onDoubleClick={(e) => e.stopPropagation()}
      onContextMenu={(e) => e.stopPropagation()}
    >
      {searches && (
        <div className="pks">
          <Sign of="find" />
          <input
            {...focus}
            type="text"
            role="combobox"
            aria-expanded="true"
            aria-controls={id}
            aria-autocomplete="list"
            placeholder="Search"
            autoComplete="off"
            value={words}
            onChange={(e) => {
              setWords(e.target.value);
              setCount(PAGE);
              move(0);
            }}
          />
        </div>
      )}
      <Scroll
        className="pkl"
        role="listbox"
        id={id}
        {...(searches ? { 'aria-label': label } : { ...focus, tabIndex: 0 })}
        onScroll={({ currentTarget: e }) => {
          if (e.scrollTop + e.clientHeight > e.scrollHeight - 80) setCount(shown.length + PAGE);
        }}
      >
        {shown.map((o, i) => (
          <div key={o.value} role="presentation">
            {o.title && o.title !== shown[i - 1]?.title && <h3 role="presentation">{o.title}</h3>}
            <div
              id={`${id}-${i}`}
              role="option"
              className={i === at ? 'pko at' : 'pko'}
              aria-selected={o.value === value}
              data-value={o.value}
              onPointerMove={() => setAt(i)}
              onClick={() => onPick(o.value)}
            >
              {o.of && <Sign of={o.of} />}
              <span
                className={o.color ? 'cho' : undefined}
                style={o.color ? ({ '--c': o.color } as CSSProperties) : undefined}
              >
                {o.name}
              </span>
              {o.note && <code>{o.note}</code>}
              {o.value === value && <Sign of="yes" />}
            </div>
          </div>
        ))}
      </Scroll>
      {searches && (
        <p role="status">
          {!found.length
            ? `Nothing matches "${words}".`
            : shown.length < found.length
              ? `${num(shown.length)} of ${num(found.length)}. Scroll for more.`
              : words && `${num(found.length)} of ${num(every.length)}`}
        </p>
      )}
    </div>
  );
}

'use client';

import { useContext, useLayoutEffect, useRef, useState, type ComponentProps, type ReactNode } from 'react';
import { StudioContext } from './context';
import { Sign } from './icon';
import { IconButton, Picks } from './pieces';
import { Go, useGoTo, useRest } from './route';
import { Scroll, useInView } from './scroll';
import type { Meaning } from './signs';
import { useSize } from './size';
import { names } from './words';

/*
 * What a screen with a list and the thing you opened is made of: the list and its search field, the
 * headings over what's open, and the fields to change it.
 */

/* ---------- fields ---------- */

/** A field with its name over it. Without an `id` what's in it has a name of its own, such as a Select. */
export const Field = ({
  id,
  label,
  quiet,
  children,
}: {
  id?: string;
  label: string;
  /** Only a screen reader says the name, because what's around it is clear enough. */
  quiet?: boolean;
  children: ReactNode;
}) => (
  <div className="fl">
    {id ? (
      <label className={names(quiet && 'sr')} htmlFor={id}>
        {label}
      </label>
    ) : (
      <span>{label}</span>
    )}
    {children}
  </div>
);

/** A field to type a line in. What you put in it goes under the line. */
export const TextField = ({
  label,
  quiet,
  children,
  ...input
}: { id: string; label: string; quiet?: boolean } & ComponentProps<'input'>) => (
  <Field id={input.id} label={label} quiet={quiet}>
    <input autoComplete="off" {...input} />
    {children}
  </Field>
);

type FindProps = {
  id: string;
  label: string;
  /** What the empty field says, when that isn't its name. */
  placeholder?: string;
  words: string;
  onWords: (words: string) => void;
  onEnter?: () => void;
};
/** A field to find something with. */
export const Find = ({
  low,
  id,
  label,
  placeholder = label,
  words,
  onWords,
  onEnter,
}: FindProps & {
  /** As low as the buttons next to it. */
  low?: boolean;
}) => (
  <div className={names('fl in1', low && 'low')}>
    <label className="sr" htmlFor={id}>
      {label}
    </label>
    <Sign of="find" />
    <input
      id={id}
      type="search"
      placeholder={placeholder}
      value={words}
      autoComplete="off"
      onChange={(e) => onWords(e.target.value)}
      onKeyDown={(e) => {
        if (e.key === 'Enter') onEnter?.();
      }}
    />
  </div>
);
/** What you typed to find something: `typed` is what to look for, and `field` is for Find or a DeckList. */
export function useFind(id: string, label: string, placeholder?: string) {
  const [words, onWords] = useState('');
  return {
    typed: words.trim().toLowerCase(),
    clear: () => onWords(''),
    field: { id, label, placeholder, words, onWords },
  };
}

/* ---------- a list, and what's open ---------- */

/** What there's room for. A phone has the list, and then what you opened from it. */
export function useRoom(): 'both' | 'list' | 'open' {
  const phone = useSize() === 'phone';
  const [open] = useRest();
  if (!phone) return 'both';
  return open ? 'open' : 'list';
}

/**
 * A list, and what's open. On a phone you see one of them at a time, with a link back to the list. The
 * list is only hidden then, so it keeps what you typed and where you were in it.
 */
export function Beside({
  className,
  list,
  back,
  up,
  children,
  ref,
}: {
  className?: string;
  /** One element. */
  list: ReactNode;
  /** What the link back to the list says. */
  back: string;
  /** Where that link goes, when what you opened has a list of its own. */
  up?: string[];
  children: ReactNode;
  ref?: ComponentProps<'div'>['ref'];
}) {
  const { page } = useContext(StudioContext);
  const room = useRoom();
  const was = useRef(room);
  /** How far down the list you were, and what you opened from it. */
  const from = useRef<{ top: number; link?: HTMLElement | null }>({ top: 0 });
  const link = useRef<HTMLAnchorElement>(null);
  useLayoutEffect(() => {
    const before = was.current;
    was.current = room;
    if (room === 'open' && before === 'list') {
      scrollTo(0, 0);
      link.current!.focus({ preventScroll: true });
    }
    if (room !== 'list') return;
    if (before === 'open') {
      scrollTo(0, from.current.top);
      from.current.link?.focus({ preventScroll: true });
    }
    const look = () => {
      from.current.top = scrollY;
    };
    addEventListener('scroll', look, { passive: true });
    return () => removeEventListener('scroll', look);
  }, [room]);
  return (
    <div
      className={className}
      ref={ref}
      data-room={room}
      onClickCapture={(e) => {
        if (room === 'list') from.current.link = (e.target as Element).closest<HTMLElement>('a, button');
      }}
    >
      {list}
      {room === 'open' && (
        <Go page={page!.id} rest={up} className="bk" ref={link}>
          <Sign of="back" />
          {back}
        </Go>
      )}
      {room !== 'list' && children}
    </div>
  );
}

/** A list on the left that you go through while you read what's open. */
export const Deck = (props: Omit<ComponentProps<typeof Beside>, 'className'>) => (
  <div className="sds">
    <Beside {...props} className="sdk" />
  </div>
);

/** The list of a deck, with a field to find something in it. */
export const DeckList = ({
  find,
  listRef,
  className,
  children,
  ...rest
}: {
  find: FindProps;
  /** The part that scrolls. */
  listRef?: ComponentProps<typeof Scroll>['ref'];
  className?: string;
} & ComponentProps<'div'>) => (
  <div role="group" {...rest} className="tls">
    <Find low {...find} />
    <Scroll className={names('tll', className)} ref={listRef}>
      {children}
    </Scroll>
  </div>
);

/** One line of that list. */
export function DeckLink({
  page,
  rest,
  on,
  children,
}: Pick<ComponentProps<typeof Go>, 'page' | 'rest'> & { on: boolean; children: ReactNode }) {
  // with only the list on screen, nothing is open yet
  const open = useRoom() !== 'list' && on;
  return (
    <li className={names(open && 'on')}>
      <Go page={page} rest={rest} aria-current={open || undefined}>
        {children}
      </Go>
    </li>
  );
}

/** A small mark in a line. The words are for who points at it, and without an icon it's a yellow square. */
export const Badge = ({ of, words }: { of?: Meaning; words: string }) => (
  <span className={of ? 'kdi' : 'chd'} data-tip={words}>
    {of && <Sign of={of} />}
    <span className="sr">{words}</span>
  </span>
);

/** The heading over what's open, with what you can do with it. */
export const Heading = ({
  name,
  about,
  children,
}: {
  name: string;
  about: ReactNode;
  children?: ReactNode;
}) => (
  <div className="bdh">
    <div>
      <h2 className="hd2">{name}</h2>
      <p>{about}</p>
    </div>
    {children && <span className="row">{children}</span>}
  </div>
);

/** What to know before you go on. */
export const Note = ({
  of,
  asks,
  action,
  children,
}: {
  of: Meaning;
  /** You have to do something first. */
  asks?: boolean;
  action?: ReactNode;
  children: ReactNode;
}) => (
  <p className={names('bnt', asks && 'ask')}>
    <Sign of={of} />
    <span>{children}</span>
    {action}
  </p>
);

/** The heading of a part, with a few words next to it. */
export const Part = ({ name, note }: { name: string; note?: string }) => (
  <h3 className="prt">
    {name}
    {note && <small>{note}</small>}
  </h3>
);

/**
 * Something to pick on the left, and what you picked next to it: a Detail, or a Nothing while you haven't
 * picked any. It's for a page that fills the window, and each side scrolls by itself.
 */
export function Split({
  children,
  back,
  ref,
  value,
  top,
  none,
  ...picks
}: Omit<ComponentProps<typeof Beside>, 'list' | 'className'> &
  Omit<ComponentProps<typeof Picks>, 'className'> & {
    /** Over the list, such as a Find. */
    top?: ReactNode;
    /** What the list says when there's nothing in it. */
    none?: string;
  }) {
  const picked = useRoom() === 'list' ? -1 : value;
  const list = useInView(picked, '[aria-pressed="true"]');
  return (
    <Beside
      className="spl"
      ref={ref}
      back={back}
      list={
        <div className="spt">
          {top}
          <Scroll className="bx" ref={list}>
            {picks.options.length ? <Picks {...picks} value={picked} /> : <p className="emp">{none}</p>}
          </Scroll>
        </div>
      }
    >
      {children}
    </Beside>
  );
}

/** What you picked in a Split, as high as the window has room for. Its heading and its end stay in view. */
export function Detail({
  name,
  about,
  top,
  end,
  children,
}: {
  name: string;
  about: ReactNode;
  /** Under the heading, such as Views when it has more than one part. */
  top?: ReactNode;
  /** A Foot, for what you can do about it. */
  end: ReactNode;
  children: ReactNode;
}) {
  const { page } = useContext(StudioContext);
  const goTo = useGoTo();
  const box = useRef<HTMLDivElement>(null);
  const isAlone = useRoom() === 'open';
  return (
    <div className="win dtl" ref={box}>
      <Heading name={name} about={about}>
        {/* a phone has the way back over it */}
        {!isAlone && (
          <IconButton
            of="close"
            label={`Close ${name}`}
            tip="Close"
            onClick={() => {
              const list = box.current!.parentElement!.querySelector('.spt')!;
              // what you searched for since can have left it out
              (list.querySelector<HTMLElement>('.try [aria-pressed="true"]') ?? list.querySelector('input')!).focus();
              goTo(page!.id, [], { replace: true });
            }}
          />
        )}
      </Heading>
      {top && <div className="dtv">{top}</div>}
      <Scroll>{children}</Scroll>
      {end}
    </div>
  );
}

/** What's there while nothing is open, or when there's nothing to open. */
export const Nothing = ({ of, title, children }: { of: Meaning; title: string; children: ReactNode }) => (
  <div className="win nth">
    <Sign of={of} />
    <h2>{title}</h2>
    <p>{children}</p>
  </div>
);

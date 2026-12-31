'use client';

import {
  useContext,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type ComponentProps,
  type CSSProperties,
  type KeyboardEvent,
  type ReactNode,
} from 'react';
import { StudioContext } from './context';
import { Beside, useRoom } from './deck';
import { Divider, useKeptSize } from './divider';
import { Sign } from './icon';
import { LIST_FOLDED, LIST_START, LIST_WIDTH } from './first';
import { keep, recall } from './kept';
import { IconButton, IconGo, Pop, Title, Views } from './pieces';
import { useGoTo } from './route';
import { Scroll } from './scroll';
import type { Meaning } from './signs';
import { names } from './words';

/*
 * What an editor is made of. It takes the whole page: one row on top with the list button, a tab for
 * everything you opened and what you can do, then the list and what's open with a line between them that
 * you can move, and a line of facts at the bottom. A phone has the list, and then what you opened.
 */

/* ---------- what's open ---------- */

const keyOf = (rest: string[]) => rest.join('/');
const isIn = (tabs: string[][], one: string[]) => tabs.some((t) => keyOf(t) === keyOf(one));

/**
 * The tabs of this page, each with the place in the page it's for. The address says which one is open, so
 * a link, a step back and a reload all do what you expect. This browser keeps them for each tenant.
 */
export function useTabs({
  has,
  first,
  stays,
  isLoose,
  tabOf = (rest) => rest,
}: {
  /** Whether there's something at that place. */
  has: (rest: string[]) => boolean;
  /** What's open the first time. */
  first: string[];
  /** The one you can't close, in front of the others. */
  stays?: string[];
  /** One that's gone after a reload, because nobody saved it. */
  isLoose?: (rest: string[]) => boolean;
  /** The part of a place that the tab is for, when what's inside it has places too. */
  tabOf?: (rest: string[]) => string[];
}) {
  const { page, tenant, rest } = useContext(StudioContext);
  const goTo = useGoTo();
  const only = useRoom() === 'list';
  const { id } = page!;
  const name = `lotaki-studio-tabs ${id} ${tenant}`;
  // a line for each: the one that was open last, and then all of them
  const [kept, setKept] = useState(() => {
    const [last, ...tabs] = (recall(name) ?? keyOf(first)).split('\n').map((l) => (l ? l.split('/') : []));
    return { last, tabs };
  });
  const write = (last: string[], tabs: string[][]) => {
    const firm = [last, ...tabs].map((t) => (isLoose?.(t) ? [] : t));
    keep(name, [firm[0], ...firm.slice(1).filter((t) => t.length)].map(keyOf).join('\n'));
    setKept({ last, tabs });
  };
  /** Where you are. An address that names nothing is for what you had open last. */
  const at = rest.length ? tabOf(rest) : !only && has(kept.last) ? kept.last : [];
  const there = kept.tabs.filter((t) => has(t) && keyOf(t) !== keyOf(stays ?? []));
  const all = stays ? [stays, ...there] : there;
  const tabs = has(at) && !isIn(all, at) ? [...all, at] : all;
  const open = keyOf(at);
  useEffect(() => {
    if (!open) return;
    if (!rest.length) goTo(id, at, { replace: true });
    if (has(at)) write(at, isIn(kept.tabs, at) ? kept.tabs : [...kept.tabs, at]);
    // where you are is all it's about. The rest is new in every render
  }, [open, rest.length]);
  return {
    tabs,
    at,
    open,
    /** The one to its left opens, or the first one. */
    close: (one: string[]) => {
      const left = tabs.filter((t) => keyOf(t) !== keyOf(one));
      const here = keyOf(one) === open;
      const next = here ? (left[Math.max(0, tabs.findIndex((t) => keyOf(t) === open) - 1)] ?? []) : at;
      write(next, left);
      if (here) goTo(id, next);
    },
    /** It has another name now. */
    rename: (one: string[], to: string[]) => {
      write(to, kept.tabs.map((t) => (keyOf(t) === keyOf(one) ? to : t)));
      goTo(id, to, { replace: true });
    },
  };
}

export type EditorTab = {
  rest: string[];
  name: string;
  /** It's the name of something in code. */
  isCode?: boolean;
  of?: Meaning;
  /** What the yellow square next to it means. */
  mark?: string;
  /** You can't close it. */
  stays?: boolean;
};

function Tabs({
  tabs,
  open,
  onClose,
}: {
  tabs: EditorTab[];
  open: string;
  onClose: (rest: string[]) => void;
}) {
  const { page } = useContext(StudioContext);
  const goTo = useGoTo();
  const box = useRef<HTMLDivElement>(null);
  const on = () => box.current!.querySelector<HTMLElement>('[aria-selected="true"]');
  /** The next one gets the focus once it's open. */
  const moves = useRef(false);
  useLayoutEffect(() => {
    on()?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    if (moves.current) on()?.focus({ preventScroll: true });
    moves.current = false;
  }, [open]);
  const onKey = (e: KeyboardEvent, i: number) => {
    const by = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
    if (by) goTo(page!.id, tabs[(i + by + tabs.length) % tabs.length].rest);
    else if (e.key === 'Delete' && !tabs[i].stays) onClose(tabs[i].rest);
    else return;
    e.preventDefault();
    moves.current = true;
  };
  return (
    <Scroll
      className="tbl"
      ref={box}
      // a mouse with one wheel gets to the last tab too
      onWheel={(e) => {
        e.currentTarget.scrollLeft += e.deltaY;
      }}
    >
      <div role="tablist" aria-label="What's open">
        {tabs.map(({ rest, name, isCode, of, mark, stays }, i) => {
          const isOpen = keyOf(rest) === open;
          return (
            <span
              key={keyOf(rest)}
              role="presentation"
              className={names('tab', isOpen && 'on')}
              onAuxClick={(e) => e.button === 1 && !stays && onClose(rest)}
            >
              <button
                type="button"
                role="tab"
                aria-selected={isOpen}
                aria-controls="editor"
                tabIndex={isOpen ? 0 : -1}
                onClick={() => goTo(page!.id, rest)}
                onKeyDown={(e) => onKey(e, i)}
              >
                {of && <Sign of={of} />}
                {isCode ? <b>{name}</b> : name}
                {mark && (
                  <span className="chd" data-tip={mark}>
                    <span className="sr">{mark}</span>
                  </span>
                )}
              </button>
              {!stays && (
                <IconButton
                  of="close"
                  label={`Close ${name}`}
                  tip="Close it"
                  // the keyboard has Delete for this
                  tabIndex={-1}
                  onClick={() => onClose(rest)}
                />
              )}
            </span>
          );
        })}
      </div>
    </Scroll>
  );
}

/* ---------- the parts ---------- */

/** Words on one line. When they don't fit, the end fades and you can scroll to it. */
const OneLine = ({ children, ...rest }: ComponentProps<'p'>) => (
  <Scroll className="ols">
    <p {...rest}>{children}</p>
  </Scroll>
);

/** A part of an editor with several things to look at: what you pick on top, and a few words next to it. */
export const Pane = ({
  label,
  views,
  value,
  onPick,
  note,
  actions,
  className,
  children,
}: {
  label: string;
  views: ReactNode[];
  value: number;
  onPick: (i: number) => void;
  note?: ReactNode;
  actions?: ReactNode;
  className?: string;
  children: ReactNode;
}) => (
  <section className={names('pne', className)} aria-label={label}>
    <div className="pnh">
      <Views label="What you see" options={views} value={value} onPick={onPick} />
      <OneLine role="status">{note}</OneLine>
      {actions}
    </div>
    {children}
  </section>
);

const LIST = { start: LIST_START, range: [170, 460] as [number, number], rest: 320 };

export type EditorKey = {
  /** What it's called on the keyboard. */
  name: string;
  does: string;
  /** With Ctrl. Without it something else listens to the key. */
  key?: string;
  run?: () => void;
};

export function Editor({
  name,
  lead,
  add,
  back,
  up,
  list,
  hidesList = false,
  tabs,
  open,
  onClose,
  isChanged,
  state,
  actions,
  about,
  foot,
  facts = [],
  tools,
  keys = [],
  children,
}: {
  /** What the page is called, and the words after it where there's room for a heading. */
  name: string;
  lead?: string;
  /** The place where you make a new one. */
  add?: { name: string; rest: string[] };
  /** What the link back to the list says, on a phone, and where it goes when that isn't the page. */
  back: string;
  up?: string[];
  /** One element. */
  list: ReactNode;
  /** What you're looking at needs the room, so the list is folded until you ask for it. */
  hidesList?: boolean;
  tabs: EditorTab[];
  /** The key of the one that's open, from useTabs. */
  open: string;
  onClose: (rest: string[]) => void;
  /** Whether there's something you haven't saved, or that isn't in main yet. */
  isChanged?: boolean;
  /** How things stand, in a few words. */
  state?: string;
  actions?: ReactNode;
  /** What this is, at the bottom. */
  about?: ReactNode;
  /** All of that line, when it has more than words. */
  foot?: ReactNode;
  facts?: string[];
  /** What you can switch on or off there. */
  tools?: ReactNode;
  keys?: EditorKey[];
  children: ReactNode;
}) {
  const { page, whole, setWhole } = useContext(StudioContext);
  const room = useRoom();
  const phone = room !== 'both';
  const [width, setWidth] = useKeptSize(LIST_WIDTH, LIST.start);
  const [kept, setKept] = useState(() => recall(LIST_FOLDED) === 'yes');
  /** The list is out of the way for now, and this is whether you asked for it anyway. */
  const away = whole || hidesList;
  const [asked, setAsked] = useState(false);
  if (asked && !away) setAsked(false);
  // a phone has the list or what you opened, and never one next to the other
  const folded = !phone && (away ? !asked : kept);
  const fold = (to: boolean) => {
    if (phone) return;
    if (away) return setAsked(!to);
    keep(LIST_FOLDED, to ? 'yes' : 'no');
    setKept(to);
  };
  const button = useRef<HTMLButtonElement>(null);
  // what had the focus in the list can't keep it, so it goes to the button that brings the list back
  useLayoutEffect(() => {
    if (folded && document.activeElement!.closest('.edb > .tls')) button.current!.focus();
  }, [folded]);
  const now = tabs.find((t) => keyOf(t.rest) === open);

  const pressed = useRef<(e: globalThis.KeyboardEvent) => void>(null);
  useEffect(() => {
    pressed.current = (e) => {
      if (!e.ctrlKey && !e.metaKey) return;
      const run = e.key === 'b' ? () => fold(!folded) : keys.find((k) => k.key === e.key)?.run;
      if (!run) return;
      e.preventDefault();
      run();
    };
  });
  useEffect(() => {
    const press = (e: globalThis.KeyboardEvent) => pressed.current!(e);
    addEventListener('keydown', press);
    return () => removeEventListener('keydown', press);
  }, []);

  const header = (
    <div className="edh">
      {phone ? (
        <h2 className="hd2">{now?.name}</h2>
      ) : (
        <>
          <div className="edc">
            <button
              ref={button}
              className="tlb"
              type="button"
              aria-expanded={!folded}
              data-tip={`${folded ? 'Open' : 'Fold'} the list, Ctrl B`}
              onClick={() => fold(!folded)}
            >
              <Sign of="list" />
              <span>{name}</span>
            </button>
          </div>
          <Tabs tabs={tabs} open={open} onClose={onClose} />
          {add && (
            <IconGo of="add" label={add.name} page={page!.id} rest={add.rest} />
          )}
        </>
      )}
      <div className="eda">
        {state && <span className={names('ste', isChanged && 'dif')}>{state}</span>}
        {actions}
        {/* a phone has nothing next to it, but a window can get small while it's on */}
        {(!phone || whole) && (
          <IconButton
            of={whole ? 'shrink' : 'expand'}
            label={whole ? 'Bring the rest back' : 'Only show what you opened'}
            className="xp"
            aria-pressed={whole}
            onClick={() => setWhole(!whole)}
          />
        )}
      </div>
    </div>
  );
  return (
    <div className="edr" style={{ '--list': `${width}px` } as CSSProperties} data-folded={folded || undefined}>
      <div className={room === 'list' ? undefined : 'sr'}>
        <Title name={`${name}.`} lead={lead}>
          {room === 'list' && add && (
            <IconGo of="add" label={add.name} className="btn go" page={page!.id} rest={add.rest} />
          )}
        </Title>
      </div>
      {!phone && header}
      <Beside className="edb" list={list} back={back} up={up}>
        {phone ? (
          header
        ) : (
          <Divider
            label="Width of the list"
            {...LIST}
            value={width}
            onChange={setWidth}
            folded={folded}
            onFold={fold}
          />
        )}
        <div className="edm" id="editor" role={phone ? undefined : 'tabpanel'} aria-label={now?.name}>
          {children}
        </div>
      </Beside>
      {room !== 'list' && (
        <div className="sts">
          {foot ?? <OneLine>{about}</OneLine>}
          {facts.map((f) => (
            <span key={f}>{f}</span>
          ))}
          {tools}
          {!phone && (
            <Pop label="The keys you can use" className="kyp" summary={<Sign of="about" />}>
              <dl className="kys">
                {[
                  ...keys,
                  { name: 'Ctrl B', does: 'Fold the list, or open it' },
                  { name: '← →', does: 'On a tab: go to the next one. Delete closes it' },
                  { name: '← → ↑ ↓', does: 'On a line between two parts: move it. With Shift it goes faster' },
                ].map(({ name, does }) => (
                  <div key={name}>
                    <dt>
                      <kbd>{name}</kbd>
                    </dt>
                    <dd>{does}</dd>
                  </div>
                ))}
              </dl>
            </Pop>
          )}
        </div>
      )}
    </div>
  );
}

'use client';

import { useContext, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { appOf, type Placed } from './assemble';
import { StudioContext } from './context';
import { useOpen } from './data';
import { Icon, Mark, Sign, TenantMark } from './icon';
import { MENU_FOLDED } from './first';
import type { App, Page } from './index';
import { kept } from './kept';
import { toggleMotion, useMotion } from './motion';
import { IconButton, useDetails } from './pieces';
import { Go, usePlace, useTravel } from './route';
import { Scroll, useInView } from './scroll';
import { Shown } from './shown';
import type { useSize } from './size';
import { flipTheme, isThemeFixed, useTheme } from './theme';

/** These come first, in this order. A group a plugin makes up comes after them. */
const GROUPS = ['Work', 'Data', 'Access', 'Running it'];
/** How far you pull the handle before the menu follows. */
const PULL = 24;

const folded = kept(MENU_FOLDED);
/** Whether you folded the menu to its icons. It only counts where there's room to choose. */
export const useFolded = () => !!folded.use();
/** How many pages are in the bar at the bottom of a phone. The menu has them all. */
const DOCKED = 4;

type Props = {
  size: ReturnType<typeof useSize>;
  /** The menu is only its icons. */
  slim: boolean;
  open: boolean;
  setOpen: (open: boolean) => void;
  onFind: () => void;
  /** The page at the top address. */
  home?: Placed<Page>;
};
export function Rail({ size, slim, open, setOpen, onFind, home }: Props) {
  const { app, brand, connection, items, pages, page, session, tenant, branch } =
    useContext(StudioContext);
  const travel = useTravel();
  const place = usePlace();
  const motion = useMotion();
  const theme = useTheme();
  const { close, box } = useDetails();
  const menu = useRef<HTMLButtonElement>(null);
  const inside = useRef<HTMLDivElement>(null);

  const nav = useInView<HTMLElement>(`${page?.id} ${slim} ${open}`);

  useEffect(() => setOpen(false), [setOpen, size, page?.id, tenant, branch, place.rest.join('/')]);
  // what had the focus is about to be hidden with the menu
  useLayoutEffect(() => {
    if (!open && inside.current!.contains(document.activeElement)) menu.current?.focus();
  }, [open]);

  // an app has the menu for itself, and in the one of Studio it's one line
  const plain = pages.filter((p) => !appOf(p.id));
  const listed: Listed[] = app
    ? pages.filter((p) => appOf(p.id) === app.id).map(alone)
    : [...plain.map(alone), ...items('app').flatMap((a) => asOne(a, pages))].sort((a, b) => a.order! - b.order!);
  const groups = [...new Set([...(app ? [] : GROUPS), ...listed.map((p) => p.menu.group)])]
    .map((name) => ({ name, pages: listed.filter((p) => p.menu.group === name) }))
    .filter((g) => g.pages.length);
  const back = useWayBack(home && !appOf(home.id) ? home : plain[0]);
  const fold = slim ? 'Widen the menu' : 'Fold the menu';
  const other = theme === 'light' ? 'Dark theme' : 'Light theme';
  const pause = motion ? 'Pause motion' : 'Play motion';
  const now = session.tenants.some((t) => t.name === tenant);
  const flip = () => (size === 'middle' ? setOpen(slim) : folded.write(slim ? '' : 'slim'));
  const docked = groups.flatMap((g) => g.pages).slice(0, app && back ? DOCKED - 1 : DOCKED);

  const others = now ? items('scope') : [];
  const scopes = (
    <details {...box} className={branch ? 'scp inb' : 'scp'}>
      <summary data-tip={slim ? (branch ? `${tenant}, in ${branch}` : tenant) : undefined}>
        <TenantMark tenant={tenant} />
        <span>
          <span className="sr">Tenant </span>
          <b>{tenant || 'No tenant'}</b>
          {others.map((item) => (
            <small key={item.id}>
              <Shown item={item} props={{ part: 'line' }} waiting={null} broken={`${item.title} stopped working`} />
            </small>
          ))}
        </span>
        <Sign of="choose" />
      </summary>
      <div>
        <section>
          <p>Switch tenant</p>
          <Scroll>
            {session.tenants.map(({ name, about }) => (
              <button
                key={name}
                type="button"
                aria-pressed={name === tenant}
                onClick={() => {
                  close();
                  if (name !== tenant) travel(place.page, [], { tenant: name });
                }}
              >
                <TenantMark tenant={name} />
                <span>
                  {name}
                  {about && <small>{about}</small>}
                </span>
                {name === tenant && <Sign of="yes" />}
              </button>
            ))}
          </Scroll>
          <p>Each one is walled off. Rows never cross over.</p>
        </section>
        {others.map((item) => (
          <section key={item.id}>
            <Shown
              item={item}
              props={{ part: 'list', close }}
              waiting={null}
              broken={
                <p className="bad">
                  <Sign of="warn" />
                  <span>{item.title} stopped working.</span>
                </p>
              }
            />
          </section>
        ))}
      </div>
    </details>
  );

  return (
    <header
      className={open ? 'rail open' : 'rail'}
      data-tips="right"
      onKeyDown={(e) => {
        if (e.key === 'Escape') setOpen(false);
      }}
      onClick={(e) => {
        // the shade next to the open menu is part of it
        if (e.target === e.currentTarget) setOpen(false);
      }}
    >
      <a
        className="skip"
        href="#main"
        onClick={(e) => {
          // the part after # is Studio's address, so the browser can't have it
          e.preventDefault();
          document.getElementById('main')!.focus();
        }}
      >
        Skip to the page
      </a>
      <Grip slim={slim} tip={fold} flip={flip} />
      <div className="rh">
        <span className="logo">
          <Mark sheets={brand.mark} />
          <span>{brand.name}</span>
        </span>
        <IconButton
          of="sidebar"
          label={fold}
          className="rs"
          aria-expanded={!slim}
          onClick={flip}
        >
          <Mark sheets={brand.mark} />
        </IconButton>
        {size === 'phone' && scopes}
        <IconButton of="find" label="Go to" className="rg" onClick={onFind} />
      </div>
      <div
        className="rn"
        id="studio-menu"
        ref={inside}
        onClick={(e) => {
          // also when the link goes to where you are already
          if ((e.target as Element).closest('a')) setOpen(false);
        }}
      >
        {size !== 'phone' && scopes}
        <button
          className="fnd"
          type="button"
          data-tip={slim ? 'Go to' : undefined}
          onClick={onFind}
        >
          <Sign of="find" />
          <span>Go to</span>
          <kbd>Ctrl K</kbd>
        </button>
        {app && (
          <div className="apn">
            {back && (
              <Go page={back.page.id} rest={back.rest} data-tip={slim ? back.name : undefined}>
                <Sign of="back" />
                <span>{back.name}</span>
              </Go>
            )}
            <p>
              <Icon name={app.menu.icon} />
              <span>{app.title}</span>
            </p>
          </div>
        )}
        <nav aria-label={app?.title ?? 'Studio'} ref={nav}>
          {groups.map(({ name, pages }) => (
            <section key={name}>
              <h2>
                {name}
                {branch && pages.some((p) => p.follows) && <span>, in {branch}</span>}
              </h2>
              <ul>
                {pages.map((p) => (
                  <li key={p.id}>
                    <Entry page={p} slim={slim} current={p.id === page?.id} />
                  </li>
                ))}
              </ul>
            </section>
          ))}
        </nav>
        <div className="rf">
          <button
            type="button"
            className="mo"
            data-tip={slim ? pause : undefined}
            onClick={toggleMotion}
          >
            <Sign of={motion ? 'pause' : 'run'} />
            <span>{pause}</span>
          </button>
          {!isThemeFixed() && (
            <button
              type="button"
              className="mo thm"
              data-tip={slim ? other : undefined}
              onClick={flipTheme}
            >
              <Sign of={theme === 'light' ? 'dark' : 'light'} />
              <span>{other}</span>
            </button>
          )}
          <p>{connection.about}</p>
          {slim && (
            <IconButton of="about" label={connection.about} onClick={flip} />
          )}
        </div>
      </div>
      {size === 'phone' && (
        <nav className="dock" aria-label="First pages">
          {app && back && (
            <Go page={back.page.id} rest={back.rest} aria-label={back.name}>
              <Sign of="back" />
              <span>Back</span>
            </Go>
          )}
          {docked.map((p) => (
            <Entry key={p.id} page={p} slim={false} current={!open && p.id === page?.id} />
          ))}
          <button
            ref={menu}
            className={open || !docked.some((p) => p.id === page?.id) ? 'rm on' : 'rm'}
            type="button"
            aria-expanded={open}
            aria-controls="studio-menu"
            onClick={() => setOpen(!open)}
          >
            <Sign of="menu" />
            <span>Menu</span>
          </button>
        </nav>
      )}
    </header>
  );
}

/** The line along the menu is a handle: click it, or pull it. A keyboard has the button at the top. */
function Grip({ slim, tip, flip }: { slim: boolean; tip: string; flip: () => void }) {
  /** Where you took hold of it. */
  const held = useRef<number>(null);
  const go = () => {
    held.current = null;
    flip();
  };
  return (
    <div
      className="grip"
      aria-hidden="true"
      data-tip={tip}
      // or the browser drags what's selected along, and the pull stops
      onDragStart={(e) => e.preventDefault()}
      onPointerDown={(e) => {
        if (e.button) return;
        held.current = e.clientX;
        e.currentTarget.setPointerCapture(e.pointerId);
      }}
      onPointerMove={(e) => {
        const by = held.current === null ? 0 : e.clientX - held.current;
        if (slim ? by > PULL : by < -PULL) go();
      }}
      onPointerUp={(e) => {
        if (held.current !== null && Math.abs(e.clientX - held.current) < 5) go();
        held.current = null;
      }}
    />
  );
}

/** A line in the menu: a page, or an app as if it were one. */
type Listed = Pick<Placed<Page>, 'id' | 'title' | 'menu' | 'order' | 'follows'> & {
  /** What waits in any of these waits in it. */
  holds: Placed<Page>[];
  opens?: true;
};
const alone = (page: Placed<Page>): Listed => ({ ...page, holds: [page] });
/** An app as a line in the menu of Studio, if you may see any page of it. */
const asOne = (app: Placed<App>, pages: Placed<Page>[]): Listed[] => {
  const holds = pages.filter((p) => appOf(p.id) === app.id);
  return holds.length ? [{ ...app, holds, opens: true }] : [];
};

/** Where you were before you opened an app, or `first` if you came straight to it. */
function useWayBack(first?: Placed<Page>) {
  const { app, page, pages, rest, tenant, branch } = useContext(StudioContext);
  const [last, setLast] = useState<{ id: string; rest: string[]; scope: string }>();
  const scope = JSON.stringify([tenant, branch]);
  const inside = JSON.stringify(rest);
  useEffect(() => {
    if (!app && page) setLast({ id: page.id, rest: JSON.parse(inside), scope });
  }, [app, page, inside, scope]);
  const before = pages.find((p) => p.id === last?.id);
  const to = before ?? first;
  // what you had open is in another tenant or branch, and may not be in this one
  return to && { page: to, name: `Back to ${to.title}`, rest: before && last!.scope === scope ? last!.rest : [] };
}

/** A page in the menu, with how many things are in it and how many of them wait for you. */
function Entry({
  page: { id, title, menu, holds, opens },
  slim,
  current,
}: {
  page: Listed;
  slim: boolean;
  current: boolean;
}) {
  const all = useNumber(opens ? [] : holds, 'count');
  const now = useNumber(holds, 'waiting');
  return (
    <Go
      page={opens ? holds[0].id : id}
      aria-current={current ? 'page' : undefined}
      data-tip={slim ? (now ? `${title}, ${now} waiting` : title) : undefined}
    >
      <Icon name={menu.icon} />
      <span>{title}</span>
      {!!now && (
        <em>
          {now}
          <span className="sr"> waiting</span>
        </em>
      )}
      {!!all && <small>{all}</small>}
      {opens && <Sign of="next" />}
    </Go>
  );
}

/**
 * Adds up a number of these pages, and asks again whenever something may have changed. One that can't be
 * worked out isn't counted.
 */
function useNumber(pages: Placed<Page>[], what: 'count' | 'waiting') {
  const { tick } = useContext(StudioContext);
  const open = useOpen();
  const [number, setNumber] = useState(0);
  const asked = pages.filter((p) => p[what]);
  // the list is a new one each time the menu is drawn, and what's in it hardly ever is
  const same = asked.map((p) => `${p.from.id} ${p.id}`).join();
  const now = useRef(asked);
  now.current = asked;
  useEffect(() => {
    let current = true;
    Promise.allSettled(now.current.map(async (p) => p[what]!(open))).then((each) => {
      if (current) setNumber(each.reduce((sum, one) => sum + (one.status === 'fulfilled' ? one.value : 0), 0));
    });
    return () => {
      current = false;
    };
  }, [same, what, open, tick]);
  return number;
}

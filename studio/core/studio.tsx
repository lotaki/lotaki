'use client';

import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type ReactNode,
} from 'react';
import { appOf, assemble, isAt, withNeeds } from './assemble';
import { Commands } from './commands';
import { StudioContext, type StudioState } from './context';
import { wordsFor } from './data';
import { Sign, type Mood } from './icon';
import type { Connection, Edition, Say, Session } from './index';
import { kept } from './kept';
import { useMotion } from './motion';
import { Opening } from './opening';
import { Rail, useFolded } from './rail';
import { usePlace, useTyped } from './route';
import { PageShape } from './shimmer';
import { Shown } from './shown';
import { useSize } from './size';
import { Tips } from './tips';

/** The ids of the plugins you turned off. */
const turnedOff = kept('lotaki-studio-off');

/** How long words stay on screen, and words with a button. */
const STAYS = 6000;
const STAYS_WITH_BUTTON = 12000;

type Reached = { connection: Connection; session: Session };

/** Connects, and asks again who you are when something may have changed. */
function useConnection(edition: Edition) {
  const [connection, setConnection] = useState<Connection>();
  const [session, setSession] = useState<Session>();
  const [failed, setFailed] = useState('');
  const [tick, setTick] = useState(0);
  const [tries, setTries] = useState(0);
  const fail = (error: unknown) => setFailed(wordsFor(error));

  useEffect(() => {
    edition.connection().then((loaded) => setConnection(loaded.default), fail);
  }, [edition, tries]);
  useEffect(() => {
    if (!connection) return;
    const ask = () => void connection.session().then(setSession, fail);
    ask();
    return connection.onChange(() => {
      setTick((n) => n + 1);
      ask();
    });
  }, [connection, tries]);

  const retry = () => {
    setFailed('');
    setTries(tries + 1);
  };
  return { reached: connection && session && { connection, session }, failed, tick, retry };
}

/** The whole app. It gets an edition and knows nothing else about it. */
export function Studio({ edition }: { edition: Edition }) {
  const { reached, failed, tick, retry } = useConnection(edition);
  const { brand } = edition;
  return (
    <div className="studio" style={{ '--accent': brand.accent } as CSSProperties}>
      {failed ? (
        <main className="alone" id="main">
          <h1>
            Can&apos;t connect. <span>{failed}</span>
          </h1>
          <button className="btn go" type="button" onClick={retry}>
            Try again
          </button>
        </main>
      ) : reached ? (
        <Frame edition={edition} tick={tick} {...reached} />
      ) : (
        <Opening edition={edition} />
      )}
    </div>
  );
}

function Frame({
  edition,
  connection,
  session,
  tick,
}: Reached & { edition: Edition; tick: number }) {
  const place = usePlace();
  useTyped();
  const off = turnedOff.use();
  const size = useSize();
  const folded = useFolded();
  /** Whether the menu is open over the page. With room for both it's next to it, and this changes nothing. */
  const [open, setOpen] = useState(false);
  const slim = size === 'middle' ? !open : size === 'wide' && folded;
  const motion = useMotion();
  const [said, setSaid] = useState<{
    words: string;
    mood: Mood;
    times: number;
    then?: Parameters<Say>[2];
  }>({ words: '', mood: 'done', times: 0 });
  /** You went to a message that has a button, or you're on the button. It waits for you. */
  const [reading, setReading] = useState(false);
  const [finding, setFinding] = useState(false);
  const main = useRef<HTMLElement>(null);
  const say = useCallback<Say>(
    (words, mood = 'done', then) => {
      setReading(false);
      setSaid(({ times }) => ({ words, mood, then, times: times + 1 }));
    },
    [],
  );
  const unsay = () => setSaid(({ mood, times }) => ({ words: '', mood, times }));

  // an address without a tenant means the first one. One you don't have isn't swapped for another
  const tenant = place.tenant || (session.tenants[0]?.name ?? '');
  const now = session.tenants.find((t) => t.name === tenant);
  const assembled = useMemo(() => assemble(edition, off.split(' ')), [edition, off]);

  const all = assembled.items('page');
  const apps = assembled.items('app');
  const appWith = (id: string) => apps.find((a) => a.id === appOf(id));
  const may = (right?: string) => !right || [now, session].some((has) => has?.rights?.includes(right));
  const pages = now ? all.filter((p) => may(p.right) && may(appWith(p.id)?.right)) : [];
  const home = pages.find((p) => p.id === edition.home) ?? pages[0];
  // the address of an app is its first page that you can open
  const at = isAt(place.page);
  const page = place.page ? (pages.find(at) ?? all.find(at)) : home;
  const opened = !!page && pages.includes(page);

  // another page gives the window back, and so does one you can't see, because it can't do that itself
  const [filled, setFilled] = useState<string>();
  if (filled !== undefined && filled !== page?.id) setFilled(undefined);
  const whole = opened && filled === page.id;

  const state: StudioState = {
    brand: edition.brand,
    connection,
    session,
    tenant,
    branch: place.branch,
    page,
    app: page && appWith(page.id),
    rest: place.rest,
    may,
    pages,
    items: assembled.items,
    plugins: edition.plugins.map((plugin) => ({ plugin, off: assembled.off.get(plugin.id) })),
    turn: (id, on) => {
      const ids = new Set(off.split(' ').filter(Boolean));
      if (on) withNeeds(edition.plugins, id).forEach((n) => ids.delete(n));
      else ids.add(id);
      turnedOff.write([...ids].join(' '));
    },
    say,
    whole,
    setWhole: (on) => setFilled(on ? page?.id : undefined),
    tick,
  };

  // a new page starts at its top, with the focus. The first one is left to the browser
  const scope = JSON.stringify([tenant, place.branch]);
  const subject = `${scope} ${page?.id}`;
  const before = useRef(subject);
  useEffect(() => {
    if (before.current === subject) return;
    before.current = subject;
    scrollTo({ top: 0, behavior: 'instant' });
    main.current!.focus({ preventScroll: true });
  }, [subject]);

  // what was said goes away by itself
  useEffect(() => {
    if (!said.words || (said.then && reading)) return;
    const timer = setTimeout(unsay, said.then ? STAYS_WITH_BUTTON : STAYS);
    return () => clearTimeout(timer);
  }, [said, reading]);

  const screen = () => {
    if (!now)
      return (
        <Nothing name="Not yours to open.">
          {tenant
            ? `This address is for the tenant ${tenant}, and the server doesn't list it for you.`
            : "The server doesn't list any tenant for you."}
        </Nothing>
      );
    if (page && !opened)
      return (
        <Nothing name={`${page.title}.`}>
          You can&apos;t open this in {tenant}. The server decides that, and Studio only shows it.
        </Nothing>
      );
    if (page)
      return (
        <Shown
          item={page}
          props={{}}
          waiting={<PageShape page={page} rest={place.rest} />}
          onCrash={() => setFilled(undefined)}
        />
      );
    // an app is its pages, and those can be from another plugin than the app
    const gone = edition.plugins.find((p) => assembled.off.has(p.id) && p.adds?.page?.some(at));
    return gone ? (
      <Nothing name="Turned off.">
        This page is part of {gone.name}. {assembled.off.get(gone.id)}
        <button className="btn" type="button" onClick={() => state.turn(gone.id, true)}>
          Turn it on
        </button>
      </Nothing>
    ) : (
      <Nothing name="Nothing here.">Studio has no page at this address.</Nothing>
    );
  };

  const fills = opened && (typeof page.fills === 'function' ? page.fills(place.rest) : page.fills);
  const looks = { full: whole, slim: slim && !whole, still: !motion, fills };
  const shell = Object.entries({ 'app-shell': true, ...looks })
    .flatMap(([name, on]) => (on ? name : []))
    .join(' ');

  return (
    <StudioContext value={state}>
      <div className={shell}>
        <Rail {...{ size, slim, open, setOpen, home }} onFind={() => setFinding(true)} />
        <main className="stage" id="main" tabIndex={-1} ref={main}>
          <div className="vw" key={scope}>
            {now && (
              <div className="bars">
                {assembled.items('bar').map((item) => (
                  <Shown key={item.id} item={item} props={{}} waiting={null} />
                ))}
              </div>
            )}
            {screen()}
          </div>
          <p className="rf">{connection.about}</p>
        </main>
        <Tips />
        <Commands open={finding} setOpen={setFinding} />
        <p
          className={said.words ? 'said' : 'said none'}
          role="status"
          // and not when it comes up under a pointer that rests there, or it would cover what you do next
          onPointerMove={() => setReading(true)}
          onPointerLeave={() => setReading(false)}
          onFocus={() => setReading(true)}
          onBlur={() => setReading(false)}
        >
          <span key={said.times}>
            {said.words && <Sign of={said.mood === 'done' ? 'yes' : 'warn'} mood={said.mood} />}
            {said.words}
          </span>
          {said.then && (
            <button
              type="button"
              onClick={() => {
                // the button goes, and the focus with it
                main.current!.focus({ preventScroll: true });
                unsay();
                said.then!.do();
              }}
            >
              {said.then.name}
            </button>
          )}
        </p>
      </div>
    </StudioContext>
  );
}

const Nothing = ({ name, children }: { name: string; children: ReactNode }) => (
  <>
    <div className="hd1">
      <h1>{name}</h1>
    </div>
    <div className="emp crash">{children}</div>
  </>
);

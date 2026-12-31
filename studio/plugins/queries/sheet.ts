import { cleaned, keep, recall, useAct, useService, useStudio, type Mood } from '@lotaki/studio/ui';
import type { Table } from '@lotaki/studio/plugins/tables/share';
import { useEffect, useMemo, useState } from 'react';
import { NEW, useDrafts, type Draft, type Parts } from './drafts';
import { runOf, useRun, type Run } from './run';
import { read, type Saved, type SavedQuery } from './share';

/** The most letters in a name, and how many of the times you ran it are kept. */
const LONGEST = 28;
const RUNS = 30;
/** Whether what you change saves itself, and how long after you stopped typing. */
const AUTO = 'lotaki-studio-auto-save';
const WAIT = 900;

const partsOf = ({ text, params, writes }: Parts): Parts => ({ text, params, writes });
const isSame = (a: Parts, b: Parts) => JSON.stringify(partsOf(a)) === JSON.stringify(partsOf(b));

/** What's there under a name. Every object has something called constructor, and that isn't it. */
const own = <T,>(all: Record<string, T>, name: string) => (Object.hasOwn(all, name) ? all[name] : undefined);

/** Whether you stopped typing for a moment, which is when a mistake shows. */
function useQuiet(text: string) {
  const [quiet, setQuiet] = useState(true);
  useEffect(() => {
    setQuiet(false);
    const timer = setTimeout(() => setQuiet(true), 600);
    return () => clearTimeout(timer);
  }, [text]);
  return quiet;
}

/** What a tab has besides its text: the times you ran it, and what you're looking at. */
type Sheet = {
  runs: Run[];
  /** The one you see. */
  shown?: number;
  view: number;
  live: boolean;
  /** The name you're giving it. */
  typed: string;
  wrote: string;
  /** How it was before it saved itself. */
  before?: Parts;
};
const EMPTY: Sheet = { runs: [], view: 0, live: false, typed: '', wrote: '' };
/** The place of the times you ran it, after the rows and how it ran. */
export const EARLIER = 2;

/**
 * Everything about the query that's open. Every tab has its own, so what it found is still there when you
 * come back to it.
 */
export function useSheet({ id, query, saved, tables }: {
  id: string;
  query: SavedQuery;
  saved: SavedQuery[];
  tables: Table[];
}) {
  const { tenant, branch } = useStudio();
  const service = useService('queries');
  const act = useAct();
  const [drafts, setDraft, dropDraft] = useDrafts(tenant);
  const [auto, setAuto] = useState(() => recall(AUTO) !== 'no');
  const [sheets, setSheets] = useState<Record<string, Sheet>>({});

  /** What's saved and isn't in the list yet. */
  const [sent, setSent] = useState<Record<string, Parts>>({});
  const [list, setList] = useState(saved);
  if (list !== saved) {
    setList(saved);
    setSent({});
  }

  /** How the last save goes. */
  const [goes, setGoes] = useState<{ id: string; mood: Mood }>();

  const isNew = query.name === NEW;
  const draft = drafts[id];
  const base = partsOf({ ...query, ...own(sent, query.name) });
  const now = { ...base, ...draft };
  const { text, params, writes } = now;
  const { query: parsed, mistake } = useMemo(() => read(text, tables), [text, tables]);
  const wanted = parsed?.params ?? [];
  const missing = wanted.filter((p) => !params[p.name]);
  const ready = parsed && !missing.length ? parsed : null;

  // a saved one runs when you open it
  const sheet = own(sheets, id);
  if (!sheet) {
    const runs = ready && !isNew ? [runOf({ text, params }, ready)] : [];
    setSheets({ ...sheets, [id]: { ...EMPTY, runs } });
  }
  const { runs, shown, view, live: wantsLive, typed, wrote, before } = sheet ?? EMPTY;
  const put = (parts: Partial<Sheet>) =>
    setSheets((all) => ({ ...all, [id]: { ...all[id], ...parts } }));

  const run = wrote ? undefined : (runs.find((r) => r.id === shown) ?? runs[0]);
  const live = wantsLive && !!run && !run.query.set;
  // a branch keeps what it started with, so only main changes by itself
  const { kept, answer } = useRun(runs, run, live, live && !branch);

  const edit = (parts: Draft) => {
    setGoes(undefined);
    setDraft(id, isSame({ ...now, ...parts }, base) ? undefined : { ...draft, ...parts });
  };
  const name = isNew ? typed.replace(/_$/, '') : query.name;
  const clash = isNew && (saved.some((q) => q.name === name) || name === NEW);
  const changed = isNew || !!draft;
  const canSave = changed && !!parsed && !!name && !clash;
  const quiet = useQuiet(text);

  /** Saves one. Without words you only hear about it when it didn't work. */
  const store = async (one: Saved, from: string, words?: string) => {
    const draft = drafts[from];
    setGoes({ id: from, mood: 'loading' });
    const saved = await act(() => service.save(one), words);
    // under its name from now on, if it's a new one
    setGoes(saved ? { id: one.name, mood: 'done' } : { id: from, mood: 'error' });
    if (!saved) return false;
    setSent((all) => ({ ...all, [one.name]: partsOf(one) }));
    dropDraft(from, draft, one.name);
    return true;
  };
  useEffect(() => {
    if (!auto) return;
    const timer = setTimeout(async () => {
      for (const { usedBy, ...one } of saved) {
        const draft = drafts[one.name];
        // an agent works with what's saved, so one it uses waits for you
        if (!draft || usedBy.length) continue;
        const was = partsOf({ ...one, ...own(sent, one.name) });
        const next = { ...one, ...was, ...draft };
        if (!read(next.text, tables).query || !(await store(next, one.name))) continue;
        setSheets((all) => {
          const sheet = own(all, one.name);
          return sheet ? { ...all, [one.name]: { ...sheet, before: sheet.before ?? was } } : all;
        });
      }
    }, WAIT);
    return () => clearTimeout(timer);
    // you changed something. The rest is as it was when you stopped typing
  }, [auto, drafts]);

  return {
    query,
    text,
    params,
    writes,
    parsed,
    wanted,
    missing,
    ready,
    isNew,
    name,
    typed,
    clash,
    changed,
    canSave,
    /** For the icon of Save. */
    saves: goes?.id === id ? goes.mood : undefined,
    runs,
    run,
    kept,
    answer,
    view,
    live,
    wrote,
    /** What's wrong with it, once you stopped typing for a moment. */
    mistake: quiet ? mistake : undefined,
    stale: !!run && (run.text !== text || JSON.stringify(run.params) !== JSON.stringify(params)),
    drafts,
    edit,
    auto,
    setAuto: (on: boolean) => {
      keep(AUTO, on ? 'yes' : 'no');
      setAuto(on);
    },
    /** Whether there's something to go back to. */
    canUndo: !isNew && (changed || (!!before && !isSame(before, base))),
    /** Back to how it was before you started, also when it saved itself since. */
    undo: async () => {
      if (!before) return setDraft(id, undefined);
      setDraft(id, before);
      const { usedBy: _, ...one } = query;
      if (!(await store({ ...one, ...before }, id, `${name} is back to how it was.`))) return;
      dropDraft(id, before);
      put({ before: undefined });
    },
    nameIt: (to: string) => put({ typed: cleaned(to, LONGEST) }),
    look: (view: number) => put({ view }),
    follow: (live: boolean) => put({ live }),
    ask: () => {
      if (!ready) return;
      const made = runOf({ text, params }, ready);
      put({ runs: [made, ...runs].slice(0, RUNS), shown: made.id, wrote: '', view: view === EARLIER ? 0 : view });
    },
    show: (run: Run) => put({ shown: run.id, wrote: '' }),
    bring: (run: Run) => {
      edit({ text: run.text, params: { ...params, ...run.params } });
      put({ shown: run.id, wrote: '' });
    },
    /** It gives back whether it worked. */
    save: async () => {
      const one = { name, about: query.about || 'Saved by you', text, params, writes };
      if (!(await store(one, id, `Saved ${name}.`))) return false;
      // under its name it goes on where it was
      setSheets(({ [id]: mine, ...rest }) => ({ ...rest, [name]: { ...mine, typed: '', before: undefined } }));
      return true;
    },
    remove: async () => {
      if (!(await act(() => service.remove(name), `Deleted ${name}.`))) return false;
      setDraft(id, undefined);
      return true;
    },
    write: async (run: Run, changes: Parameters<typeof service.write>[1], words: string) => {
      const asked = { ...query, text: run.text, params: run.params, writes };
      if (await act(() => service.write(asked, changes), words)) put({ wrote: words });
    },
    forget: (id: string) => setSheets(({ [id]: _, ...rest }) => rest),
  };
}
export type OpenQuery = ReturnType<typeof useSheet>;

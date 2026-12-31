import { useAct, useAsk, useService, useStudio, wordsFor, type Asked, type Mood } from '@lotaki/studio/ui';
import { useEffect, useMemo, useState } from 'react';
import { NEW, useDrafts, useSheets, type Draft, type Sheet } from './drafts';
import {
  callOf,
  filled,
  follow,
  givenIn,
  knownWith,
  leastOf,
  read,
  shapeOf,
  type Checked,
  type Kept,
  type Mine,
  type Outcome,
  type Takes,
  type Test,
} from './share';

/** How long after you stopped typing a mistake shows, and a call is worked out. */
const WAIT = 600;
const SOON = 250;

/** What it is once you stopped changing it for a moment. */
export function useSettled<T>(value: T, wait: number) {
  const said = JSON.stringify(value);
  const [settled, setSettled] = useState({ said, value });
  useEffect(() => {
    const timer = setTimeout(() => setSettled({ said, value }), wait);
    return () => clearTimeout(timer);
    // the words say when it's another one
  }, [said, wait]);
  return { value: settled.value, isNow: settled.said === said };
}
/** An answer, and the one before it while a new one is on its way. */
function useLast<T>(now: Asked<T>) {
  const [last, setLast] = useState<Asked<T>>(now);
  if (now.state !== 'waiting' && now !== last) setLast(now);
  return now.state === 'waiting' ? last : now;
}

/**
 * Works out a call, shortly after you stopped typing. With `mine` by the text you're writing. `isNow` is
 * false as long as what you see is about what you wrote before.
 */
export function useOutcome({ call, wrong }: Tries, mine?: Omit<Mine, 'tests'>): { outcome?: Outcome; isNow: boolean } {
  const { value, isNow } = useSettled({ call, wrong, mine }, SOON);
  const now = useAsk(
    'functions',
    async (s): Promise<Outcome> => (value.wrong ? { why: value.wrong, kind: 'mistake' } : s.run(value.call, value.mine)),
    [value.call, value.wrong ?? '', value.mine?.name ?? '', value.mine?.text ?? ''],
  );
  const asked = useLast(now);
  return {
    outcome:
      asked.state === 'ready'
        ? asked.value
        : asked.state === 'failed'
          ? { why: wordsFor(asked.error), kind: 'stopped' }
          : undefined,
    isNow: isNow && now.state !== 'waiting',
  };
}

export const EMPTY: Sheet = { view: 0 };

/**
 * What you try a function with: a field for each thing that goes in, or the whole call when you'd rather write
 * that. Without `takes` there's only the call. A call can have one of the names the function had `before`.
 */
export function triesOf(
  { call, given, whole }: Sheet,
  put: (parts: Partial<Sheet>) => void,
  { name, before = [], takes, start }: { name: string; before?: string[]; takes?: Takes[]; start: string },
) {
  const written = call ?? start;
  const found = takes && (written.trim() ? givenIn(written, [name, ...before]) : []);
  // one with more in it than there are fields would hide the rest
  const split = found && found.length <= takes!.length ? found : undefined;
  // and with less in it than it takes, or a hole, the fields would say something else than the call
  const fits = split && written.trim() && split.length >= leastOf(takes!) && split.every(Boolean);
  const at = given && takes && follow(given, takes).now;
  const values =
    takes && !whole && (given || fits) ? (at ? at.map((one) => one.value) : takes.map((_, i) => split![i] ?? '')) : undefined;
  // without anything changed it's what you wrote, unless that calls it by another name
  const now = values && (given || !givenIn(written, [name])) ? callOf(name, takes!, values) : { call: written };
  return {
    call: now.call,
    /** Why what's in the fields makes no call. */
    wrong: now.wrong?.why,
    fields: values && takes!.map((t, i) => ({ ...t, value: values[i], isWrong: now.wrong?.at === i })),
    /** Whether the fields can show the call. Without fields to go back to there's nothing. */
    canSplit: takes && !!(given || split),
    fill: (to: number, value: string) => put({ given: filled(given && follow(given, takes!), takes!, values!.map((v, i) => (i === to ? value : v))) }),
    write: (call: string) => put({ call, given: undefined, whole: true }),
    turn: () =>
      put(
        values
          ? // the fields stay as they are, for when you come back and wrote nothing
            { ...(now.call !== written && { call: now.call }), whole: true }
          : { given: given ?? (fits ? undefined : filled(undefined, takes!, split!)), whole: false },
      ),
    /** Another call altogether, such as one of its tests. */
    show: (call: string) => put({ call, given: undefined, whole: false }),
  };
}
export type Tries = ReturnType<typeof triesOf>;

/** Everything about the function that's open. Every tab has its own, so it's as you left it when you come back. */
export function useSheet({ id, kept, functions, start }: { id: string; kept: Kept; functions: Kept[]; start: string }) {
  const { tenant } = useStudio();
  const service = useService('functions');
  const act = useAct();
  const [drafts, setDraft, dropDraft] = useDrafts(tenant);
  const [sheets, setSheet, dropSheet] = useSheets(tenant);
  /** How the last save goes. */
  const [goes, setGoes] = useState<{ id: string; mood: Mood }>();

  const isNew = id === NEW;
  const draft = drafts[id];
  const { text, tests } = { ...kept, ...draft };
  const others = useMemo(() => functions.filter((f) => f.name !== kept.name), [functions, kept.name]);
  const known = useMemo(() => knownWith([...others, { name: kept.name, text }]), [others, kept.name, text]);
  const { value: parsed, mistake } = useMemo(() => read(text, known), [text, known]);
  const sheet = sheets[id] ?? EMPTY;
  const { last = kept.text } = sheet;
  const shape = useMemo(() => shapeOf([text, last, kept.text], known), [text, last, kept.text, known]);
  const put = (parts: Partial<Sheet>) => setSheet(id, { ...sheet, ...parts });
  /** The fields go along with the text. */
  const goTo = (text: string) => {
    const { takes } = shapeOf([text], known);
    const { given, had = [] } = sheet;
    put({
      last: shape.from,
      had: [...had.filter((name) => name !== shape.name), shape.name],
      given: given && takes ? follow(given, takes) : given,
    });
  };

  const edit = (parts: Draft) => {
    setGoes(undefined);
    const next = { text, tests, ...parts };
    const isBack = next.text === kept.text && JSON.stringify(next.tests) === JSON.stringify(kept.tests);
    setDraft(id, isBack ? undefined : next);
    if (parts.text !== undefined) goTo(parts.text);
  };
  const changed = isNew || !!draft;
  const one: Mine = { name: kept.name, text, tests };
  const settled = useSettled(one, SOON).value;
  const checked = useLast(
    useAsk('functions', async (s) => ({ of: settled, went: await s.test(settled) }), [JSON.stringify(settled)]),
  );
  /** How a test went. One you just wrote hasn't run yet, and `isOld` is with the text you had before. */
  const wentOf = ({ call, gives }: Test): (Checked & { isOld: boolean }) | undefined => {
    if (checked.state !== 'ready' || checked.value.of.name !== kept.name) return undefined;
    const { of, went } = checked.value;
    const found = went[of.tests.findIndex((t) => t.call === call && t.gives === gives)];
    return found && { ...found, isOld: of.text !== text };
  };
  const quiet = useSettled(text, WAIT).isNow;

  return {
    kept,
    isNew,
    text,
    tests,
    known,
    /** What it's called in its text, as long as that can be read. */
    name: parsed?.fn.name ?? kept.name,
    mark: parsed?.mark,
    /** What's wrong with it, once you stopped typing for a moment. */
    mistake: quiet ? mistake : undefined,
    isRight: !mistake,
    changed,
    canSave: changed && !mistake && text !== start,
    saves: goes?.id === id ? goes.mood : undefined,
    drafts,
    edit,
    undo: () => {
      setDraft(id, undefined);
      goTo(kept.text);
    },
    view: sheet.view,
    look: (view: number) => put({ view }),
    /** Until you change it, it's the first test, or a call that fits what goes in. */
    tries: triesOf(sheet, put, {
      ...shape,
      // a new one has no name yet, and one that's typed can be the name of another function on the way
      before: [kept.name, ...(sheet.had ?? [])].filter((name) => name && !known.has(name)),
      start: tests[0]?.call ?? shape.call,
    }),
    /** How each test went, as far as it ran. */
    checked: tests.map(wentOf),
    keepAsTest: (test: Test) => edit({ tests: [...tests, test] }),
    /** It gives back whether it worked. */
    save: async () => {
      const name = parsed!.fn.name;
      setGoes({ id, mood: 'loading' });
      const saved = await act(() => service.save(one), `Saved ${name}.`);
      setGoes(saved ? { id: name, mood: 'done' } : { id, mood: 'error' });
      if (!saved) return false;
      // under its name it goes on where it was
      dropDraft(id, draft, name);
      dropSheet(id, undefined, name);
      return true;
    },
    remove: async () => {
      if (!(await act(() => service.remove(kept.name), `Deleted ${kept.name}.`))) return false;
      setDraft(id, undefined);
      setSheet(id, undefined);
      return true;
    },
  };
}
export type OpenFunction = ReturnType<typeof useSheet>;

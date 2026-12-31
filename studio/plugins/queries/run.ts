import { useAsk, useService, type Asked as State } from '@lotaki/studio/ui';
import { useEffect, useRef, useState } from 'react';
import type { Asked } from './points';
import type { Parsed, QueryAnswer } from './share';

export type Run = Asked & { id: number; query: Parsed; at: string };
type Found = State<QueryAnswer | null>;
const NOTHING: Found = { state: 'waiting' };

let last = 0;
/** One time you ran it, and when that was. */
export const runOf = (asked: Asked, query: Parsed): Run => ({
  ...asked,
  query,
  id: ++last,
  at: new Date().toTimeString().slice(0, 5),
});

/**
 * The answers to what you ran, and the one to `run`. An answer stays what it was when you asked, unless
 * it's live. While a new one is on its way you still see the one before it, from the same query.
 */
export function useRun(runs: Run[], run: Run | undefined, live: boolean, watches: boolean) {
  const id = run?.id ?? 0;
  const now = useAsk(
    'queries',
    async (s) => (run ? s.run({ text: run.text, params: run.params }) : null),
    [id],
  );
  const [kept, setKept] = useState<Record<number, Found>>({});
  if (id && now.state !== 'waiting' && now !== kept[id] && (live || !kept[id]))
    setKept({ ...kept, [id]: now });

  const watch = useRef(useService('tables').watch);
  const table = watches && run?.query.table;
  useEffect(() => (table ? watch.current(table) : undefined), [table]);
  const before = runs.slice(runs.findIndex((r) => r.id === id)).find((r) => kept[r.id]);
  return { kept, answer: kept[before?.id ?? 0] ?? NOTHING };
}

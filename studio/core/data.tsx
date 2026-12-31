'use client';

import { useCallback, useContext, useEffect, useState, type ReactNode } from 'react';
import { StudioContext } from './context';
import { Sign } from './icon';
import { Refused, type Open, type Services } from './index';

/** What went wrong, in words. The server's own words if it refused. */
export const wordsFor = (error: unknown) =>
  error instanceof Refused ? error.message : `That didn't work. ${error instanceof Error ? error.message : ''}`;

export type Asked<T> =
  | { state: 'waiting' }
  | { state: 'ready'; value: T }
  | { state: 'failed'; error: unknown };
const WAITING = { state: 'waiting' } as const;

/** Gives you any service in the tenant and the branch you're in. */
export function useOpen(): Open {
  const { connection, tenant, branch } = useContext(StudioContext);
  return useCallback(
    (service) => connection.open(service, tenant, branch),
    [connection, tenant, branch],
  );
}
export const useService = <K extends keyof Services>(service: K) => useOpen()(service);

/**
 * Asks a service, and asks again when the data may have changed. Put whatever the question depends on
 * in `about`, such as the name of a table.
 */
export function useAsk<K extends keyof Services, T>(
  service: K,
  ask: (service: Services[K]) => Promise<T>,
  about: (string | number)[] = [],
): Asked<T> {
  const { tenant, branch, tick } = useContext(StudioContext);
  const open = useOpen();
  const question = JSON.stringify([service, tenant, branch, ...about]);
  const [answer, setAnswer] = useState<{ to: string } & Asked<T>>({ to: '', ...WAITING });
  useEffect(() => {
    let current = true;
    const settle = (asked: Asked<T>) => current && setAnswer({ to: question, ...asked });
    // in a promise from the start, so a service that throws at once is caught too
    Promise.resolve()
      .then(() => ask(open(service)))
      .then(
        (value) => settle({ state: 'ready', value }),
        (error) => settle({ state: 'failed', error }),
      );
    return () => {
      current = false;
    };
    // `ask` is a new function every time, and `question` says when it means something else
  }, [question, open, tick]);
  return answer.to === question ? answer : WAITING;
}

/** Something that's on its way. */
export const LOADING = (
  <p className="emp wait">
    <Sign of="wait" mood="loading" />
    Loading
  </p>
);

/** Shows an answer, or that it isn't there yet, or why you can't have it. */
export function Answer<T>({ of, children }: { of: Asked<T>; children: (value: T) => ReactNode }) {
  if (of.state === 'waiting') return LOADING;
  if (of.state === 'failed')
    return (
      <p className="emp">
        <Sign of="warn" mood="error" />
        {wordsFor(of.error)}
      </p>
    );
  return children(of.value);
}

/** Runs a change and tells you how it went. Without words it only says so when it didn't work. */
export function useAct() {
  const { say } = useContext(StudioContext);
  return useCallback(
    async (change: () => Promise<unknown>, words?: string) => {
      try {
        await change();
        if (words) say(words);
        return true;
      } catch (error) {
        say(wordsFor(error), 'error');
        return false;
      }
    },
    [say],
  );
}

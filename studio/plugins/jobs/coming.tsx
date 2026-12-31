'use client';

import { Go, Nothing, Part, Scroll, Sign } from '@lotaki/studio/ui';
import { fromNow, nextFor, whenWords, type Jobs } from './share';
import { timesWords, wentWrong } from './words';

/** What starts next, while nothing is open. A job is there once, with how often it comes in a day. */
export function Coming({ all: { jobs, planned, runs, zone, now } }: { all: Jobs }) {
  const next = [
    ...jobs
      .filter((j) => !j.paused)
      .flatMap((j) => {
        const [at] = nextFor(j.starts, now, 1);
        return at ? [{ at, rest: ['jobs', j.id], name: j.id, about: timesWords(j, zone), of: 'past' as const }] : [];
      }),
    ...planned.map((p) => ({
      at: p.at,
      rest: ['planned', p.id],
      name: p.calls,
      about: p.input ? `Once, for ${p.input}` : 'Once',
      of: 'date' as const,
    })),
  ].toSorted((a, b) => a.at - b.at);
  const wrong = runs.filter(wentWrong);
  if (!next.length && !wrong.length)
    return (
      <Nothing of="jobs" title="Nothing runs by itself yet">
        A job runs when a row changes, at set times, or once at a moment you pick. The ones in your code show up here.
      </Nothing>
    );
  return (
    <div className="win dtl cmg">
      <Scroll>
        {!!wrong.length && (
          <section>
            <Part name="Needs a look" />
            <ul>
              {wrong.map((r) => (
                <li key={r.id}>
                  <Go page="jobs" rest={['runs', r.id]}>
                    <Sign of="warn" />
                    <span>
                      <b>{r.job}</b>
                      <small>{r.result}</small>
                    </span>
                    <time>{fromNow(r.at, now)}</time>
                  </Go>
                </li>
              ))}
            </ul>
          </section>
        )}
        <section>
          <Part name="What starts next" />
          <ul>
            {next.map(({ at, rest, name, about, of }) => (
              <li key={rest.join('/')}>
                <Go page="jobs" rest={rest}>
                  <Sign of={of} />
                  <span>
                    <b>{name}</b>
                    <small>{about}</small>
                  </span>
                  <time>
                    {fromNow(at, now)}
                    <small>{whenWords(at, zone, now)}</small>
                  </time>
                </Go>
              </li>
            ))}
          </ul>
        </section>
      </Scroll>
    </div>
  );
}

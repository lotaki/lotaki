'use client';

import { Answer, Coloured, IconButton, Live, names, Pane, plural, Scroll, useStudio } from '@lotaki/studio/ui';
import { Explained, Result, Update } from './answer';
import type { Run } from './run';
import { EARLIER, type OpenQuery } from './sheet';

/** Under the text and what you fill in: the rows, how it got them, and the times you ran it. */
export function Found({ q }: { q: OpenQuery }) {
  const { branch } = useStudio();
  const { run, answer, stale, view, live, runs } = q;
  const found = run && answer.state === 'ready' ? answer.value : null;
  const updates = !!(run ?? runs[0])?.query.set;
  const note = found &&
    `${plural(found.rows.length, 'row')}${updates ? ', and nothing is written yet' : ''}${stale ? ', from before you changed it' : ''}`;
  return (
    <Pane
      label="What it found"
      className={names('qan', stale && 'old')}
      views={[
        updates ? 'Changes' : 'Rows',
        'How it ran',
        <>
          Runs<small>{runs.length}</small>
        </>,
      ]}
      value={view}
      onPick={q.look}
      note={note}
      actions={
        <Live
          on={live}
          disabled={!run || updates}
          tip={updates ? "An update can't be live" : live ? 'Stop following' : 'Follow it as rows change'}
          onChange={q.follow}
        />
      }
    >
      {view === EARLIER ? (
        <Earlier q={q} />
      ) : !run ? (
        <p className="emp" role="status">
          {q.wrote ||
            (q.missing.length
              ? `Fill in ${q.missing.map((p) => `$${p.name}`).join(' and ')} to run it. An empty one is an error, so nothing runs by accident.`
              : 'Run it, and the rows show up here.')}
        </p>
      ) : (
        <Answer of={answer}>
          {(found) =>
            found &&
            (view ? (
              <Explained query={run.query} answer={found} />
            ) : run.query.set ? (
              <Update
                table={run.query.table}
                answer={found}
                may={q.writes}
                onWrite={() => {
                  const rows = plural(new Set(found.changes.map((c) => c.key)).size, 'row');
                  return q.write(run, found.changes, `Wrote ${rows} to ${branch || 'main'}.`);
                }}
              />
            ) : (
              <Result key={run.id} table={run.query.table} answer={found} />
            ))
          }
        </Answer>
      )}
    </Pane>
  );
}

/** Every time you ran it, the last one first. */
function Earlier({ q }: { q: OpenQuery }) {
  const { runs, run, kept, text } = q;
  if (!runs.length) return <p className="emp">Every time you run it, it goes in this list.</p>;
  const words = (r: Run) => {
    const answer = kept[r.id];
    if (answer?.state !== 'ready') return '';
    return r.query.set ? plural(answer.value!.changes.length, 'change') : plural(answer.value!.rows.length, 'row');
  };
  return (
    <Scroll className="qrn">
      <ul>
        {runs.map((r) => (
          <li key={r.id} className={names(r.id === run?.id && 'on')}>
            <button type="button" aria-pressed={r.id === run?.id} onClick={() => q.show(r)}>
              <time>{r.at}</time>
              <code className="ln1">
                <Coloured text={r.text} language="dql" />
              </code>
              <small>{words(r)}</small>
            </button>
            {r.text !== text && (
              <IconButton
                of="undo"
                label={`Bring back the text of ${r.at}`}
                tip="Bring this text back"
                onClick={() => q.bring(r)}
              />
            )}
          </li>
        ))}
      </ul>
    </Scroll>
  );
}

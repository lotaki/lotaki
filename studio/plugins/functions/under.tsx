'use client';

import { Coloured, Go, IconButton, names, Note, Pane, Scroll, Sign } from '@lotaki/studio/ui';
import { useState } from 'react';
import { MARKS } from './marks';
import type { Checked } from './share';
import type { OpenFunction } from './sheet';
import { Field, Short } from './try';

/** Under it: its tests, what uses it, and what it was before. */
export function Under({ f }: { f: OpenFunction }) {
  const { kept, tests, checked, view } = f;
  const wrong = checked.filter((c) => c && !c.right).length;
  const views = [
    <>
      Tests
      <small className={names(wrong > 0 && 'fbd')} aria-busy={checked.some((c) => c?.isOld)}>
        {wrong ? `${wrong} of ${tests.length} wrong` : tests.length}
      </small>
    </>,
    // a new one has no past, and nobody calls it
    ...(f.isNew
      ? []
      : [
          <>
            Used by<small>{kept.usedBy.length}</small>
          </>,
        ]),
    ...(f.isNew || kept.from === 'code'
      ? []
      : [
          <>
            Versions<small>{kept.versions.length}</small>
          </>,
        ]),
  ];
  const Shown = [Tests, UsedBy, Versions][view];
  const note =
    view === 0 && tests.length > 0 && kept.from === 'here'
      ? wrong
        ? "You can't save it like this."
        : 'They run while you type.'
      : undefined;
  return (
    <Pane label="About this function" className="fun" views={views} value={view} onPick={f.look} note={note}>
      <Scroll className="fus">
        <Shown f={f} />
      </Scroll>
    </Pane>
  );
}
type Shows = { f: OpenFunction };

function Tests({ f }: Shows) {
  const { tests, checked, kept, edit } = f;
  const isFixed = kept.from === 'code';
  const put = (i: number, parts: Partial<(typeof tests)[number]>) =>
    edit({ tests: tests.map((t, n) => (n === i ? { ...t, ...parts } : t)) });
  return (
    <>
      {tests.length > 0 ? (
        <table className="fte">
          <thead>
            <tr>
              <th scope="col">This call</th>
              <th scope="col">Has to give</th>
              <th scope="col">How it went</th>
              <th scope="col">
                <span className="sr">What you can do with it</span>
              </th>
            </tr>
          </thead>
          <tbody>
            {tests.map(({ call, gives }, i) => (
              <tr key={i}>
                <td>
                  {isFixed ? (
                    <code>{call}</code>
                  ) : (
                    <Field label={`Call ${i + 1}`} value={call} onChange={(call) => put(i, { call })} />
                  )}
                </td>
                <td>
                  {isFixed ? (
                    <code>{gives}</code>
                  ) : (
                    <Field label={`What call ${i + 1} has to give`} value={gives} onChange={(gives) => put(i, { gives })} />
                  )}
                </td>
                <td>
                  <Went of={checked[i]} />
                </td>
                <td>
                  <IconButton of="run" label={`Try call ${i + 1}`} tip="Try this one" onClick={() => f.tries.show(call)} />
                  {!isFixed && (
                    <IconButton
                      of="remove"
                      label={`Take out test ${i + 1}`}
                      tip="Take it out"
                      onClick={() => edit({ tests: tests.filter((_, n) => n !== i) })}
                    />
                  )}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      ) : (
        <p className="emp">No tests yet. Each one is a call and what it has to give.</p>
      )}
      {!isFixed && (
        <div className="fta">
          <IconButton of="add" label="Add a test" onClick={() => f.keepAsTest({ call: f.tries.call, gives: '' })} />
        </div>
      )}
    </>
  );
}
function Went({ of }: { of?: Checked & { isOld: boolean } }) {
  if (!of) return <span className="fwt">Not run yet</span>;
  const { right, gave, isOld } = of;
  if (right)
    return (
      <span className="fwt ok" aria-busy={isOld}>
        <Sign of="yes" />
        Right
      </span>
    );
  return (
    <span className={names('fwt', gave.why === undefined || gave.kind !== 'later' ? 'fbd' : '')} aria-busy={isOld}>
      <Sign of={gave.why !== undefined && gave.kind === 'later' ? 'about' : 'warn'} />
      {gave.why ?? (
        <span>
          Gave <Short text={gave.value} />
        </span>
      )}
    </span>
  );
}

function UsedBy({ f }: Shows) {
  const { usedBy, name } = f.kept;
  return (
    <>
      {usedBy.length > 0 ? (
        <ul className="fub">
          {usedBy.map((by) => (
            <li key={by}>
              <Go page="functions" rest={[by]}>
                <code>{by}</code>
                <small>One of your functions</small>
              </Go>
            </li>
          ))}
        </ul>
      ) : (
        <p className="emp">None of your other functions calls {name}.</p>
      )}
      {f.isRight && (
        <p className="fmk">
          <b>{MARKS[f.mark ?? 'stable'].name}.</b> {MARKS[f.mark ?? 'stable'].about}
        </p>
      )}
      <Note of="about">
        It's planned that queries, columns, rules and agents show up here too. Who may run a function, and how Lotaki
        keeps one, isn't settled yet.
      </Note>
    </>
  );
}

function Versions({ f }: Shows) {
  const [open, setOpen] = useState(-1);
  const { versions } = f.kept;
  return (
    <ol className="fvs">
      {versions.map(({ text, by, when }, i) => (
        <li key={versions.length - i}>
          <div>
            <button type="button" aria-expanded={open === i} onClick={() => setOpen(open === i ? -1 : i)}>
              <Sign of="next" />
              <b>Version {versions.length - i}</b>
              <small>
                {by} {when}
              </small>
            </button>
            {text === f.text ? (
              <span>What you have now</span>
            ) : (
              <IconButton of="undo" label={`Bring version ${versions.length - i} back`} tip="Bring it back" onClick={() => f.edit({ text })} />
            )}
          </div>
          {open === i && <Code text={text} />}
        </li>
      ))}
    </ol>
  );
}
/** DTL that you only read. */
export const Code = ({ text }: { text: string }) => (
  <pre className="fco">
    <Coloured text={text} language="dtl" />
  </pre>
);

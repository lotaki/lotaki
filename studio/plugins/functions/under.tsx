'use client';

import { Coloured, IconButton, names, Note, Pane, plural, Scroll, Sign, Go } from '@lotaki/studio/ui';
import { useState } from 'react';
import { MARKS } from './marks';
import type { Checked, Outcome } from './share';
import { useOutcome, type OpenFunction } from './sheet';

/** Under the text: a call to try, its tests, what uses it, and what it was before. */
export function Under({ f, stands }: { f: OpenFunction; stands?: string }) {
  const { kept, tests, checked, view } = f;
  const wrong = checked.filter((c) => c && !c.right).length;
  const views = [
    'Try it',
    <>
      Tests<small className={names(wrong > 0 && 'fbd')}>{wrong ? `${wrong} of ${tests.length} wrong` : tests.length}</small>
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
  const Shown = [Try, Tests, UsedBy, Versions][view];
  return (
    <Pane label="About this function" className="fun" views={views} value={view} onPick={f.look} note={<code className="fsi">{f.signature}</code>}>
      <Scroll className="fus">
        <Shown f={f} stands={stands} />
      </Scroll>
    </Pane>
  );
}
type Shows = { f: OpenFunction; stands?: string };

/** One line to write a call in, and what comes out. */
export function CallLine({
  call,
  outcome,
  isNow,
  onCall,
  onKeep,
}: {
  call: string;
  outcome?: Outcome;
  /** Whether that's the answer to this call, and not to the one before. */
  isNow: boolean;
  onCall: (call: string) => void;
  /** Keeps it as a test, for one of yours. */
  onKeep?: () => void;
}) {
  const has = outcome?.why === undefined && outcome;
  const keeps = has && !has.loose;
  return (
    <div className="ftr">
      <label htmlFor="function-call">Write a call. The answer comes by itself.</label>
      <div>
        <input
          id="function-call"
          value={call}
          spellCheck={false}
          autoComplete="off"
          autoCapitalize="off"
          autoCorrect="off"
          onChange={(e) => onCall(e.target.value)}
        />
        {onKeep && (
          <IconButton of="add" label="Keep as a test" disabled={!isNow || !keeps} onClick={onKeep} />
        )}
      </div>
      <output htmlFor="function-call" aria-busy={!isNow}>
        {outcome && <Gave outcome={outcome} />}
        {onKeep && has && has.loose && <small>You can't keep it as a test, because it doesn't read back as the same.</small>}
      </output>
    </div>
  );
}
/** So many characters of an answer are enough to see what it is, and the page stays quick. */
const MOST = 5000;
const Short = ({ text }: { text: string }) => (
  <>
    <code>{text.slice(0, MOST)}</code>
    {text.length > MOST && <small>and {plural(text.length - MOST, 'more character')}</small>}
  </>
);
/** What came out, or why nothing did. */
const Gave = ({ outcome }: { outcome: Outcome }) =>
  outcome.why === undefined ? (
    <>
      <Short text={outcome.value} />
      <small>{outcome.type}</small>
    </>
  ) : (
    <span className={names(outcome.kind !== 'later' && 'fbd')}>
      <Sign of={outcome.kind === 'later' ? 'about' : 'warn'} />
      {outcome.why}
    </span>
  );
/** Why now() gives the same all the time. */
export const Stands = ({ at }: { at?: string }) =>
  at && <Note of="past">In this example it's always {at}, so an answer that uses the clock stays the same.</Note>;

function Try({ f, stands }: Shows) {
  const { kept, text, call, mark } = f;
  const { outcome, isNow } = useOutcome(call, { name: kept.name, text });
  const isKept = f.tests.some((t) => t.call === call);
  return (
    <>
      <CallLine
        call={call}
        outcome={outcome}
        isNow={isNow}
        onCall={f.try}
        onKeep={
          kept.from === 'code' || isKept
            ? undefined
            : () => {
                f.keepAsTest({ call, gives: outcome!.value! });
                f.look(1);
              }
        }
      />
      {f.isRight && (
        <p className="fmk">
          <b>{MARKS[mark ?? 'stable'].name}.</b> {MARKS[mark ?? 'stable'].about}
        </p>
      )}
      {mark === 'clock' && <Stands at={stands} />}
    </>
  );
}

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
              {!isFixed && (
                <th scope="col">
                  <span className="sr">Take it out</span>
                </th>
              )}
            </tr>
          </thead>
          <tbody>
            {tests.map(({ call, gives }, i) => (
              <tr key={i}>
                {isFixed ? (
                  <>
                    <td>
                      <code>{call}</code>
                    </td>
                    <td>
                      <code>{gives}</code>
                    </td>
                  </>
                ) : (
                  <>
                    <td>
                      <input aria-label={`Call ${i + 1}`} value={call} spellCheck={false} autoComplete="off" onChange={(e) => put(i, { call: e.target.value })} />
                    </td>
                    <td>
                      <input aria-label={`What call ${i + 1} has to give`} value={gives} spellCheck={false} autoComplete="off" onChange={(e) => put(i, { gives: e.target.value })} />
                    </td>
                  </>
                )}
                <td>
                  <Went of={checked[i]} />
                </td>
                {!isFixed && (
                  <td>
                    <IconButton of="remove" label={`Take out test ${i + 1}`} tip="Take it out" onClick={() => edit({ tests: tests.filter((_, n) => n !== i) })} />
                  </td>
                )}
              </tr>
            ))}
          </tbody>
        </table>
      ) : (
        <p className="emp">No tests yet. Each one is a call and what it has to give.</p>
      )}
      {!isFixed && (
        <div className="fta">
          <IconButton of="add" label="Add a test" onClick={() => f.keepAsTest({ call: f.call, gives: '' })} />
          <p>They run while you type. You can't save it while one gives something else.</p>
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

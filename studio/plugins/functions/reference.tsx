'use client';

import { names, Note, Scroll, useStudio } from '@lotaki/studio/ui';
import { useSheets } from './drafts';
import { MARKS } from './marks';
import { type BuiltIn } from './share';
import { useOutcome } from './sheet';
import { CallLine, Code, Stands } from './under';

/** What a value looks like that has nothing in it. */
const NOTHING = ['null', '""', '[]'];

/** One that comes with DTL: how to call it, what it does, and what to look out for. */
export function BuiltInPage({ of, canRun, stands }: { of: BuiltIn; canRun: boolean; stands?: string }) {
  const { name, signature, about, example, empty, errors, also, mark, warn } = of;
  const { name: kind, about: means } = MARKS[mark ?? 'stable'];
  return (
    <Scroll className="fbi">
      <article>
        <h2 aria-label={name}>
          {signature.split(' or ').map((way) => (
            <Code key={way} text={way} />
          ))}
        </h2>
        <p>{about}.</p>
        {warn && (
          <Note of="warn" asks>
            {warn}
          </Note>
        )}
        <dl>
          {example && (
            <>
              <dt>For example</dt>
              <dd className="fex">
                <Code text={example[0]} />
                <span>gives</span>
                <Code text={example[1]} />
              </dd>
            </>
          )}
          {empty && (
            <>
              <dt>With nothing in it</dt>
              <dd>
                {empty.length === 1 ? (
                  <>
                    <Empty gives={empty[0]} /> for <code>null</code>, <code>""</code> and <code>[]</code>
                  </>
                ) : (
                  <ul>
                    {empty.map((gives, i) => (
                      <li key={i}>
                        <Empty gives={gives} /> for <code>{NOTHING[i]}</code>
                      </li>
                    ))}
                  </ul>
                )}
              </dd>
            </>
          )}
          {errors && (
            <>
              <dt>Can stop with</dt>
              <dd className="fcs">
                {errors.map((e) => (
                  <code key={e}>{e}</code>
                ))}
              </dd>
            </>
          )}
          {also && (
            <>
              <dt>Also called</dt>
              <dd className="fcs">
                {also.map((a) => (
                  <code key={a}>{a}</code>
                ))}
              </dd>
            </>
          )}
          <dt>{kind}</dt>
          <dd>{means}</dd>
        </dl>
        <h3>Try it</h3>
        {canRun ? (
          <TryBuiltIn name={name} start={example?.[0] ?? `${name}()`} />
        ) : (
          <p className="fno">This example can't run it. It's part of DTL, so Lotaki will.</p>
        )}
        {canRun && mark === 'clock' && <Stands at={stands} />}
      </article>
    </Scroll>
  );
}
/** `error bad_value` is an error, and anything else is a value. */
const Empty = ({ gives }: { gives: string }) => {
  const error = gives.startsWith('error ');
  return (
    <>
      {error && 'The error '}
      <code className={names(error && 'fbd')}>{gives.replace('error ', '')}</code>
    </>
  );
};
function TryBuiltIn({ name, start }: { name: string; start: string }) {
  const [sheets, setSheet] = useSheets(useStudio().tenant);
  const call = sheets[name]?.call ?? start;
  return <CallLine call={call} {...useOutcome(call)} onCall={(call) => setSheet(name, { view: 0, call })} />;
}

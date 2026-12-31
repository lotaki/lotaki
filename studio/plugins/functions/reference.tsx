'use client';

import { names, Note, Scroll, useStudio } from '@lotaki/studio/ui';
import { useSheets } from './drafts';
import { MARKS } from './marks';
import { callWith, type BuiltIn, type Takes } from './share';
import { EMPTY, triesOf, useOutcome } from './sheet';
import { Stands, Try } from './try';
import { Code } from './under';

/** What a value looks like that has nothing in it. */
const NOTHING = ['null', '""', '[]'];

/** One that comes with DTL: how to call it, what it does, and what to look out for. */
export function BuiltInPage({ of, canRun, stands }: { of: BuiltIn; canRun: boolean; stands?: string }) {
  const { name, signature, about, example, empty, errors, also, mark, warn } = of;
  const { name: kind, about: means } = MARKS[mark ?? 'stable'];
  return (
    <div className="fnw">
      <div className="fnn one">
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
              {example && !canRun && (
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
          </article>
        </Scroll>
        {canRun ? (
          <TryBuiltIn of={of} stands={stands} />
        ) : (
          <section className="pne fty" aria-label="Try it">
            <div className="pnh">
              <h2>Try it</h2>
            </div>
            <p className="emp">This example can't run it. It's part of DTL, so Lotaki will.</p>
          </section>
        )}
      </div>
    </div>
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
/** What goes in, by its signature. One that takes any number of things, or that you can call in two ways, has no fields. */
function takesOf(signature: string): Takes[] | undefined {
  const [, all] = /^[^(]+\(([^)]*)\) -> \S+$/.exec(signature) ?? [];
  if (all === undefined || all.includes('...')) return undefined;
  return all
    .split(', ')
    .filter(Boolean)
    .map((name) => (name.endsWith('?') ? { name: name.slice(0, -1), canSkip: true } : { name }));
}
function TryBuiltIn({ of: { name, signature, example, mark }, stands }: { of: BuiltIn; stands?: string }) {
  const [sheets, setSheet] = useSheets(useStudio().tenant);
  const sheet = sheets[name] ?? EMPTY;
  const takes = takesOf(signature);
  const tries = triesOf(sheet, (parts) => setSheet(name, { ...sheet, ...parts }), {
    name,
    takes,
    start: example?.[0] ?? callWith(name, takes ?? [], []),
  });
  return (
    <Try tries={tries} {...useOutcome(tries)}>
      {mark === 'clock' && <Stands at={stands} />}
    </Try>
  );
}

'use client';

import { Go, IconButton, names, Note, plural, Scroll, Sign } from '@lotaki/studio/ui';
import { useId, type ReactNode } from 'react';
import { BUILT_IN, type Outcome, type Step } from './share';
import type { Tries } from './sheet';

/** Next to a function: what goes in, what comes out, and what each step made of it. */
export function Try({
  tries,
  outcome,
  isNow,
  mine = [],
  onKeep,
  children,
}: {
  tries: Tries;
  outcome?: Outcome;
  /** Whether that's the answer to this call, and not to the one before. */
  isNow: boolean;
  /** The names of yours, which a step can be. */
  mine?: string[];
  /** Keeps it as a test, for one of yours. */
  onKeep?: () => void;
  children?: ReactNode;
}) {
  const { call, fields, canSplit } = tries;
  const id = useId();
  const has = outcome?.why === undefined && outcome;
  const keeps = has && !has.loose;
  const steps = outcome?.steps ?? [];
  return (
    <section className="pne fty" aria-label="Try it">
      <div className="pnh">
        <h2>Try it</h2>
        {canSplit !== undefined && (
          <IconButton
            of="change"
            label="Write the whole call"
            tip={
              fields
                ? 'Write the whole call'
                : canSplit
                  ? 'Back to one field for each'
                  : 'This call has more in it than the fields can show'
            }
            aria-pressed={!fields}
            disabled={!fields && !canSplit}
            onClick={tries.turn}
          />
        )}
        {onKeep && <IconButton of="test" label="Keep as a test" disabled={!isNow || !keeps} onClick={onKeep} />}
      </div>
      <Scroll>
        <div className="ftr">
          {fields ? (
            fields.map(({ name, type, start, canSkip, value, isWrong }, i) => (
              <label key={i}>
                <span id={`${id}${i}`}>
                  <code>{name}</code>
                  {type && <code>{type}</code>}
                  {start ? <small>{start} if you leave it out</small> : canSkip && <small>You can leave it out</small>}
                </span>
                <Field
                  label={name}
                  aria-describedby={`${id}${i}`}
                  aria-invalid={isWrong || undefined}
                  value={value}
                  placeholder={start || canSkip ? undefined : 'null'}
                  onChange={(to) => tries.fill(i, to)}
                />
              </label>
            ))
          ) : (
            <label>
              <span>The call</span>
              <Field label="The call" value={call} onChange={tries.write} />
            </label>
          )}
          {fields?.length === 0 && <p>Nothing goes into this one.</p>}
        </div>
        <output className="fgv" aria-busy={!isNow}>
          {outcome && <Gave outcome={outcome} />}
          {onKeep && has && has.loose && <small>You can't keep it as a test, because {LOOSE[has.loose]}.</small>}
        </output>
        {steps.length > 1 && (
          <div className="fsp" aria-busy={!isNow}>
            <h3>Step by step</h3>
            <ol>
              {steps.map((step, i) => (
                <StepLine key={i} step={step} isMine={mine.includes(step.by!)} />
              ))}
            </ol>
          </div>
        )}
        {children}
      </Scroll>
    </section>
  );
}
const LOOSE = {
  random: 'it can be something else the next time',
  long: "it's too long",
  other: "it doesn't read back as the same",
};
/** A line of DTL. */
export const Field = ({
  label,
  onChange,
  ...rest
}: {
  label: string;
  value: string;
  placeholder?: string;
  'aria-describedby'?: string;
  'aria-invalid'?: true;
  onChange: (to: string) => void;
}) => (
  <input
    aria-label={label}
    {...rest}
    spellCheck={false}
    autoComplete="off"
    autoCapitalize="off"
    autoCorrect="off"
    onChange={(e) => onChange(e.target.value)}
  />
);

const StepLine = ({ step: { text, name, by, gives, long, stays, further, stopped }, isMine }: { step: Step; isMine: boolean }) => (
  <li>
    <p>
      {name && <b>{name} = </b>}
      {by && (isMine || BUILT_IN.has(by)) ? (
        <>
          <Go className="lk" page="functions" rest={[by]}>
            {by}
          </Go>
          {text.slice(by.length)}
        </>
      ) : (
        text
      )}
    </p>
    {gives === undefined ? (
      <small className={names(stopped && 'fbd')}>{stopped ? 'It stopped here' : "It didn't get here"}</small>
    ) : stays ? (
      <small>Stays the same</small>
    ) : further ? (
      <small>It changed further in than you can see here</small>
    ) : (
      <>
        <code>{gives}</code>
        {long && <small>{plural(long, gives.startsWith('"') ? 'character' : 'value')} altogether</small>}
      </>
    )}
  </li>
);

/** So many characters of an answer are enough to see what it is, and the page stays quick. */
const MOST = 5000;
export const Short = ({ text }: { text: string }) => (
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

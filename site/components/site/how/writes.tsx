'use client';

import { useState } from 'react';
import { RAMP, RED, SUN, TEAL } from '../paper/colors';
import { pile, type Picture } from '../paper/types';
import { Chapter } from '../story';
import { Cells, Options, Segmented, type Tone } from '../ui';

/* ---------- two people, one row ---------- */

/** `what` starts with its own space, because one of them is "Mika's block". */
type Step = { who: string; what: string; result: string; tone: Tone | 'o' };
const CLASHES: { name: string; result: string; tone: Tone; steps: Step[]; caption: string }[] = [
  {
    name: 'Both change the status',
    result: 'Runs again',
    tone: 'a',
    steps: [
      { who: 'Jo', what: ' sets it to In progress', result: 'LSN 48,220', tone: 'k' },
      {
        who: 'Mika',
        what: ' wanted Solved, but the ticket has changed since Mika read it',
        result: 'Held',
        tone: 'o',
      },
      {
        who: 'Mika',
        what: "'s block runs again on Jo's version and sets Solved",
        result: 'LSN 48,221',
        tone: 'k',
      },
    ],
    caption: "Mika's block ran twice. Both changes are in the log, in order.",
  },
  {
    name: 'Mika saves a form opened ten minutes ago',
    result: 'Refused',
    tone: 'n',
    steps: [
      { who: 'Jo', what: ' changes the due date to 14 January', result: 'LSN 48,220', tone: 'k' },
      { who: 'Mika', what: ' saves the old form', result: 'Refused', tone: 'o' },
      {
        who: 'Mika',
        what: ' is told that Jo moved the due date, and gets to look first',
        result: 'No change',
        tone: 'mu',
      },
    ],
    caption: "The old form never landed, so Jo's date is safe.",
  },
  {
    name: 'Both add one to the view count',
    result: 'Both land',
    tone: 'k',
    steps: [
      { who: 'Jo', what: ' adds one', result: 'LSN 48,220', tone: 'k' },
      { who: 'Mika', what: ' adds one', result: 'LSN 48,221', tone: 'k' },
    ],
    caption: 'Adding combines, so nobody waits and nothing runs twice.',
  },
];
const REFUSED = 1;
const COMBINED = 2;

export function ClashChapter() {
  const [picked, setPicked] = useState(0);
  const clash = CLASHES[picked];
  const refused = picked === REFUSED;
  const picture: Picture = {
    view: { seed: 12, x: 0.44, rx: 0.4 },
    sheets: [
      ...pile(6, (i) => ({ c: TEAL[i] }), 0.52),
      { id: 10, t: 0.6, c: SUN[1] },
      {
        id: 11,
        t: refused ? 0.6 : 0.7,
        c: RED[3],
        outline: refused,
        x: refused ? 0.42 : picked === COMBINED ? 0.1 : 0,
        y: refused ? 0.14 : 0,
      },
    ],
    caption: clash.caption,
  };
  return (
    <Chapter
      id="clash"
      picture={picture}
      title={
        <>
          <span>Two people save the same ticket.</span> Nobody&apos;s work disappears.
        </>
      }
    >
      <div className="two">
        <Options
          label="What they both do"
          options={CLASHES.map((c) => ({ name: c.name, note: c.result, tone: c.tone }))}
          value={picked}
          onPick={setPicked}
        />
        <ol className="res tl" role="status">
          {clash.steps.map((s, i) => (
            <li key={i}>
              <span>
                <b>{s.who}</b>
                {s.what}
              </span>
              <span className={s.tone}>{s.result}</span>
            </li>
          ))}
        </ol>
      </div>
      <Cells
        cells={[
          [
            'eye',
            'It remembers what you read',
            'Every key and range your block looks at is written down, so a clash means something you relied on has really changed.',
          ],
          [
            'repeat',
            'A block can run twice',
            "That's the price of not locking anything, so don't send an email from inside one.",
          ],
        ]}
      />
    </Chapter>
  );
}

/* ---------- how safe a write is, and what breaks ---------- */

/** What each accident costs: 0 is nothing, 1 the last moments, 2 the disk. */
const LEVELS = [
  { name: 'disk', what: "You get an answer once it's flushed to disk.", losses: [0, 0, 2] },
  {
    name: 'soon(50ms)',
    what: "You get an answer as soon as it's handed to the operating system, and it's flushed within 50 ms.",
    losses: [0, 1, 2],
  },
  {
    name: 'copies',
    what: 'You get an answer once most of three machines have flushed it. This one comes in version 1.1.',
    losses: [0, 0, 0],
  },
];
const ACCIDENTS = ['The program crashes', 'The power goes', 'The disk dies'];
const LOSSES: { name: string; tone: Tone; caption: string }[] = [
  { name: 'Nothing lost', tone: 'k', caption: 'Every sheet is still there.' },
  {
    name: 'Up to the last 50 ms',
    tone: 'a',
    caption: 'The last couple of sheets never reached the disk.',
  },
  { name: 'What was only on that disk', tone: 'n', caption: "Only what you'd backed up is left." },
];

export function SafetyChapter() {
  const [level, setLevel] = useState(1);
  const [accident, setAccident] = useState(1);
  const { losses, what } = LEVELS[level];
  const loss = losses[accident];
  const picture: Picture = {
    view: { seed: 13 },
    sheets: pile(10, (i) => ({
      c: RAMP[(i + 1) % RAMP.length],
      outline: (loss === 2 && i > 1) || (loss === 1 && i > 7),
    })),
    caption: LOSSES[loss].caption,
  };
  return (
    <Chapter
      id="safe"
      picture={picture}
      title={
        <>
          <span>You decide how safe a write is.</span> Then something goes wrong.
        </>
      }
    >
      <div className="win">
        <Segmented
          className="flat tri"
          label="When you get an answer"
          options={LEVELS.map((l) => (
            <code key={l.name}>{l.name}</code>
          ))}
          value={level}
          onPick={setLevel}
        />
        <p className="ln2" role="status">
          {what}
        </p>
        <Options
          label="What goes wrong"
          options={ACCIDENTS.map((name, i) => ({
            name,
            note: LOSSES[losses[i]].name,
            tone: LOSSES[losses[i]].tone,
          }))}
          value={accident}
          onPick={setAccident}
        />
      </div>
      <p className="mu">
        Whichever you pick, a transaction is never half applied and the order is never mixed up.{' '}
        <code>disk</code> is the default, and you can change it for a single write.
      </p>
    </Chapter>
  );
}

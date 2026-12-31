'use client';

import { useRef, useState } from 'react';
import { Icon } from '../icon';
import { RED, SUN, TEAL } from '../paper/colors';
import { pile, type Picture } from '../paper/types';
import { Chapter } from '../story';
import { Cells, Code } from '../ui';

/* ---------- cut the power in the middle of a write ---------- */

const STEPS = [
  'Your block runs against a snapshot',
  'Nobody else changed what it read',
  'It gets the next LSN and joins a batch',
  'The batch is flushed to disk',
  'Readers see it and your code gets its answer',
];
const FLUSHED = 3;
const ANSWERED = 4;

export function WriteChapter() {
  const [cut, setCut] = useState(2);
  const saved = cut >= FLUSHED;
  const answered = cut >= ANSWERED;
  const cell = saved ? <span className="k">Refunded</span> : <span className="mu">Paid twice</span>;

  const picture: Picture = {
    view: { y: 0.55, ry: 0.37, seed: 1 },
    sheets: [
      ...pile(7, (i) => ({ c: TEAL[i] }), 0.66),
      saved
        ? { id: 7, t: 0.7, c: SUN[1] }
        : { id: 7, t: 0.7, c: SUN[1], outline: true, x: 0.1, y: 0.24, lift: 0.5 },
    ],
    caption: saved
      ? '48,220 is on disk, so it survives.'
      : "48,220 never reached the disk, so it's gone.",
  };

  return (
    <Chapter
      id="write"
      picture={picture}
      title={
        <>
          <span>A write changes the row, its indexes and the log.</span> Lose power and you keep all
          three, or none.
        </>
      }
    >
      <div className="two">
        <div>
          <h3>Your code</h3>
          <Code
            label="A write in Rust"
            text={`acme.<b>write</b>(async move |tx| {
    let mut invoice = tx.get(id).await?;
    invoice.status = Refunded;
    tx.save(&invoice).await?;
    tx.insert(Note::new(
        id, "Second payment refunded",
    )).await
}).await?;`}
          />
        </div>
        <div>
          <h3 id="cut-label">Cut the power after</h3>
          <div className="cut" role="group" aria-labelledby="cut-label">
            {STEPS.map((step, i) => (
              <button key={step} type="button" aria-pressed={i === cut} onClick={() => setCut(i)}>
                <Icon name="zap-off" />
                <span>{step}</span>
              </button>
            ))}
          </div>
        </div>
        <ul className="sts">
          <li>
            <small>Row</small>
            {cell}
          </li>
          <li>
            <small>Its indexes</small>
            {cell}
          </li>
          <li>
            <small>The log</small>
            {saved ? (
              <span className="k">48,220 written</span>
            ) : (
              <span className="mu">Ends at 48,219</span>
            )}
          </li>
          <li>
            <small>Your code</small>
            {answered ? (
              <span className="k">Told it saved</span>
            ) : (
              <span className="o">No answer</span>
            )}
          </li>
        </ul>
        <p role="status">
          {answered
            ? 'Your code already heard back, and everything it was told about is on disk.'
            : saved
              ? 'On disk before the power went, so it survives. Your code never heard back, though, so look before you send it again.'
              : 'Nothing was half done. The invoice is as it was, and your code knows it never got an answer.'}
        </p>
      </div>
      <Cells
        cells={[
          [
            'hard-drive',
            'One flush',
            "They go to disk as one batch, so the log can't disagree with the row.",
          ],
          [
            'rotate-ccw',
            'No version numbers to carry',
            'If someone changed that invoice first, your block runs again.',
          ],
          [
            'search',
            'You read your own writes',
            'Search included. The client sends along the last position it was given.',
          ],
          [
            'repeat',
            'Safe to send again',
            "When the connection drops and you don't know if it saved, send the same write key and you get the first answer back.",
          ],
        ]}
      />
    </Chapter>
  );
}

/* ---------- a branch and its merge ---------- */

const INVOICES: { id: string; live: string; branch?: string; since?: string }[] = [
  { id: 'INV-2207', live: '$1,240.00' },
  { id: 'INV-2211', live: '$860.00', branch: '$877.20' },
  { id: 'INV-2214', live: '$310.00', branch: '$316.20' },
  { id: 'INV-2219', live: '$2,400.00' },
  { id: 'INV-2220', live: '$500.00', branch: '$510.00', since: '$450.00' },
];

export function BranchChapter() {
  const [stage, setStage] = useState<'apart' | 'clash' | 'merged'>('apart');
  const [tookBranch, setTookBranch] = useState(false);
  const again = useRef<HTMLButtonElement>(null);
  const merged = stage === 'merged';

  const merge = (branch: boolean) => {
    setTookBranch(branch);
    setStage('merged');
    // the button that was pressed is gone, so focus moves to what you can do next
    requestAnimationFrame(() => again.current?.focus({ preventScroll: true }));
  };

  /* the branch keeps outlines of its parent's sheets and only stores its own */
  const APART = 1.32;
  const picture: Picture = {
    view: { x: 0.31, rx: 0.29, ry: 0.38, seed: 2 },
    sheets: [
      ...pile(5, (i) => ({ c: TEAL[i] }), 0.44),
      { id: 5, t: 0.54, c: TEAL[6] },
      ...pile(5, (i) => ({ c: TEAL[i + 2], x: APART, outline: true, hidden: merged }), 0.44, 10),
      ...[0, 1, 2].map((i) => ({
        id: 20 + i,
        c: SUN[i * 2],
        t: (merged ? 0.62 : 0.54) + i * 0.09,
        x: merged ? 0 : APART,
        hidden: merged && i === 2 && !tookBranch,
      })),
    ],
    caption: merged
      ? `The branch's ${tookBranch ? 'three' : 'two'} sheets now sit on top of the live ones.`
      : 'The live data, and the branch next to it. The branch stores three sheets and borrows the rest.',
  };

  return (
    <Chapter
      id="branch"
      picture={picture}
      title={
        <>
          <span>Branch a customer&apos;s data to try new late fees.</span> Merge it if you like what
          you see.
        </>
      }
    >
      <div className="win fg">
        <Code
          className="ln"
          label="Making a branch in Rust"
          text={'let trial = acme.<b>branch</b>("try-new-rules").await?;'}
        />
        <table>
          <thead>
            <tr>
              <th>Invoice</th>
              <th>Acme, live</th>
              <th style={{ whiteSpace: 'nowrap' }}>try-new-rules</th>
            </tr>
          </thead>
          <tbody>
            {INVOICES.map((r) => {
              const before = r.since ?? r.live;
              const now = !merged || !r.branch || (r.since && !tookBranch) ? before : r.branch;
              return (
                <tr key={r.id}>
                  <td>{r.id}</td>
                  <td className={now === before ? undefined : 'c'}>
                    {now}
                    {r.since && !merged && <small>Jo changed it at 11:20</small>}
                  </td>
                  <td>
                    {r.branch ? (
                      <span className="c">{r.branch}</span>
                    ) : (
                      <span className="mu">Same row</span>
                    )}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
        <div className="ft">
          <p role="status">
            {stage === 'apart'
              ? 'Three of the five rows changed, so the branch stores three.'
              : stage === 'clash'
                ? 'INV-2220 changed on both sides. Which one do you want?'
                : `Merged as one transaction at LSN 47,611. INV-2220 is ${tookBranch ? '$510.00' : '$450.00'}.`}
          </p>
          {stage === 'clash' ? (
            <span className="pk">
              <button type="button" autoFocus onClick={() => merge(false)}>
                Keep $450.00
              </button>
              <button type="button" onClick={() => merge(true)}>
                Take $510.00
              </button>
            </span>
          ) : (
            <button
              ref={again}
              className="btn"
              type="button"
              onClick={() => setStage(merged ? 'apart' : 'clash')}
            >
              <Icon name={merged ? 'rotate-ccw' : 'git-merge'} />
              {merged ? 'Start over' : 'Merge the branch'}
            </button>
          )}
        </div>
      </div>
      <Cells
        cells={[
          [
            'git-branch',
            'Almost free to make',
            'A branch is one record: its parent, and the point in the log it started from. After that only the rows you change take up space.',
          ],
          [
            'git-merge',
            'You settle the clashes',
            "When both sides changed a row, you're shown both and you choose.",
          ],
          [
            'eye',
            'Approve what you were shown',
            'An agent can work in a branch and wait for you to read the difference. If the branch changes after that, your approval no longer counts.',
          ],
          [
            'flask-conical',
            'Still to prove',
            'It has to stay fast with thousands of branches alive, so that gets a prototype before anything depends on it.',
          ],
        ]}
      />
    </Chapter>
  );
}

/* ---------- undo a run ---------- */

const WRITTEN_OFF: { id: string; before: string; paidSince?: boolean }[] = [
  { id: 'INV-2188', before: 'Overdue', paidSince: true },
  { id: 'INV-2190', before: 'Overdue' },
  { id: 'INV-2193', before: 'Sent' },
  { id: 'INV-2196', before: 'Overdue' },
  { id: 'INV-2201', before: 'Sent' },
];

export function UndoChapter() {
  const [undone, setUndone] = useState(false);
  const picture: Picture = {
    view: { seed: 6 },
    sheets: [
      ...pile(
        9,
        (i) => ({
          c: i < 2 ? TEAL[i + 1] : i < 7 ? RED[i - 2] : TEAL[i - 2],
          outline: undone && i > 2 && i < 7,
        }),
        0.74,
      ),
      { id: 9, t: undone ? 0.84 : 1.2, c: SUN[0] },
    ],
    caption: undone
      ? 'The undo is a new sheet on top. The four it cancels stay in the log.'
      : "The agent's run is the five red sheets, with newer work already on top.",
  };

  return (
    <Chapter
      id="undo"
      picture={picture}
      title={
        <>
          <span>An agent wrote off five invoices overnight.</span> Undo the whole run and keep what
          people did since.
        </>
      }
    >
      <div className="win fg">
        <p className="ln">
          <span className="mu">Run by</span> closer, <span className="mu">acting for</span> Mika
        </p>
        <table>
          <thead>
            <tr>
              <th>Invoice</th>
              <th>Before</th>
              <th>The run</th>
              <th>Now</th>
            </tr>
          </thead>
          <tbody>
            {WRITTEN_OFF.map((r) => (
              <tr key={r.id}>
                <td>{r.id}</td>
                <td>{r.before}</td>
                <td>
                  <span className={undone && !r.paidSince ? 'mu' : 'r'}>Written off</span>
                </td>
                <td>
                  {r.paidSince ? (
                    <>
                      Paid
                      <small>
                        {undone ? 'Left alone, Jo changed it' : 'Jo changed it at 08:30'}
                      </small>
                    </>
                  ) : (
                    <span className={undone ? 'c' : 'r'}>{undone ? r.before : 'Written off'}</span>
                  )}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
        <div className="ft">
          <p role="status">
            {undone
              ? 'Four rows are back to what they were. INV-2188 is on your list, because Jo marked it paid this morning.'
              : 'One run changed five invoices. Four of them are still wrong.'}
          </p>
          <button className="btn" type="button" onClick={() => setUndone(!undone)}>
            <Icon name={undone ? 'rotate-ccw' : 'undo-2'} />
            {undone ? 'Start over' : 'Undo the run'}
          </button>
        </div>
      </div>
      <Cells
        cells={[
          [
            'fingerprint-pattern',
            'The log knows who',
            'Every record holds the person or agent behind it, the run, and the row before and after.',
          ],
          [
            'pencil-line',
            'Newer edits stay put',
            'If somebody has changed the same field since, their value is left alone and listed for you.',
          ],
          [
            'list-checks',
            'You see the plan first',
            'Lotaki works out what it can put back and shows you, and nothing changes until you say so.',
          ],
          [
            'history',
            'How far back you can go',
            "It reaches as far back as you keep the log, which is 7 days unless you change it. It can't call back an email that's already gone out.",
          ],
        ]}
      />
    </Chapter>
  );
}

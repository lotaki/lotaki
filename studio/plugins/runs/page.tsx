'use client';

import {
  Answer,
  Detail,
  Foot,
  Go,
  IconButton,
  Nothing,
  Split,
  Step,
  Steps,
  Title,
  type Tone,
  useAct,
  useAsk,
  useGoTo,
  useRest,
  useService,
  useStudio,
} from '@lotaki/studio/ui';
import { useRef } from 'react';
import type { RunsService } from './points';
import './runs.css';
import type { End, Run, Verdict } from './share';

const ENDS: Record<End, { name: string; tone: Tone; what: string }> = {
  waiting: { name: 'Waiting for you', tone: 'a', what: 'It holds no memory while it waits.' },
  finished: { name: 'Finished', tone: 'k', what: 'You can still take it back.' },
  unsure: {
    name: 'May have happened',
    tone: 'n',
    what: 'The process died while the email was going out. Nobody can tell from here whether it was sent.',
  },
  limit: { name: 'Stopped at a limit', tone: 'n', what: 'It stopped before going over.' },
};
const MARKED = 'Marked. The run carries on from the next step.';
const AFTER: Record<Verdict, string> = {
  Undone: 'Its changes are reversed. Edits people made since are still there.',
  Approved: 'You approved exactly what it showed you, and it carried on.',
  'Sent back': 'You sent it back, so nothing was saved or sent.',
  'Was sent': MARKED,
  "Wasn't sent": MARKED,
};

/** The address can go on with the id of a run. */
export default function RunsPage() {
  const list = useAsk('runs', (s) => s.list());
  return (
    <>
      <Title name="Runs." lead="Every step, and every row it read." />
      <Answer of={list}>{(runs) => <Runs runs={runs} />}</Answer>
    </>
  );
}

function Runs({ runs }: { runs: Run[] }) {
  const { tenant } = useStudio();
  const [open] = useRest();
  const goTo = useGoTo();
  const list = useRef<HTMLDivElement>(null);
  if (!runs.length)
    return (
      <Nothing of="runs" title="No runs yet">
        No agent has done anything in {tenant} yet. Its runs show up here.
      </Nothing>
    );
  const picked = runs.findIndex((r) => r.id === open);
  return (
    <Split
      ref={list}
      label="Runs"
      back="Every run"
      options={runs.map((r) => ({
        name: r.on,
        about: `${r.agent}, ${r.why}`,
        note: r.verdict ?? ENDS[r.end].name,
        tone: r.verdict ? 'mu' : ENDS[r.end].tone,
      }))}
      value={picked}
      // from run to run is one step back, however many you looked at
      onPick={(i) => goTo('runs', [runs[i].id], { replace: !!open })}
    >
      {runs[picked] ? (
        <OneRun
          key={open}
          run={runs[picked]}
          onJudged={() =>
            // the button goes, so the focus goes to the run it was about, or on a phone to the way back
            list.current!
              .querySelector<HTMLElement>('[data-room="open"] > .bk, [data-room="both"] [aria-pressed="true"]')!
              .focus({ preventScroll: true })
          }
        />
      ) : (
        <Nothing of="runs" title={open ? `There's no run called ${open}` : 'No run is open'}>
          Pick one from the list, and you see each step it took and every row it read.
        </Nothing>
      )}
    </Split>
  );
}

function OneRun({ run, onJudged }: { run: Run; onJudged: () => void }) {
  const { verdict } = run;
  const service = useService('runs');
  const act = useAct();
  const mark = async (as: Parameters<RunsService['judge']>[1], words: string) => {
    if (await act(() => service.judge(run.id, as), words)) onJudged();
  };
  // an approved one went on and wrote something, and so did one that finished or stopped
  const canUndo = run.wrote && (verdict === 'Approved' || (!verdict && run.end !== 'unsure' && run.end !== 'waiting'));
  const end = (
    <Foot
      actions={
        <>
          {!verdict && run.end === 'unsure' && (
            <>
              <button
                className="btn"
                type="button"
                onClick={() => mark('Was sent', `Marked ${run.id} as sent.`)}
              >
                It was sent
              </button>
              <button
                className="btn"
                type="button"
                onClick={() => mark("Wasn't sent", `Marked ${run.id} as not sent.`)}
              >
                It wasn&apos;t
              </button>
            </>
          )}
          {!verdict && run.end === 'waiting' && (
            <Go className="btn go" page="approvals" rest={[run.id]}>
              Look at it
            </Go>
          )}
          {canUndo && (
            <IconButton
              of="undo"
              className="btn"
              label="Undo this run"
              onClick={() => mark('Undone', `Took back what ${run.id} changed.`)}
            />
          )}
        </>
      }
    >
      <p role="status">{verdict ? AFTER[verdict] : ENDS[run.end].what}</p>
    </Foot>
  );
  return (
    <Detail name={run.on} about={`${run.agent}, ${run.id}. It cost ${run.cost}.`} end={end}>
      <Steps>
        {run.steps.map((step, i) => {
          const stuck = run.end !== 'finished' && !verdict && i === run.steps.length - 1;
          return (
            <Step key={step} color={stuck ? '#ee7d52' : '#3f9ea5'}>
              {step}
            </Step>
          );
        })}
      </Steps>
      <div className="rd">
        <h3>What it read</h3>
        <p>
          {run.read.map(({ name, table, key }) => (
            <Go key={name} page="tables" rest={[table, key]}>
              {name}
            </Go>
          ))}
        </p>
      </div>
    </Detail>
  );
}

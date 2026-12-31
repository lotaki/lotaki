'use client';

import {
  Answer,
  Detail,
  Foot,
  Go,
  Nothing,
  Sign,
  Split,
  Table,
  Title,
  useAct,
  useAsk,
  useGoTo,
  useRest,
  useService,
  useStudio,
} from '@lotaki/studio/ui';
import { useRef } from 'react';
import './approvals.css';
import type { Approval } from './share';

/** The address can go on with the id of one that waits, or with the run or the branch it's about. */
export default function ApprovalsPage() {
  const list = useAsk('approvals', (s) => s.list());
  return <Answer of={list} shape="page">{(approvals) => <Approvals approvals={approvals} />}</Answer>;
}

function Approvals({ approvals }: { approvals: Approval[] }) {
  const { branch } = useStudio();
  const [open] = useRest();
  const goTo = useGoTo();
  const service = useService('approvals');
  const act = useAct();
  const box = useRef<HTMLDivElement>(null);
  const picked = open ? approvals.findIndex((a) => [a.id, a.run, a.branch].includes(open)) : -1;
  const approval: Approval | undefined = approvals[picked];
  const answer = async (approved: boolean) => {
    const words = `${approved ? 'Approved' : 'Sent back'}: ${approval.what}`;
    if (!(await act(() => service.answer(approval.id, approved), words))) return;
    // nothing is open now, so nobody answers the next one by accident
    box.current?.focus({ preventScroll: true });
    // the branch it worked in is gone, and you can't stay there
    goTo('approvals', [], { replace: true, ...(approval.branch === branch && { branch: '' }) });
  };
  return (
    <div ref={box} tabIndex={-1} className="apv">
      <Title
        name="Approvals."
        lead={approvals.length ? `${approvals.length} waiting for you.` : 'Nothing is waiting.'}
      />
      {approvals.length ? (
        <Split
          label="Waiting"
          back="Everything that waits"
          options={approvals.map((a) => ({ name: a.what, about: `${a.by}, ${a.forWhom}` }))}
          value={picked}
          onPick={(i) => goTo('approvals', [approvals[i].id], { replace: !!open })}
        >
          {approval ? (
            <Detail
              key={approval.id}
              name={approval.what}
              about={
                <>
                  {approval.note}
                  {approval.run && (
                    <>
                      . From run
                      <Go className="lk" page="runs" rest={[approval.run]}>
                        {approval.run}
                      </Go>
                    </>
                  )}
                </>
              }
              end={
                <Foot
                  actions={
                    <>
                      <button className="btn go" type="button" onClick={() => answer(true)}>
                        <Sign of="yes" />
                        Approve
                      </button>
                      <button className="btn" type="button" onClick={() => answer(false)}>
                        Send back
                      </button>
                    </>
                  }
                >
                  <p>
                    You&apos;re approving exactly this. If {approval.by} changes it, you&apos;ll be
                    asked again.
                  </p>
                </Foot>
              }
            >
              <div className="fg">
              <Table
                head={approval.head}
                rows={approval.rows.map(([name, before, after]) => ({
                  key: name,
                  cells: [
                    name,
                    <span key="before" className="mu">
                      {before}
                    </span>,
                    <span key="after" className="c">
                      {after}
                    </span>,
                  ],
                }))}
              />
              </div>
            </Detail>
          ) : (
            <Nothing of="approvals" title={open ? "That one doesn't wait any more" : 'Nothing is open'}>
              Pick one from the list, and you see exactly what would change before you answer.
            </Nothing>
          )}
        </Split>
      ) : (
        <Nothing of="approvals" title="Nothing is waiting">
          When an agent wants to do something you&apos;ve asked to hear about, it waits here. It can
          wait for weeks without using any memory.
        </Nothing>
      )}
    </div>
  );
}

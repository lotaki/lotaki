'use client';

import { Confirm, Detail, Facts, Foot, Sign, useGoTo, useOnce, useService } from '@lotaki/studio/ui';
import { useState, type ReactNode } from 'react';
import { missing, MomentField } from './forms';
import { fieldAt, fromNow, momentOf, whenWords, type Jobs, type Planned } from './share';
import { midWords, momentWords } from './words';

/** Something that starts once. You can pick another moment until it does. */
export function OnePlanned({ one: { id, calls, input, at, zone, by, made }, all: { now, works } }: { one: Planned; all: Jobs }) {
  const service = useService('jobs');
  const act = useOnce();
  const goTo = useGoTo();
  const was = fieldAt(at, zone);
  const [field, setField] = useState(was);
  // somebody else can move it while you look at it
  const [seen, setSeen] = useState(was);
  if (seen !== was) {
    setSeen(was);
    setField(was);
  }
  const to = momentOf(field, zone);
  const wrong = missing(to, now);
  const isSame = field === was;
  return (
    <Detail
      name={calls}
      about={works.find((w) => w.name === calls)?.about}
      end={
        <Foot
          actions={
            <>
              <Confirm
                label={`Cancel ${calls}`}
                tip="Cancel it"
                summary={<Sign of="remove" />}
                title="Cancel this run"
                yes={{
                  name: 'Cancel it',
                  do: async () => void ((await act(() => service.unplan(id), `${calls} won't start.`)) && goTo('jobs', [], { replace: true })),
                }}
              >
                It never starts, and nothing is written.
              </Confirm>
              <button className="btn go" type="submit" form="move" disabled={isSame || !!wrong}>
                Move it
              </button>
            </>
          }
        >
          <p>{wrong ?? (isSame ? `Starts ${fromNow(at, now).toLowerCase()}.` : `It'd start ${midWords(momentWords(to!, zone, now))}.`)}</p>
        </Foot>
      }
    >
      <Facts
        className="fcs"
        of={[
          ['Starts', `${whenWords(at, zone, now)} in ${zone.replaceAll('_', ' ')}`],
          ...(input ? ([['For', <code key="i">{input}</code>]] as [string, ReactNode][]) : []),
          ['Planned by', `${by}, ${midWords(whenWords(made, zone, now))}`],
        ]}
      />
      <form
        id="move"
        className="frm"
        onSubmit={(e) => {
          e.preventDefault();
          act(() => service.move(id, to!), `${calls} starts ${midWords(momentWords(to!, zone, now))}.`);
        }}
      >
        <MomentField value={field} onChange={setField} />
      </form>
    </Detail>
  );
}

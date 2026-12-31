'use client';

import {
  Answer,
  IconButton,
  plural,
  Rows,
  Title,
  useAct,
  useAsk,
  useService,
} from '@lotaki/studio/ui';

export default function Jobs() {
  const jobs = useAsk('jobs', (s) => s.list());
  const service = useService('jobs');
  const act = useAct();
  return (
    <>
      <Title name="Jobs." lead="Code that runs when a row changes. Each one keeps its place in the log." />
      <Answer of={jobs}>
        {(all) =>
          all.length ? (
            <Rows
              label="Jobs"
              className="ids"
              head={['Job', 'Runs on', 'Behind by', 'State']}
              rows={all.map(({ id, runsOn, behind, paused }) => {
                const word = paused ? 'Carry on' : 'Pause';
                return {
                  key: id,
                  off: paused,
                  cells: [id, runsOn, plural(behind, 'change'), paused ? 'Paused' : 'Running'],
                  action: (
                    <IconButton
                      of={paused ? 'run' : 'pause'}
                      label={`${word} ${id}`}
                      tip={word}
                      onClick={() =>
                        act(
                          () => service.setPaused(id, !paused),
                          paused
                            ? `${id} carries on from where it was.`
                            : `${id} is paused. It keeps its place in the log.`,
                        )
                      }
                    />
                  ),
                };
              })}
            />
          ) : (
            <p className="emp">No code runs on a change here yet.</p>
          )
        }
      </Answer>
    </>
  );
}

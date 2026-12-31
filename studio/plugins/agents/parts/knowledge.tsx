'use client';

import { flip, Go, IconButton, Note, Sign, Toggle } from '@lotaki/studio/ui';
import { useBuilding, useSheets } from '../edit';
import { Add, Section, Settings, takeOut, Tick } from '../fields';
import type { PartProps } from '../points';
import { columnsOf, FINDERS, isLimited, isOutside, isSealed, onlyLocal, tableOf, type FinderId } from '../share';

export default function Knowledge({ agent, edit }: PartProps) {
  const { kit } = useBuilding();
  const sheet = useSheets();
  const { reads, find, trusted, yours } = agent;
  const local = onlyLocal(kit, agent);
  return (
    <>
      {isLimited(kit, agent) && (
        <Note
          of="about"
          action={
            <Go className="lk" page="agents" rest={[agent.name, 'changes']}>
              Changes
            </Go>
          }
        >
          It reads text that a stranger can write. So a person approves what it sends and saves, except what
          Changes allows.
        </Note>
      )}
      <Section
        title="What it may read"
        note={
          local
            ? 'It only uses your own machine, so you can open sealed columns to it.'
            : 'Sealed columns never reach a model that runs somewhere else.'
        }
      >
        {!reads.length && <p className="non">It can&apos;t read anything yet. Add the tables it needs.</p>}
        {reads.flatMap((id) => {
          const table = tableOf(kit, id);
          return table ? (
            <div key={id} {...sheet(`knowledge ${id}`, 'knt')}>
              <div className="knh">
                <h4>{table.name}</h4>
                <IconButton
                  of="close"
                  label={`Take out ${table.name}`}
                  tip="Take it out"
                  onClick={(e) => takeOut(e, () => edit({ reads: reads.filter((r) => r !== id) }))}
                />
              </div>
              <Settings
                label={`Columns of ${table.name}`}
                className="kn"
                head={['Column', 'A stranger can write here', 'You trust it']}
                rows={columnsOf(table).map((c) => {
                  const place = `${id}.${c.id}`;
                  const sealed = isSealed(kit, agent, id, c.id);
                  const outside = isOutside(agent, c);
                  return {
                    key: c.id,
                    line: { className: sealed ? 'off' : undefined },
                    cells: [
                      <span className="nmd" key="name">
                        <Tick
                          label={`Read ${place}`}
                          checked={!sealed}
                          disabled={c.sealed && !local}
                          onChange={() =>
                            edit(c.sealed ? { opened: flip(agent.opened, place) } : { closed: flip(agent.closed, place) })
                          }
                        />
                        <code>{c.id}</code>
                        {c.sealed && (
                          <small>
                            <Sign of="sealed" />
                            Sealed
                          </small>
                        )}
                      </span>,
                      outside ? "Yes, it's text" : 'No',
                      outside && !sealed && (
                        <Tick
                          key="trust"
                          label={`Trust ${place}`}
                          checked={trusted.includes(place)}
                          disabled={!yours}
                          onChange={() => edit({ trusted: flip(trusted, place) })}
                        />
                      ),
                    ],
                  };
                })}
              />
            </div>
          ) : (
            []
          );
        })}
        <Add
          label="Add a table"
          options={kit.tables.flatMap((t) => (reads.includes(t.id) ? [] : { value: t.id, name: t.name }))}
          onPick={(id) => edit({ reads: [...reads, id] })}
        />
        {!yours && reads.length > 0 && (
          <p className="fine">You made this one in Studio, and only the schema you wrote can say that text is trusted.</p>
        )}
      </Section>
      <Section title="How it finds things">
        <div className="lns hz" role="group" aria-label="How it finds things">
          {(Object.keys(FINDERS) as FinderId[]).map((f) => (
            <Toggle
              key={f}
              name={FINDERS[f]}
              checked={find.includes(f)}
              onChange={() => edit({ find: flip(find, f) })}
            />
          ))}
        </div>
      </Section>
    </>
  );
}

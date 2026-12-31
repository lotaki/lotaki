'use client';

import { Segmented, Toggle, plural } from '@lotaki/studio/ui';
import { useBuilding, useSheets } from '../edit';
import { Choose, NumberField, Row, Section } from '../fields';
import type { PartProps } from '../points';
import { columnsOf, RANGES, startsOn, tableOf, TOGETHER, valuesOf, type Kit, type Start } from '../share';

const ON: Start['on'][] = ['insert', 'update'];
/** The groups of people, to pick one from. */
export const groupsOf = (kit: Kit) =>
  Object.entries(kit.groups).map(([value, n]) => ({ value, name: value, note: n === 1 ? '1 person' : `${n} people` }));

export default function Starts({ agent, edit }: PartProps) {
  const { kit } = useBuilding();
  const sheet = useSheets();
  const { start, sender, name, yours } = agent;
  const tables = kit.tables.filter((t) => startsOn(t).length);
  /** The first thing in a table that can start it. */
  const firstOf = (id: string, on: Start['on']): Start => {
    const [column] = startsOn(tableOf(kit, id)!);
    return { table: id, on, column: column.id, value: valuesOf(column)[0].value };
  };
  const table = start && tableOf(kit, start.table);
  const columns = table ? startsOn(table) : [];
  const column = columns.find((c) => c.id === start!.column);
  const senders = table ? columnsOf(table).filter((c) => c.kind === 'text') : [];
  return (
    <>
      <Section title="What starts it">
        <div {...sheet('start when', 'lns')}>
          <Toggle
            name="A change in your data"
            note={tables.length ? undefined : 'No table has a column with choices, and only those can start it'}
            checked={!!start}
            disabled={!tables.length && !start}
            onChange={(on) => {
              const first = tables.find((t) => agent.reads.includes(t.id)) ?? tables[0];
              edit({ start: on ? firstOf(first.id, 'insert') : null, sender: '' });
            }}
          />
          {start && (
            <div className="in">
              <Row label="Table">
                <Choose
                  label="Table"
                  value={start.table}
                  empty={start.table}
                  options={tables.map((t) => ({ value: t.id, name: t.name }))}
                  onPick={(id) => edit({ start: firstOf(id, start.on), sender: '' })}
                />
              </Row>
              <Row label="When a row is">
                <Segmented
                  label="When a row is"
                  options={['Added', 'Changed']}
                  value={ON.indexOf(start.on)}
                  onPick={(i) => edit({ start: { ...start, on: ON[i] } })}
                />
              </Row>
              <Row label="Only when">
                <div className="cnd">
                  <Choose
                    label="Column"
                    value={start.column}
                    empty={start.column}
                    options={columns.map((c) => ({ value: c.id, name: c.name }))}
                    onPick={(id) => {
                      const [first] = valuesOf(columns.find((c) => c.id === id)!);
                      edit({ start: { ...start, column: id, value: first.value } });
                    }}
                  />
                  <span className="mu">is</span>
                  <Choose
                    label="Value"
                    value={start.value}
                    empty={start.value}
                    options={column ? valuesOf(column) : []}
                    onPick={(value) => edit({ start: { ...start, value } })}
                  />
                </div>
              </Row>
            </div>
          )}
        </div>
      </Section>
      <Section title="Who may ask it" note="Somebody in this group can start it with a question, whatever else starts it.">
        <Row label="Group">
          <Choose
            label="Who may ask it"
            value={agent.askers}
            options={groupsOf(kit)}
            onPick={(askers) => edit({ askers })}
          />
        </Row>
      </Section>
      <Section title="Whose access it has" note="Never more than the agent is allowed itself.">
        <ul className="lns">
          {start && (
            <li className="ln">
              <span className="mu">When it starts by itself</span>
              {yours ? <code>service {name}</code> : <span>Whoever owns it</span>}
            </li>
          )}
          <li className="ln">
            <span className="mu">When somebody asks</span>
            <span>That person&apos;s access, cut down by its own rules</span>
          </li>
        </ul>
      </Section>
      {start && (
        <Section title="So it doesn't run too often">
          {senders.length > 0 && (
            <Row label="Who sent it" help="The column that says so. Then nobody can keep it busy alone.">
              <Choose
                label="Who sent it"
                value={sender}
                options={[
                  { value: '', name: 'Nothing says so' },
                  ...senders.map((c) => ({ value: `${start.table}.${c.id}`, name: `${start.table}.${c.id}` })),
                ]}
                onPick={(to) => edit({ sender: to })}
              />
            </Row>
          )}
          <Row id="start-each" label={sender ? 'For each sender' : 'For each row'}>
            <NumberField
              id="start-each"
              unit="runs an hour"
              range={RANGES.hourlyEach}
              value={agent.hourlyEach}
              onChange={(hourlyEach) => edit({ hourlyEach })}
            />
          </Row>
          <Row id="start-hourly" label="In all">
            <NumberField
              id="start-hourly"
              unit="runs an hour"
              range={RANGES.hourly}
              value={agent.hourly}
              onChange={(hourly) => edit({ hourly })}
            />
          </Row>
          <Row label="Put together">
            <Choose
              label="Put together"
              value={String(agent.together)}
              options={TOGETHER.map((t, i) => ({ value: String(i), name: t.name }))}
              onPick={(i) => edit({ together: Number(i) })}
            />
          </Row>
          <Row
            id="start-queue"
            label="May wait to start"
            help={`With ${plural(agent.queue, 'run')} waiting, the next change starts nothing.`}
          >
            <NumberField
              id="start-queue"
              unit="runs"
              range={RANGES.queue}
              value={agent.queue}
              onChange={(queue) => edit({ queue })}
            />
          </Row>
        </Section>
      )}
    </>
  );
}

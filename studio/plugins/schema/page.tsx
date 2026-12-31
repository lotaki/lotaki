'use client';

import {
  Answer,
  Badge,
  DeckLink,
  DeckList,
  Editor,
  type EditorTab,
  IconButton,
  IconGo,
  Pop,
  Sign,
  Title,
  plural,
  useAct,
  useAsk,
  useFind,
  useHasPage,
  useInView,
  useService,
  useStudio,
  useTabs,
} from '@lotaki/studio/ui';
import { KindBadge } from '@lotaki/studio/plugins/tables/pieces';
import { Db, KINDS } from '@lotaki/studio/plugins/tables/share';
import { useMemo, useState } from 'react';
import { AgentSchema } from './agent';
import { SchemaMap } from './map';
import { PlanSteps } from './pieces';
import './schema.css';
import { takenBack, type SchemaEdit, type SchemaView } from './share';
import { TableSchema } from './table';

/** The map. It has an address of its own, because a phone shows the list where there's none. */
const MAP = ['view', 'map'];

/** The address goes on with the id of a table, with "agent" and its name, or with the map. */
export default function SchemaPage() {
  const { tenant } = useStudio();
  const schema = useAsk('schema', (s) => s.read());
  return (
    <Answer of={schema} shape="page">
      {(view) =>
        view.tables.length ? (
          <Schema view={view} />
        ) : (
          <>
            <Title name="Schema." lead={`Nothing in ${tenant} yet.`} />
            <p className="emp">The schema is where your tables are described, and {tenant} has none.</p>
          </>
        )
      }
    </Answer>
  );
}

function Schema({ view }: { view: SchemaView }) {
  const { tables, today, own, was, plan, agreed, agents, locked } = view;
  const { tenant, branch } = useStudio();
  const hasBranches = useHasPage('branches');
  const service = useService('schema');
  const act = useAct();
  const db = useMemo(() => Db.of({ tables, today }), [tables, today]);
  const { typed, field } = useFind('schema-filter', 'Find a table or an agent', 'Find');
  const tableAt = ([id, more]: string[]) => (more ? undefined : tables.find((t) => t.id === id));
  const agentAt = ([first, name]: string[]) =>
    first === 'agent' ? agents.find((a) => a.name === name) : undefined;
  const isMap = (rest: string[]) => rest.join('/') === MAP.join('/');
  const { tabs, at, open, close } = useTabs({
    has: (rest) => isMap(rest) || !!tableAt(rest) || !!agentAt(rest),
    first: MAP,
    stays: MAP,
  });
  const list = useInView(open);
  const table = tableAt(at);
  const agent = agentAt(at);
  /** The table you're adding a column to. */
  const [adding, setAdding] = useState<string>();
  const found = tables
    .filter((t) => `${t.name} ${t.id}`.toLowerCase().includes(typed))
    .toSorted((a, b) => a.name.localeCompare(b.name));
  const people = agents.filter((a) => a.name.includes(typed));
  const isChanged = (id: string) => own.some((e) => e.table === id);
  const changed = `Changed in ${branch}`;
  const change = (edits: SchemaEdit[]) =>
    act(() => service.change(edits), `Saved in ${branch}. Nothing else has it yet.`);
  const steps = plan.length > 0 && (
    <PlanSteps
      steps={plan}
      agreed={agreed}
      onAgree={(yes, words) => act(() => service.agree(yes), words)}
      onRemove={({ edit }) => change(takenBack(own, edit, was!.tables))}
    />
  );
  const tabOf = (rest: string[]): EditorTab => {
    const table = tableAt(rest);
    if (table)
      return { rest, name: table.name, of: KINDS[table.kind].of, mark: isChanged(table.id) ? changed : undefined };
    return agentAt(rest)
      ? { rest, name: rest[1], of: 'agents' }
      : { rest, name: 'The map', of: 'edge', stays: true };
  };

  return (
    <Editor
      name="Schema"
      lead={
        branch
          ? `What you change here stays in ${branch} until you merge it.`
          : agents.length
            ? `${plural(tables.length, 'table')}, and the agents that live next to them.`
            : `${plural(tables.length, 'table')} in ${tenant}.`
      }
      back="Everything in the schema"
      list={
        <DeckList aria-label="In the schema" listRef={list} find={field}>
          <ul>
            <DeckLink page="schema" rest={MAP} on={isMap(at)}>
              <span>The map</span>
              <Sign of="edge" />
            </DeckLink>
          </ul>
          {found.length > 0 && <h2>Tables</h2>}
          <ul>
            {found.map(({ id, name, kind }) => (
              <DeckLink key={id} page="schema" rest={[id]} on={id === open}>
                <span>{name}</span>
                {isChanged(id) && <Badge words={changed} />}
                <KindBadge kind={kind} />
              </DeckLink>
            ))}
          </ul>
          {people.length > 0 && <h2>Agents</h2>}
          <ul>
            {people.map(({ name }) => (
              <DeckLink key={name} page="schema" rest={['agent', name]} on={name === agent?.name}>
                <span>{name}</span>
                <Sign of="agents" />
              </DeckLink>
            ))}
          </ul>
          {!found.length && !people.length && <p role="status">Nothing is called that.</p>}
        </DeckList>
      }
      tabs={tabs.map(tabOf)}
      open={open}
      onClose={close}
      isChanged
      state={(table ? isChanged(table.id) : own.length > 0) ? changed : undefined}
      actions={
        <>
          {!table && steps && (
            <Pop
              className="plp"
              label="What the changes would do"
              summary={
                <>
                  <Sign of="change" />
                  <span>{plural(plan.length, 'change')}</span>
                </>
              }
            >
              {steps}
            </Pop>
          )}
          {table && (
            <IconGo of="tables" label="See the rows" className="btn" page="tables" rest={[table.id]} />
          )}
          {agent && (
            <IconGo of="change" label="Change it" className="btn" page="agents" rest={[agent.name]} />
          )}
          {table && branch && !locked && (
            <IconButton
              of="add"
              className="btn go"
              label="Add a column"
              aria-expanded={adding === table.id}
              onClick={() => setAdding(adding === table.id ? undefined : table.id)}
            />
          )}
          {!branch && !agent && hasBranches && (
            <IconGo of="branches" label="Try a change" className="btn go" page="branches" rest={['new']} />
          )}
        </>
      }
      about={
        table
          ? `${KINDS[table.kind].name}. ${plural(table.count, 'row')}. ${KINDS[table.kind].about}`
          : agent
            ? "An agent. It's in the schema next to your tables, and so are its limits."
            : `${plural(tables.length, 'table')} and ${plural(db.links.length, 'link')}.${db.links.length ? ' A line goes from the table with the link to the one it points at.' : ''}`
      }
      facts={agents.length && isMap(at) ? [plural(agents.length, 'agent')] : []}
      keys={
        isMap(at)
          ? [
              { name: '+ -', does: 'On the map: zoom in or out. 0 shows all of it' },
              { name: 'Ctrl Wheel', does: 'On the map: zoom where you point' },
            ]
          : []
      }
    >
      {table ? (
        <TableSchema
          key={open}
          table={table}
          db={db}
          view={view}
          steps={steps}
          adding={adding === table.id}
          onAdded={() => setAdding(undefined)}
          onChange={change}
        />
      ) : agent ? (
        <AgentSchema agent={agent} db={db} />
      ) : isMap(at) ? (
        <SchemaMap db={db} view={view} />
      ) : (
        <p className="emp">There&apos;s nothing called {at.at(-1)} in the schema.</p>
      )}
    </Editor>
  );
}

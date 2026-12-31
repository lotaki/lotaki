'use client';

import { Code, Go, Part, Scroll, Sign } from '@lotaki/studio/ui';
import type { Db } from '@lotaki/studio/plugins/tables/share';
import type { SchemaAgent } from './share';

/** An agent the way the schema has it. You change it on its own page. */
export const AgentSchema = ({
  agent: { name, lines, reads },
  db,
}: {
  agent: SchemaAgent;
  db: Db;
}) => (
  <section className="sdt pne" aria-label={name}>
    <Scroll className="sfs">
      <div className="sch">
        <Code label={`${name} in the schema`}>
          agent <b>{name}</b>:
          {lines.map(({ word, value }) => (
            <span key={`${word} ${value}`}>
              {'\n    '}
              <i>{word.padEnd(8)}</i> {value}
            </span>
          ))}
        </Code>
      </div>
      <div className="srd">
        <Part name="What it reads" />
        <div className="row">
          {reads.map((t) => (
            <Go key={t} className="smc" page="schema" rest={[t]}>
              <Sign of="tables" />
              <span className="ln1">{db.tableOf(t).name}</span>
            </Go>
          ))}
          {!reads.length && <p className="mu">No tables. It only knows what a run gives it.</p>}
        </div>
      </div>
    </Scroll>
  </section>
);

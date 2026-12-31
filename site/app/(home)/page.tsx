import type { Metadata } from 'next';
import Link from 'next/link';
import { AgentsChapter, QueryChapter, RecallChapter } from '@/components/site/home/asking';
import { BranchChapter, UndoChapter, WriteChapter } from '@/components/site/home/chapters';
import { ErrorDemo, SearchDemo } from '@/components/site/home/extras';
import { Opening } from '@/components/site/home/opening';
import { ShiftSection } from '@/components/site/home/shift';
import { WhereItRuns } from '@/components/site/home/where-it-runs';
import { Icon, type IconName } from '@/components/site/icon';
import { Closing } from '@/components/site/page-parts';
import { Story } from '@/components/site/story';
import { Code } from '@/components/site/ui';
import { githubUrl } from '@/lib/shared';

export const metadata: Metadata = {
  title: { absolute: 'Lotaki | The database for AI apps' },
};

const HOLDS: [icon: IconName, name: string][] = [
  ['table-2', 'Rows'],
  ['history', 'History'],
  ['search', 'Search'],
  ['chart-scatter', 'Vectors'],
  ['waypoints', 'Relationships'],
  ['radio', 'Live updates'],
  ['chart-line', 'Time series'],
  ['map-pin', 'Locations'],
  ['file-pen', 'Shared documents'],
  ['folder', 'Files'],
];

const STACK_ROWS: [capability: string, typical: string, lotaki: string][] = [
  ['Rows & ACID', 'Postgres', 'LSM store + WAL'],
  ['Text search', 'Search cluster', 'Built-in, zero lag'],
  ['Vector recall', 'Vector DB + glue', 'Hybrid token recall'],
  ['Live queries', 'Redis pub/sub', '.live() on queries'],
  ['Audit & undo', 'Custom triggers', 'Log + selective undo'],
  ['Agent safety', 'Prompt rules', 'Schema + branches'],
];

export default function HomePage() {
  return (
    <>
      <div className="in">
        <Opening />
        <p className="kl" id="holds">
          Ten workloads. One Rust engine. Zero sync glue.
        </p>
        <ul className="kin" aria-labelledby="holds">
          {HOLDS.map(([icon, name]) => (
            <li key={name}>
              <Icon name={icon} />
              {name}
            </li>
          ))}
        </ul>
      </div>

      <ShiftSection />

      <div className="in">
        <Story
          label="Core engine"
          items={[
            ['write', 'Atomic writes'],
            ['branch', 'Instant branches'],
            ['undo', 'Agent rollback'],
          ]}
        >
          <WriteChapter />
          <BranchChapter />
          <UndoChapter />
        </Story>
      </div>

      <div className="band">
        <div className="in">
          <h2 className="say">
            <span>One engine. One snapshot.</span> Every row, search hit, and vector agrees.
          </h2>
          <Story
            label="Queries and AI"
            items={[
              ['query', 'One query'],
              ['agents', 'Agent guardrails'],
              ['recall', 'Context recall'],
            ]}
          >
            <QueryChapter />
            <AgentsChapter />
            <RecallChapter />
          </Story>
          <div className="half">
            <div className="dot">
              <div>
                <WhereItRuns />
              </div>
              <div className="tx">
                <h3>Embedded in-process or standalone server</h3>
                <p className="mu">
                  Start with a local folder inside your Rust binary. Move to a networked server for
                  TypeScript, Python, Go, React, and MCP clients by changing a single connection
                  line.
                </p>
              </div>
            </div>
            <div className="dot">
              <div>
                <div className="win">
                  <div className="wh">Ticket, access rules</div>
                  <Code
                    label="Access rules in the schema"
                    lang="rules"
                    text={`allow read
  when user.team == team
allow insert
  when user.team == team
allow update
  when user.role in ["support", "admin"]
allow delete
  when user.role == "admin"`}
                  />
                </div>
              </div>
              <div className="tx">
                <h3>Row-level security in the schema</h3>
                <p className="mu">
                  Every query, full-text search, vector lookup, and live stream enforces the same
                  rules automatically. Lock production to compiled queries only, and inspect every
                  access check in <Link href="/security">Security</Link>.
                </p>
              </div>
            </div>
          </div>
        </div>
      </div>

      <section className="pl" id="more" tabIndex={-1}>
        <div className="in">
          <h2>
            Day-two infrastructure, built in.
            <br />
            <span>Everything teams bolt on six months late ships out of the box.</span>
          </h2>
          <ul className="nx">
            <li>
              <div className="v">
                <ErrorDemo />
              </div>
              <h3>Self-healing errors for devs and agents</h3>
              <p>
                Every error returns a code, exact span, cause, and fix suggestion. Agents receive
                the same payload as structured JSON so they can correct bad queries without human
                intervention.
              </p>
            </li>
            <li>
              <div className="v">
                <SearchDemo />
              </div>
              <h3>Zero-lag full-text search</h3>
              <p>
                Background indexers keep writes fast, while reads merge uncommitted log records at
                query time. A ticket saved a millisecond ago turns up in search immediately.
              </p>
            </li>
            <li>
              <div className="v">
                <div className="kv">
                  <span>You open INV-2207</span>
                  <span className="mu">10:02</span>
                </div>
                <div className="kv">
                  <span>Jo changes the due date</span>
                  <span className="mu">10:09</span>
                </div>
                <div className="kv">
                  <span>You save your form</span>
                  <span className="r">Refused</span>
                </div>
                <p className="mu">Jo moved the due date to 14 January while you had it open.</p>
              </div>
              <h3>Built-in optimistic concurrency</h3>
              <p>
                Every row tracks the version you loaded, so a stale browser form never silently
                overwrites a teammate&apos;s edit. Zero manual version columns to maintain.
              </p>
            </li>
            <li>
              <div className="v">
                <div className="kv">
                  <span>Name</span>
                  <span className="mu">Erased</span>
                </div>
                <div className="kv">
                  <span>Email</span>
                  <span className="mu">Erased</span>
                </div>
                <div className="kv">
                  <span>In old backups</span>
                  <span className="k">Unreadable</span>
                </div>
                <p className="mu">
                  The last backup of the key expires on 12 January, and then it&apos;s complete.
                </p>
              </div>
              <h3>Cryptographic GDPR erasure</h3>
              <p>
                Mark personal columns in your schema and Lotaki encrypts them with that
                person&apos;s key. Destroy the key to render every live row and historical backup
                unreadable, complete with a verifiable receipt.
              </p>
            </li>
            <li>
              <div className="v">
                <div className="kv">
                  <code>lotaki migrate</code>
                </div>
                <div className="kv">
                  <span>
                    Add <code>invoice.due_on</code>
                  </span>
                  <span className="k">Safe</span>
                </div>
                <div className="kv">
                  <span>
                    Index <code>ticket.status</code>
                  </span>
                  <span className="k">Safe</span>
                </div>
                <div className="kv">
                  <span>
                    Drop <code>ticket.notes</code>
                  </span>
                  <span className="r">Loses data</span>
                </div>
              </div>
              <h3>Safe, dry-run schema migrations</h3>
              <p>
                Diff your schema against the live database before anything runs. Additive changes
                apply cleanly while destructive drops block until you explicitly approve them.
              </p>
            </li>
            <li>
              <div className="v">
                <Code
                  label="A test database in Rust"
                  lang="rust"
                  text={`#[tokio::test]
async fn refunds_once() {
    let db = lotaki::test().await;
    let acme = db.tenant("acme")
        .full_access();
}`}
                />
              </div>
              <h3>Zero-container test databases</h3>
              <p>
                Spin up an isolated, in-memory Lotaki instance inside every unit test. No Docker
                containers to boot, no shared state, and nothing to tear down afterwards.
              </p>
            </li>
          </ul>
        </div>
      </section>

      <section className="pl" id="stack" tabIndex={-1} style={{ paddingTop: 0 }}>
        <div className="in plan">
          <div>
            <h2>
              Replace six systems <span>with one Rust engine.</span>
            </h2>
            <p>
              Modern apps and AI products spend half their engineering budget keeping Postgres,
              search indexes, vector stores, realtime brokers, audit logs, and agent guardrails from
              drifting apart. Lotaki runs every one of them off a single write-ahead log.
            </p>
            <div className="bets">
              <h3>Engine guarantees</h3>
              <ul>
                <li>
                  <span>Single-flush ACID durability</span>
                  <span>Row, index, and log</span>
                </li>
                <li>
                  <span>Multi-tenant isolation</span>
                  <span>Per-tenant keys &amp; quotas</span>
                </li>
                <li>
                  <span>Zero-trust agent safety</span>
                  <span>Commit-path checks</span>
                </li>
                <li>
                  <span>Open source licence</span>
                  <span>Apache 2.0</span>
                </li>
              </ul>
            </div>
            <div className="row" style={{ marginTop: 28 }}>
              <Link className="btn go" href="/security">
                Explore security
              </Link>
              <Link className="btn" href="/plan">
                View engineering roadmap
              </Link>
            </div>
          </div>
          <div>
            <div className="win fg">
              <table>
                <thead>
                  <tr>
                    <th>Capability</th>
                    <th>Fragmented stack</th>
                    <th>Lotaki</th>
                  </tr>
                </thead>
                <tbody>
                  {STACK_ROWS.map(([capability, typical, lotaki]) => (
                    <tr key={capability}>
                      <td className="pl">{capability}</td>
                      <td className="mu">{typical}</td>
                      <td className="c">{lotaki}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
            <p className="aft">
              One binary to deploy, one backup stream to restore, and zero cross-service sync bugs.
              Read replicas and automatic failover ship in v1.1, SQL and Postgres wire support in
              v1.2, and multi-node tenant sharding in v2.0.
            </p>
          </div>
        </div>
      </section>

      <Closing
        seed={5}
        title="Build faster on one engine."
        lead="Embed in Rust, or run one server for TypeScript, Python, Go, and AI agents."
        actions={
          <>
            <Link className="btn" href="/docs/dx">
              Read the quickstart
            </Link>
            <a className="btn al" href={githubUrl}>
              <Icon name="github" />
              Follow on GitHub
            </a>
            <Link className="btn al" href="/plan">
              Roadmap
            </Link>
          </>
        }
        points={[
          [
            'Open a database in three lines',
            <>
              <Code
                label="Opening a Lotaki database"
                lang="rust"
                text={`let db = lotaki::open("./data").await?;
let acme = db.tenant("acme")
    .as_person(jo.id);`}
              />
              <p>
                Zero external daemons for local development. Switch to server mode without rewriting
                your queries.
              </p>
            </>,
          ],
          [
            'Open source under Apache 2.0',
            'Permissive Apache 2.0 licence for the core engine, query languages, and server library, with full architecture docs open to read.',
          ],
          [
            'Transparent engineering roadmap',
            'Inspect every milestone, preview release, and verification gate on the Roadmap page.',
          ],
        ]}
      />
    </>
  );
}

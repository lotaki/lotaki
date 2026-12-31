import type { Metadata } from 'next';
import Link from 'next/link';
import { AgentsChapter, QueryChapter, RecallChapter } from '@/components/site/home/asking';
import { BranchChapter, UndoChapter, WriteChapter } from '@/components/site/home/chapters';
import { ErrorDemo, SearchDemo } from '@/components/site/home/extras';
import { Opening } from '@/components/site/home/opening';
import { PhaseList, PlanRelief } from '@/components/site/home/phase-list';
import { WhereItRuns } from '@/components/site/home/where-it-runs';
import { Icon, type IconName } from '@/components/site/icon';
import { Closing } from '@/components/site/page-parts';
import { Story } from '@/components/site/story';
import { Code } from '@/components/site/ui';
import { githubUrl } from '@/lib/shared';

export const metadata: Metadata = {
  title: { absolute: 'Lotaki, a Rust database for people and AI agents' },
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

export default function HomePage() {
  return (
    <>
      <div className="in">
        <Opening />
        <p className="kl" id="holds">
          What version 1.0 is planned to hold, in one engine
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

      <div className="in">
        <Story
          label="How it'll work"
          items={[
            ['write', 'One write'],
            ['branch', 'A branch'],
            ['undo', "An agent's run"],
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
            <span>Ask one engine, and</span> every part of the answer comes from the same moment.
          </h2>
          <Story
            label="What you can ask it"
            items={[
              ['query', 'One query'],
              ['agents', "An agent's limits"],
              ['recall', 'Context for a model'],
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
                <h3>In your process or on a server</h3>
                <p className="mu">
                  It&apos;s the same engine either way, so when one process isn&apos;t enough you
                  change the line that opens the database, and the rest of your code stays where it
                  is.
                </p>
              </div>
            </div>
            <div className="dot">
              <div>
                <div className="win">
                  <div className="wh">Ticket, access rules</div>
                  <Code
                    label="Access rules in the schema"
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
                <h3>Access rules in the schema</h3>
                <p className="mu">
                  They apply to every read, search and live update, so a browser can send its own
                  queries. In production you can accept only the ones that were in your code.
                </p>
              </div>
            </div>
          </div>
        </div>
      </div>

      <section className="pl" id="more" tabIndex={-1}>
        <div className="in">
          <h2>
            What else goes into version 1.0.
            <br />
            <span>The storage core is underway, and the rest lands phase by phase.</span>
          </h2>
          <ul className="nx">
            <li>
              <div className="v">
                <ErrorDemo />
              </div>
              <h3>Errors that tell you what to do next</h3>
              <p>
                You get a code, a place, a reason and a suggestion. An agent gets the same thing as
                JSON, so it can fix its own query without stopping to ask you.
              </p>
            </li>
            <li>
              <div className="v">
                <SearchDemo />
              </div>
              <h3>Search with the row you just saved</h3>
              <p>
                Full-text indexes are slow to build, so they run behind your writes. Search also
                checks the few rows that changed since, which is how a brand new ticket turns up.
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
              <h3>Nobody&apos;s edit gets lost</h3>
              <p>
                A row remembers which version you loaded, so a stale form can&apos;t quietly replace
                someone else&apos;s change, and you never carry a version number around.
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
              <h3>Erase a person for good</h3>
              <p>
                You mark which columns are personal, and they&apos;re sealed with that person&apos;s
                own key. Destroy the key and every copy goes with it. You get a receipt that says
                what&apos;s done and what isn&apos;t yet.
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
              <h3>See a schema change first</h3>
              <p>
                It compares your schema with the database and shows you the plan. Anything that
                would lose data waits until you say so.
              </p>
            </li>
            <li>
              <div className="v">
                <Code
                  label="A test database in Rust"
                  text={`#[tokio::test]
async fn refunds_once() {
    let db = lotaki::<b>test</b>().await;
    let acme = db.tenant("acme")
        .full_access();
}`}
                />
              </div>
              <h3>A database for every test</h3>
              <p>
                It lives in memory and belongs to that one test. There are no containers to start
                and nothing to clean up afterwards.
              </p>
            </li>
          </ul>
        </div>
      </section>

      <section className="pl" id="plan" tabIndex={-1} style={{ paddingTop: 0 }}>
        <div className="in plan">
          <div>
            <h2>
              Phase 1 is underway.{' '}
              <span>This is the order it goes down in, from the bottom up.</span>
            </h2>
            <p>
              There are no dates. Each phase ends when it passes a test, which you can read by
              opening its sheet, and some of the later ones can run side by side. The sizes are
              relative effort, and they&apos;re a guess until the storage core is done.
            </p>
            <div className="bets">
              <h3>Three big bets in the engine</h3>
              <ul>
                <li>
                  <span>Branches that stay fast with thousands alive</span>
                  <span>Proven in Phase 0</span>
                </li>
                <li>
                  <span>Search that always has the latest write</span>
                  <span>Phase 3</span>
                </li>
                <li>
                  <span>Any query kept live on a busy table</span>
                  <span>Phase 4</span>
                </li>
              </ul>
              <p className="mu" style={{ marginTop: 16, fontSize: 16, maxWidth: '44ch' }}>
                Each one gets a throwaway prototype before anything depends on it, and there&apos;s
                a simpler design to fall back on.
              </p>
            </div>
            <PlanRelief />
          </div>
          <div>
            <p className="surf">
              <span className="mu">Fourteen phases</span>
              <span>Relative effort</span>
            </p>
            <PhaseList />
            <p className="aft">
              Version 1.1 adds copies on other machines and automatic failover. SQL and the Postgres
              protocol come in 1.2, and spreading tenants over many machines waits for 2.0.
            </p>
          </div>
        </div>
      </section>

      <Closing
        seed={5}
        title="No release to install yet."
        lead="Phase 1 (the storage core) is being built now, and the plan is open to inspect."
        actions={
          <>
            <a className="btn" href={githubUrl}>
              <Icon name="github" />
              Follow xraph on GitHub
            </a>
            <Link className="btn al" href="/plan">
              See the plan
            </Link>
          </>
        }
        points={[
          [
            'What opening it should look like',
            <>
              <Code
                label="Planned way to open a database"
                text={`let db = lotaki::open("./data").await?;
let acme = db.tenant("acme")
    .as_person(jo.id);`}
              />
              <p>
                It&apos;s the target the engine is being built against. The first installable
                preview lands after phase 2.
              </p>
            </>,
          ],
          [
            'Where things stand',
            'Phase 0 (design, file format specs, prototypes and benchmarks) is complete, and the storage core crates are underway. Public previews start at 0.1.',
          ],
          [
            'Licence',
            'Apache 2.0 for the core engine and server library.',
          ],
        ]}
      />
    </>
  );
}

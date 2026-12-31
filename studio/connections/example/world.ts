import { Refused } from '@lotaki/studio';
import type { Agent, Case, Version } from '@lotaki/studio/plugins/agents/share';
import type { Job, JobRun, Planned } from '@lotaki/studio/plugins/jobs/share';
import type { Saved } from '@lotaki/studio/plugins/queries/share';
import type { Verdict } from '@lotaki/studio/plugins/runs/share';
import { withEdits } from '@lotaki/studio/plugins/schema/share';
import type { Table } from '@lotaki/studio/plugins/tables/share';
import { firstLogin, type Login } from './auth-data';
import { FIRST_AGENTS, FIRST_VERSIONS, MANY_AGENTS } from './agent-data';
import { FIRST_FUNCTIONS, type Own } from './function-data';
import { FIRST_JOBS, FIRST_PLANNED, FIRST_RUNS } from './job-data';
import { countNow, rowsNow, type View, type Written } from './log';
import { ACME, GLOBEX, NOTHING, type Base, type Entry } from './rows';
import { FIRST_APPROVALS, RUNS, type PastRun, type Waiting } from './run-data';
import { firstAccess, type Access } from './people-data';
import { FIRST_QUERIES } from './query-data';
import { branchOf, firstBranches, queriesOf, setQueries, viewOf, write, type Space } from './space';

/** Everything the example keeps for one tenant. The services read it and change it. */
export type World = {
  tenant: string;
  /** The rows, the log and the branches. */
  space: Space;
  agents: Agent[];
  /** The versions of an agent that were ever in use, and the cases you made for it, by its number. */
  versions: Record<number, Version[]>;
  cases: Record<number, Case[]>;
  /** The runs that wait and go on with the next version, by their id. */
  moved: string[];
  approvals: Waiting[];
  runs: PastRun[];
  /** The ones made in here. Your code has its own. */
  functions: Own[];
  jobs: Job[];
  /** What runs once at a moment, and what ran. */
  planned: Planned[];
  /** The number of the last one that was planned, so a new one never gets an old number. */
  lastPlan: number;
  jobRuns: JobRun[];
  /** Whether your code has functions that can run by themselves here. */
  works: boolean;
  /** The people, the roles, and who has which. */
  access: Access;
  /** Their sessions and invitations, and what was tried. */
  login: Login;
  /** What you said about a run. */
  verdicts: Record<string, Verdict>;
};

const spaceOf = (base: Base, queries: Saved[] = []): Space => ({ base, main: [], schema: [], queries, branches: [] });
export function worldOf(tenant: string): World {
  const base = tenant === 'Acme' || tenant === 'Umbra' ? ACME : tenant === 'Globex' ? GLOBEX : NOTHING;
  const access = firstAccess(tenant, base.tables);
  const empty = {
    tenant,
    access,
    login: firstLogin(tenant, access),
    space: spaceOf(base),
    agents: [],
    versions: {},
    cases: {},
    moved: [],
    approvals: [],
    runs: [],
    functions: [],
    jobs: [],
    planned: [],
    lastPlan: 0,
    jobRuns: [],
    works: base === ACME,
    verdicts: {},
  };
  // the tables of Acme, without what waits there
  if (tenant === 'Umbra') return { ...empty, agents: MANY_AGENTS, space: spaceOf(ACME, FIRST_QUERIES) };
  if (tenant !== 'Acme') return empty;
  const refunds = FIRST_APPROVALS.find((a) => a.id === 'refunds')!;
  return {
    ...empty,
    space: { ...spaceOf(ACME, FIRST_QUERIES), branches: firstBranches(ACME, refunds, FIRST_QUERIES) },
    agents: FIRST_AGENTS,
    versions: FIRST_VERSIONS,
    approvals: FIRST_APPROVALS,
    runs: RUNS,
    functions: FIRST_FUNCTIONS,
    jobs: FIRST_JOBS,
    planned: FIRST_PLANNED,
    lastPlan: 32,
    jobRuns: FIRST_RUNS,
  };
}

/** What to call whoever wrote something. */
export const nameOf = ({ agents }: World, by: Entry['by']) =>
  typeof by === 'number' ? agents.find((a) => a.uid === by)!.name : by;
/** The version of each agent that's in use. */
export const inUse = ({ agents }: World) => agents.flatMap((a) => a.inUse ?? []);

/** One branch of a tenant, the way a service sees it. '' in an address is main, and null in here. */
export class Place {
  readonly world: World;
  readonly name: string | null;
  constructor(world: World, branch: string) {
    this.world = world;
    this.name = branch || null;
    if (branch && !this.branch) throw new Refused(`There's no branch called ${branch} in ${world.tenant}.`);
    if (this.branch?.gone)
      throw new Refused(`${branch} isn't there any more. ${this.branch.gone === 'Merged' ? 'It was merged.' : 'It was thrown away.'}`);
  }
  get branch() {
    return branchOf(this.world.space, this.name);
  }
  get view(): View {
    return viewOf(this.world.space, this.name);
  }
  /** It waits for an answer, and what waits is exactly these rows. */
  get locked() {
    return !!this.branch?.approval;
  }
  /** The tables with what this branch did to the schema. */
  tables(view = this.view): Table[] {
    const { base } = this.world.space;
    return base.tables.map((t) => {
      const table = withEdits(t, view.schema);
      return {
        ...table,
        count: countNow(base, t.id, view),
        ...(this.branch?.own.some((c) => c.table === t.id) && { changed: true }),
        ...(this.locked && { locked: true, columns: table.columns.map((c) => ({ ...c, edit: false })) }),
      };
    });
  }
  table(id: string, tables = this.tables()) {
    const table = tables.find((t) => t.id === id);
    if (!table)
      throw new Refused(`There's no table called ${id} in ${this.world.tenant}.`);
    return table;
  }
  rows(table: string, seen: Pick<View, 'changes' | 'until'> = this.view) {
    return rowsNow(this.world.space.base, table, seen);
  }
  /** The queries saved here. */
  get queries() {
    return queriesOf(this.world.space, this.name);
  }
  set queries(now: Saved[]) {
    this.unlocked();
    this.world.space = setQueries(this.world.space, this.name, now);
  }
  /** Adds to the log, here. */
  write(made: Written[]) {
    this.unlocked();
    const note = this.name ? `in ${this.name}` : undefined;
    this.world.space = write(
      this.world.space,
      this.name,
      made.map((c) => ({ ...c, note: c.note ?? note })),
    );
  }
  unlocked() {
    if (this.locked)
      throw new Refused("This branch waits for your answer, so nothing in it changes until you give one.");
  }
  /** How far the log is, as this branch reads it. */
  get lsn() {
    return this.name ? Math.max(this.view.until, this.view.changes.at(-1)?.lsn ?? 0) : (this.world.space.main.at(-1)?.lsn ?? this.view.until);
  }
}

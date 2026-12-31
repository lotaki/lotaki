export type Size = 'S' | 'M' | 'L' | 'XL' | 'XXL';
export const SIZES: Record<Size, { name: string; height: number }> = {
  S: { name: 'Small', height: 50 },
  M: { name: 'Medium', height: 52 },
  L: { name: 'Large', height: 60 },
  XL: { name: 'Extra large', height: 78 },
  XXL: { name: 'Double extra large', height: 92 },
};

/** The fourteen phases from docs/project-plan.md, from 0 to 13. `done` finishes "It's done when". */
export const PHASES: { name: string; size: Size; what: string; done: string }[] = [
  {
    name: 'Agree the design',
    size: 'M',
    what: 'Reviewed documents, prototypes for the risky ideas, and the storage engine chosen.',
    done: "an independent review has no serious finding open, both storage candidates have been through the same damage and power cut tests, 1,000 branches don't noticeably slow the parent, somebody else has tried the API examples, the benchmark goals are fixed, and each of the five extra kinds of data has a page on how it's stored.",
  },
  {
    name: 'Storage core',
    size: 'XL',
    what: 'Safe rows, the log, tenants, indexes, conflicts and reading at older moments.',
    done: 'nothing saved to disk is lost when the process is killed, the power is cut or a file is damaged, apart from one case the plan names, and a second store built from the log matches the first.',
  },
  {
    name: 'Languages and queries',
    size: 'XXL',
    what: 'DQL and DTL, the typed builder, schemas, migrations and a shell.',
    done: 'DQL and DTL do everything the Go versions do and pass the same test files, and random queries match SQLite once its handling of nulls is allowed for.',
  },
  {
    name: 'Plugins, search, permissions',
    size: 'XL',
    what: 'A plugin host with search built on it, plus roles, sharing, conditions and the access log.',
    done: 'search uses only the public plugin interface and always finds the latest write, and no test can read a hidden row.',
  },
  {
    name: 'Live data and jobs',
    size: 'L',
    what: 'Any query live, a change feed, and code that runs when a row changes.',
    done: 'clients that drop at random, lose access or outlive a power cut end up with the same result as a fresh query.',
  },
  {
    name: 'Server and clients',
    size: 'XXL',
    what: 'The server, TypeScript, Python and Go clients, server functions in TypeScript and Python, React, starter kits, Studio and backups.',
    done: 'a restored backup passes every check, and an outside security review finds no way across tenants.',
  },
  {
    name: 'Vectors, graph and AI',
    size: 'L',
    what: 'Recall, embeddings, and tools and limits for agents.',
    done: 'recall scores at least as well as Fabriq, our earlier data library, on the same questions, with no leaks.',
  },
  {
    name: 'Branches and history',
    size: 'L',
    what: 'Branches, undo, time travel, erasure and encryption.',
    done: 'an undo restores everything nobody has built on and lists the rest, and after an erasure the receipt is true.',
  },
  {
    name: 'Fast totals',
    size: 'L',
    what: 'Reports over very large tables, kept up to date.',
    done: 'totals of whole numbers and decimals match a full scan exactly while data is being written.',
  },
  {
    name: 'Time series and locations',
    size: 'L',
    what: 'Readings grouped by time, and searches by distance and area.',
    done: 'late and repeated readings end up right, and distance searches match a slow exact version, date line and poles included.',
  },
  {
    name: 'Shared documents, merging tables and files',
    size: 'XL',
    what: 'Edits that merge in documents and any table, presence, folders and uploads.',
    done: 'people editing at random, online and off, always end with the same document, and no file is lost or left behind.',
  },
  {
    name: 'Agents inside Lotaki',
    size: 'L',
    what: 'Agents you create next to your data, with parts you can swap.',
    done: 'the process can be killed at every point of a run with no change an inside tool made being lost or made twice, and no agent gets past a limit, an approval or an access rule.',
  },
  {
    name: 'Prove it',
    size: 'M',
    what: 'A task board in daily use, a trial plugin and a full comparison with Fabriq.',
    done: 'a month of daily use goes by with no data problem, the trial plugin needs no private access, and the benchmark bar is met.',
  },
  {
    name: 'Version 1.0',
    size: 'M',
    what: 'A frozen file format and plugin interface.',
    done: 'files from the last preview upgrade cleanly, and going back works.',
  },
];

/** The previews, by the phase each one comes after. */
export const PREVIEWS: { version: string; after: number; what: string }[] = [
  { version: '0.1', after: 2, what: 'Embed it in a Rust program' },
  { version: '0.1.5', after: 4, what: 'Embed it with search, access rules, live queries and approvals' },
  { version: '0.2', after: 5, what: 'Run it as a server with TS, Python and Go clients' },
  { version: '0.3', after: 7, what: 'Connect agents, with branches and undo' },
  { version: '0.4', after: 11, what: 'Everything planned for 1.0' },
];

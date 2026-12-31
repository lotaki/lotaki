# fabriq, feature by feature

Status: draft 3, 30 December 2026. Planning only. Based on reading fabriq at commit d751673, which is 55 commits after v1.10.6, and its admin console. No fabriq tests were run.

"Better" means the design removes a limit fabriq has. It stays a claim until [benchmarks.md](benchmarks.md) and the tests prove it. "Piece" is the part of [building.md](building.md) that builds it. A version followed by "later" comes after 1.0.

## Writing

| fabriq | Lotaki | | Piece |
|---|---|---|---|
| Create, update, upsert, delete, patch | Same, and any mix in one block of code | Better | 1.11 |
| Batch of commands, all or nothing | Any transaction, including reads in the middle. fabriq has no interactive ones | Better | 1.16 |
| Expected version | Rows remember their version and saving checks it | Better | 1.16 |
| Idempotency keys | Same, removed after a time you choose. We found no clean-up in fabriq | Better | 1.17 |
| A bookmark returned by each write | Always reading your own writes. fabriq carries the bookmark but nothing reads it yet | Better | 5.7 |
| Hooks before and after a write | Hooks, and jobs for anything outside | Same | 1.19 |
| Named actions with a schema, as agent tools, with simulation | Same, and also an API call and a command. Preview works on any write | Better | 4.10 |
| Outbox, relay, event stream | The log is written with the row, so there's nothing to relay | Better | 1.11 |
| Events hold only the new row | Old and new values | Better | 1.11 |
| Event upgraders | Same | Same | 4.12 |
| Reactors and a failed-job list, and workflows that don't survive a restart | Same, on by default, and workflows survive | Better | 4.9 |
| Who, why and what caused each event | Person, service or agent, plus the run and the change that caused it | Better | 1.11 |
| Tracing one record through every engine | One log to look at | Better | 5.18 |
| Erasing a record. Rows, outbox, vectors and locations are cleaned. Streams, graph, search, cache, live clients and backups are listed as unconfirmed | Every copy, including history, branches, files and backups, which fabriq's receipt doesn't mention | Better | 7.8 |
| Tracking your own events, such as "opened report" | An ordinary table with a time key | Same | 9.1 |

## Schema and tenants

| fabriq | Lotaki | | Piece |
|---|---|---|---|
| Entity definitions, and a command that writes the migration from the difference | One schema, compared and applied while `lotaki dev` runs | Better | 2.22 |
| Types defined while running, shared by the whole installation | Private to the tenant that added them, with every feature | Better | 2.24 |
| Typed field names, generated | Built into the schema, with nothing to generate in Rust | Better | 2.3 |
| Drift check | Same | Same | 2.22 |
| Expand and contract migrations | Built in, with the old and new app running together | Better | 2.22 |
| Row-level security in Postgres, and refusing a database user that skips it | Tenant in every key, one path for all data, no user that skips it | Better | 1.10 |
| Scope inside a tenant | A scope for each role and share | Better | 3.16 |
| Shards, database or schema per tenant | Lanes. Every feature works the same whichever you use | Better | 5.9 |
| Pinning a tenant to a shard | Pinning to a lane | Same | 5.9 |
| Creating, suspending and listing tenants | Same, and quicker to create | Better | 5.10 |
| Moving a tenant | Designed in fabriq but not built. Between lanes first, between machines in 2.0 | Better | 5.9 |
| Running on a connection your app already has | Embedding the whole database in your app | Different | 1.11 |
| Per-tenant sweeper, connection pools, autoscaler | Not needed | Gone | Not planned |

## Reading

| fabriq | Lotaki | | Piece |
|---|---|---|---|
| Get, get many, list, one | One typed query | Better | 2.30 |
| Filters: equals, ranges, in, like, null, or | Those plus DTL, nested values, arrays | Better | 2.18 |
| Loading related rows in a second call | Part of the query | Better | 2.20 |
| Raw SQL | DQL, and SQL in 1.2 | Better | 2.9 |
| Read-only SQL page for operators | A DQL page, and SQL in 1.2 | Different | 5.18 |
| Row cache and result cache | A shared result cache that's never out of date | Better | 6.10 |
| Text search in Elasticsearch, OpenSearch or Postgres | Built in, always current, with highlights, counts and fuzzy matching. Fewer knobs for relevance than Elasticsearch | Better | 3.10 |
| Vectors: 768 numbers, one per row, exact filters | Any size, several per row, any filter | Better | 6.2 |
| Vectors with their own details, listed or deleted by them | Vectors are columns, so an ordinary query does this | Better | 6.2 |
| Graph: a read-only part of Cypher | Relationship steps in any query | Different | 6.4 |
| Relationships that carry data of their own | An edge table with any columns | Same | 6.3 |
| Cypher itself | Not planned. It could be a plugin | Dropped | Not planned |
| Distance and containment searches | Same, in any query, live and with history | Better | 9.6 |
| Time series: raw ranges only, grouping isn't built | Ranges, grouping, gap filling, thinning out old data | Better | 9.4 |
| Tenant insights, rollups, named metrics | Totals over any table, kept up to date | Better | 8.3 |
| Percentiles and unique counts, estimated | Same, and exact if you want | Better | 8.4 |
| Analytics sink to Postgres, ClickHouse or DuckDB | Fast totals inside | Better | 8.2 |
| Choosing and hashing fields before they're exported | Same, as part of exports | Same | 1.2 later |
| History and branches: ordinary rows only | Everything, including search | Better | 7.3 |

## Live

| fabriq | Lotaki | | Piece |
|---|---|---|---|
| Live lists with filter, sort, limit | Any query | Better | 4.4 |
| Moving a live window for endless scrolling | Same | Same | 4.3 |
| Live totals | Same, starting from the real data. fabriq starts from changes only | Better | 4.3 |
| Which fields changed | Same | Same | 4.3 |
| Subscriptions with combining and catch-up | Same. fabriq's default lets everyone in, here access rules always apply | Better | 4.5 |
| Live query cluster | One machine until 1.1, then spread over copies | Later | 1.1 later |
| Offline cache and instant updates in TypeScript | Same, with less to write | Better | 5.14 |

## Documents and files

| fabriq | Lotaki | | Piece |
|---|---|---|---|
| Merging edits: values, counters, sets, lists, nested, rich text | Same, in ordinary transactions. Items in a list can also be moved and changed | Better | 10.16 |
| One event after a document has been quiet for a while | Each edit is a change. A reactor or agent can wait until it's been quiet for a time you choose | Same | 4.9 |
| Every raw edit can be kept and read back | Same, also for edits that lost | Same | 10.6 |
| A whole entity merges or none of it does | Any table or single column, next to ordinary ones, customers' own columns included | Better | 10.16 |
| Merged rows can't be written with ordinary commands. Queries and search see them after a quiet time, 30 seconds in the documentation's example | Written in any transaction and seen at once. Only text can be up to a second behind in search | Better | 10.16 |
| A merged result that breaks a rule is flagged and waits for an operator | The edit is refused and handed back to its author. Only text is flagged | Better | 10.17 |
| Presence | Same | Same | 10.5 |
| Document history, archived | Same as other history | Same | 10.6 |
| Direct upload links, partial reads, multi-part uploads | Same | Same | 10.7 |
| Files stored once by content, with a repair job and a grace period | Same idea. References are counted in the transaction, and a clean-up job removes unused files | Same | 10.7 |
| Folders and trash | Same | Same | 10.9 |
| Locks, mounts, shares | Same | Same | 10.8 |
| File permissions left to your app | Enforced by access rules | Better | 10.8 |
| Encrypted external file sources | Same, with key changes | Better | 10.11 |

## Agents

| fabriq | Lotaki | | Piece |
|---|---|---|---|
| Recall within a token budget | Same, from one moment, filtered first | Better | 6.7 |
| Remember, with a write policy and simulation | Same, plus limits and undo | Better | 6.11 |
| Layered summaries, lenses, playbooks | Same idea, as a plugin | Same | 1.2 later |
| Citations | Same, and one can be checked against the row as it is now | Better | 6.7 |
| Content guard | Same | Same | 6.11 |
| Model providers: OpenAI-style and Ollama, with a check command | Same, as services a plugin can add to, checked by `doctor` | Same | 6.6 |
| Recall quality tests | Same | Same | 6.7 |
| Watching for changes in meaning | Same | Same | 1.2 later |
| Twelve agent tools, part of the MCP protocol | Tools made from your schema, the full protocol | Better | 6.9 |

## Running it

| fabriq | Lotaki | | Piece |
|---|---|---|---|
| Library, binary, container, Helm chart | Same, except that the library is for Rust programs | Same | 5.20 |
| One Postgres for the basics, and up to five services for the full set | One process for everything | Better | 5.7 |
| `fabriq dev`, one command and a Postgres | `lotaki dev`, one command and nothing else | Better | 5.19 |
| Around 95 admin routes and a console with 24 screens | Admin API and Studio, where each screen is a plugin. The first version has tables, queries, live, schema, tenants, roles, shares, the access log, approvals, jobs, keys, backups and settings, and each later phase adds its own | Same | 5.18 |
| Console plugins | A plugin can bring an optional Studio half | Same | 5.28 |
| API keys, login | Same, with no default password | Better | 5.4 |
| Row policies that miss time series, locations, documents and files | Every kind of data | Better | 3.4 |
| Roles, relationships and conditions through a separate system, Warden, for rows, search, vectors, graph and live queries | Built in, for every kind of data and single columns, in the same transaction as the data | Better | 3.17 |
| Levels, purpose and consent, part of a value, totals only | New | Better | 3.21 |
| Walls and quotas | New | Better | 3.22 |
| Approval by several people, asking for access, standing in | New | Better | 4.15 |
| Obligations, such as asking for a second factor | A surer login for some rules | Same | 5.6 |
| Access that starts later and ends by itself | Start, end and condition on every role and share | Same | 3.16 |
| Kinds of resource and relation made while running | A tenant's own tables and links, with the same rules | Same | 3.17 |
| Permissions as files: check, compare, apply, export | `lotaki access` | Same | 5.17 |
| Spaces inside a tenant, and a limit on members of a role | Not in 1.0 | Later | 1.2 later |
| Noticing unusual behaviour | A plugin | Better | 5.29 |
| Warden logs its checks. Reads through fabriq go around that log, and fabriq has no list of which rows somebody saw | A log of what was read, changed and refused, which you can turn down or off | Better | 3.19 |
| Passkeys, second factor, organisations | fabriq leaves these to your app. A plugin here | Better | 5.28 |
| Metrics, traces, runbooks | Same | Same | 5.2 |
| Command line for operators | Same, and every command can print JSON | Better | 5.3 |
| Fixed error codes with safe messages | Those plus a place, a reason and a suggestion | Better | 2.32 |
| gRPC, HTTP and TypeScript clients | Same, plus Rust | Same | 5.13 |
| Go client, with builders made from the schema for conditions and commands | Filters, search and related rows typed in one query, any of them live, and the same tests as the other clients | Better | 5.24 |
| Linked into a Go program | Not possible. A Go program connects to a server | Gone | Not planned |
| Python client with untyped rows and blocking calls only | Types from your schema, and calls with and without `async` | Better | 5.25 |
| Recall from Go and Python | Same. Asking which summaries have changed since comes with layered summaries in 1.2 | Same | 6.7 |
| Rebuild, reconcile, lag tracking | Only an index check and rebuild | Gone | 3.8 |
| Tests that run on every backend | Same idea, plus the plugin test kit | Same | 3.2 |
| Standby and failover through Postgres | Its own copies and failover | Later | 1.1 later |

## What this means

Lotaki 1.0 covers every kind of data fabriq handles. These are missing from 1.0 and come soon after:

- **1.1:** copies on other machines, failover, and live queries spread over several machines.
- **1.2:** SQL, exports to other systems, layered summaries, watching for changes in meaning, adding console pages without a new build, company logins through SAML and company directories.

Cypher isn't planned at all, and neither is linking Lotaki into a Go program. Until 1.1, a product that can't be down while a machine is replaced should stay on fabriq.

Nothing about moving an existing product across is planned, since those stay untouched. An importer that reads from fabriq would be a sensible plugin if you ever want one.

## Agents: compared with Cortex

Cortex is your Go library for agents. It stays as it is, and this isn't a port of it. This compares with version 1.10.8.

| Cortex has | Here | Piece |
|---|---|---|
| Runs, steps and tool calls stored in a database | Same, in the same transaction as your data | 11.2 |
| Approvals, and runs that wait as a stored row | Same | 11.2, 11.11 |
| Leases, off by default | Always on | 11.2 |
| Tools marked safe to repeat, keys, and an "uncertain" ending | Same, and the careful way is always on | 11.4 |
| A limit on picking up a run that keeps crashing | Same | 11.2 |
| Shared budgets for a team | Same | 11.10 |
| Tools and results from outside | Same | 11.4 |
| Sequential, parallel, router, manager and debate patterns | Written with the parts in [agents.md](agents.md). The first three come as examples | 11.6 |
| Skills: a prompt text and knowledge, always loaded | Instructions, tools and knowledge under one name, loaded when needed | 11.6 |
| Checked results with evidence | Not built in. Citations from recall cover part of it | Not planned |
| Personas, traits and styles | Not built in. They're a context part someone can write | Not planned |
| Messages between agents | A table and a live query | 4.3 |
| MCP servers as tools | Same | 11.4 |

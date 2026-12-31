# Scale, speed, durability and tuning

Status: draft 6, 30 December 2026. Planning only. Every number here is a starting point until it's measured.

You shouldn't have to tune anything to begin with. When you do, you say what you want and Lotaki works out the details.

## Growing

| Step | What you get | When |
|---|---|---|
| 1. One lane | One commit thread, one folder | Phase 1 |
| 2. Several lanes | Many commit threads, each with its own files and its own group of tenants | Phase 5 |
| 3. Copies | Other machines follow the log and answer reads | 1.1 |
| 4. Automatic failover | A write counts once most of three machines have it | 1.1 |
| 5. Many machines | Tenants spread across a cluster and move while in use | 2.0 |
| 6. One huge tenant | A tenant's big tables split across lanes and machines | 2.0 |

Going up a step doesn't change your code. Steps 1 to 5 don't change your files either. For that to hold, three promises are made from day one: changes are ordered within a tenant and not across the whole database, every key says which tenant it belongs to, and the folder layout has lanes in it even when there's one.

Step 6 is different. A tenant split over several lanes has several logs, so it no longer has one order, and a place in its history is a set of numbers. Positions are sealed tokens with room for that, so your code won't notice. Its files are rewritten as it's split, and unique rules across the parts need an extra step, which makes those writes slower.

A tenant moves by copying a snapshot, following the log until it's nearly level, pausing its writes for a moment, then switching. Its branches, history and write keys go with it. The switch is one record in `home`, the small store outside the lanes, so a crash halfway leaves the tenant in one place. The tenant's commit records and its list of timelines come along, so saved positions stay good and no job starts over and sends its emails twice. LSNs in the new lane start above the tenant's old ones, and the tenant keeps those in everything it brings. The new lane's log gets a "tenant arrived" record, which makes backups take a fresh snapshot of that tenant before they drop the old one. The new lane is flushed before `home` names it as the owner, and the old copy is deleted only once the new one is confirmed. If a move fails, the leftovers are removed before anyone tries again. fabriq can place tenants on different databases but has no way to move one.

A few things follow from splitting tenants across lanes. A branch always lives in its parent's lane. Shared tables are stored once, in `home`, and every lane reads them there, so lanes can't disagree about them. A query fixes two moments when it starts, one in its lane and one in `home`. A schema change is applied lane by lane, which is why old and new versions of a table have to work side by side. `home` writes each step of the change and waits until every lane has confirmed it, with any stopped lane confirming before it opens again. A new column is filled in across every lane before a new limit on it starts counting, a new `allow` counts once every lane has the step, and old rules go only when every lane has finished. Moving a tenant waits while its old and new lanes stand at different steps of an open change. Piece 5.40 builds and tests that across lanes.

Idle tenants should cost close to nothing, since most products have many quiet customers. Their search writers close, their memory is released, and later on their files can move to object storage and come back when someone asks.

Until 2.0, one tenant is limited to what one lane can write. That's the honest ceiling, and the benchmarks will say where it is. And until 1.1 adds copies and automatic failover across machines, 1.0 runs on one machine: streamed backups and a second store on another disk protect your data, while losing the machine itself means restoring and being down while that runs. Regulated workloads that also need zero-downtime failover across machines should wait for 1.1.

## How safe a write is

You choose a default for the database and can change it for a single write.

| Setting | You get an answer when | What you can lose |
|---|---|---|
| `disk` (default) | It's flushed to disk | Nothing, unless the disk itself dies or is damaged |
| `soon(50ms)` | It's written and handed to the operating system, and flushed within 50 ms | Up to the last 50 ms in a power cut. Nothing if only the program crashes |
| `copies` (from 1.1) | Most machines have flushed it | Nothing, even if a machine is destroyed |

A database can also be opened entirely in memory, for tests. That's a way to open Lotaki and not a setting for a write.

Whichever you pick, a transaction is never half applied and the order is never mixed up. If a `disk` write is safe, everything before it in the same lane is too.

A live query or another reader can see a `soon` write before it's flushed. That's the trade you're making, and the docs have to say so. If a power cut then takes it away, the database knows it lost something: every client's saved position is checked when it comes back, and anyone who was ahead gets a fresh result. Indexes, jobs, copies and backups only read what's been flushed, so they're never ahead.

Copies protect you from a dead machine and not from a mistake. `lotaki backup` streams the log to object storage all the time, so you can restore the whole database, or one tenant, to a chosen moment. If a restored tenant links to a shared row that has since been removed, that row comes back closed to new links, and you're told. Stored files are backed up next to it, each one once, and kept for as long as a backup needs them. If that storage is unreachable for so long that the log has to be trimmed, the backup records the gap, `status` shows it, and a new full snapshot is taken when the storage is back.

## How fresh a read is

On one machine every read is current. With copies you can choose:

- `latest` asks the main machine.
- `mine` (default) is fast and always includes your own writes. The client keeps track.
- `within(5s)` accepts data up to 5 seconds old.

## Profiles

```toml
profile = "balanced"
memory = "4GB"
```

That's a complete configuration. One memory number covers everything, and Lotaki shares it out.

| Profile | For | What it changes |
|---|---|---|
| `small` | Devices, desktop apps, sidecars | About 64 MB, few threads, smaller caches |
| `balanced` | Most servers | |
| `writes` | Ingest, events, logs | Bigger write buffers, larger groups, more compression |
| `reads` | Catalogues, dashboards | Bigger caches, more aggressive tidying of files |
| `tenants` | Thousands of small customers | Quick opening and closing, strict fair shares |
| `agents` | Many branches and repeated queries | Shared results, branch limits, tighter budgets |

`lotaki config explain` prints every value, where it came from and what it does. `lotaki tune` measures your disk and memory, watches a workload and suggests changes, but never applies them on its own.

## The knobs

| Area | Setting | Starting default |
|---|---|---|
| Safety | `durability` | `disk` |
| Writes | `group.max`, `group.bytes`, `group.wait` | 1,000, 4 MB, none |
| Writes | `lanes` | 1, or up to half the cores in `tenants` and `writes` |
| Memory | `memory` | A quarter of what's available, never more than the container allows |
| Log | `log.keep`, `log.max_size` | 7 days, a fifth of the disk |
| Writes | `write_key.keep` | 24 hours |
| History | `history.keep`, per table | Off |
| Access log | `access.edits`, `access.reads`, `access.refused`, for the installation, a tenant, a table or a column | On, and measured in phase 3 |
| Access log | `access.sure`: soon, wait | soon |
| Access log | `access.keep`, `access.max_size` | 1 year, a tenth of the disk, shared out between tenants |
| Merging | `merge.keep` | 30 days |
| Search | `search.save_after` | 10,000 changes, or when memory is needed |
| Vectors | `quality`: fast, balanced, high, exact | balanced |
| Vectors | `compress`: none, bytes, bits | bytes, with the raw vector used for the final order |
| Queries | `query.time`, `query.memory`, `query.rows_read` | 30 s, 256 MB, 10 million |
| Live | `live.min_gap` | 50 ms |
| Tenants | `share`, `max_storage`, `max_writes`, `max_live` | Equal shares, no caps |
| Files | `compression` | LZ4 for new data, Zstd for old |
| Jobs | `jobs.threads`, `jobs.io_share` | 2, 25% |

Most can change while the database runs. Anything that can lose data, like `durability`, is written to the log when it changes, with who did it.

## Fairness

Tenants take turns at the commit thread and at query time, weighted by `share`. Network work and query work use different threads, so a heavy report can't stop health checks or logins. A query that goes over its budget stops with an error saying which limit it hit and how to raise it.

## Where the speed should come from

fabriq's write goes to a Postgres row and an outbox, then a relay sends it to Redis, and separate consumers feed the graph, search and caches. Lotaki writes one batch and flushes once. Reads don't cross a network when embedded, and a combined search, vector and relationship query runs in one place.

That's an argument, not a result. [benchmarks.md](benchmarks.md) says how it gets tested.

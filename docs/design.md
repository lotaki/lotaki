# Lotaki engine design

Status: draft 12, 30 December 2026. Nothing is built yet apart from throwaway storage tests. It has been through six rounds of independent review. The rules added after the last one haven't been checked by the reviewer, and [project-plan.md](project-plan.md) lists them.

Lotaki is a database written in Rust. You can run it as a server or link it into your Rust backend, and it's the same engine either way. Rows, history, search, vectors, relationships and live updates all live in it, so there's nothing else to run next to it.

It shares no code with fabriq, which joins Postgres, Redis, a graph database and a search engine together. A lot of fabriq's design exists to keep those in step. Lotaki has one store, one log and one clock, and this design leans on that wherever it can.

## The five rules

1. A write that was acknowledged as saved to disk is never lost. [storage-core-plan.md](storage-core-plan.md) names the one case where a damaged disk can hide it.
2. Everything you read in one query comes from the same moment, whichever index it came through. An operator's query across tenants in different lanes is the exception, and reads one moment per lane.
3. Every kind of data follows the same path: same transactions, same log, same access rules, same live updates. There are no side doors.
4. One tenant can't read another's data, or use up its share of the machine.
5. Any limit is documented and gives you a clear error.

Rule 3 is where fabriq had to give way. Its vectors, locations and time series are written outside the event path, so they're missing from history and live queries.

## How a write works

1. Your code runs against a snapshot. Lotaki records every key and index range it reads, and what each search depended on.
2. The changes go to a commit thread, which checks that nothing you read has changed since. If it has, your block runs again.
3. The thread gives each transaction the next log sequence number (LSN) and gathers whatever else is waiting into one batch.
4. Rows, indexes and the log record are written in one atomic batch and flushed to disk.
5. After the flush, readers see the new snapshot and callers get their answer.

The flush comes before readers see anything, otherwise a power cut could erase something they already acted on. You can choose the faster `soon` setting for writes where that's acceptable, and [scale.md](scale.md) says what you give up.

One thread sounds slow, but the flush is the expensive part and one flush covers many writes. When one thread isn't enough you add lanes, described in the same document.

Some fields get hot, like a view counter. `add`, `max` and "append to list" are operations that combine, so a thousand people adding one don't clash. The commit thread can hold such a field within bounds, so stock never goes below 0 even when two people buy the last one at once.

A row you loaded earlier remembers its version, and saving it checks that version. Saving an old copy over someone's newer edit takes a different method with a blunt name.

[storage-core-plan.md](storage-core-plan.md) has the details, including what's on disk.

## The change log

Each record says when, which tenant, who did it (a person, a service, or an agent acting for a person), and what changed. It's written in the same batch as the row, so the two can't disagree.

Live queries, indexers, background jobs, undo, copies and backups all read this one log. The rule for what goes in it is that a copy of the database can be built from a snapshot and the log alone, and a test does exactly that. The keys that seal personal data are the exception. They never go in a log, so a copy gets them by a route of their own.

It's kept for 7 days by default. The rows are complete without it, so anything that falls behind starts again from the rows and is told so.

A place in the log is more than a number. It includes which run of the database it came from, so a client or an index that was ahead when the power failed, or before a restore, is told to start again and doesn't carry on from the wrong place.

## Nothing lags

Building a full-text index is slow. A Tantivy commit took about 170 ms in the test, far too long to hold up a write, so it runs behind.

You never see that. A search asks the main index, then checks the few rows that changed since the index was last saved, using a small in-memory index, and merges the two. Every hit is checked against the row as it is in your snapshot, so you always get the right set of rows.

Ranking needs more care, since scores depend on how common each word is. Both parts are scored with one combined set of word counts. Those counts are held still for as long as you page through a result or watch it live, so rows don't swap places when nobody changed anything.

| Index | Updated |
|---|---|
| Primary, secondary, unique, expression, links, graph | In the write itself |
| Full text, approximate vector, columns for analytics | Behind, with recent changes merged in when you read |

Indexes are saved when enough has changed or memory is needed, not on a clock, because a thousand busy tenants saving every second would never keep up. Small tenants don't get an index file at all, since checking a few thousand rows directly is quicker. If one tenant's indexer falls behind, that tenant's searches slow down first and then its writes are held back. The others don't notice.

**Searching the past or a branch** works for as long as you keep it. Lotaki has a list of rows whose old version was kept, in order, and checks those alongside the index. The further back you go the more there is to check, so a long-lived branch gets a small index of its own.

**One exception.** While people are typing in a shared document, search finds the last readable version, which can be up to a second old. Opening the document always shows every saved edit.

## Live queries

Lotaki already records what a query read, so it can tell when a write touches it. That gives every query a live form:

- Filters, sorts, limits and totals are updated directly from each change.
- Anything else (joins, graph walks, search) is run again when something it depended on has changed, and you're sent the difference. Runs are spaced out so a busy table can't cause a storm.

For this to work, each kind of index has to say what a search depended on. A search that found nothing still depends on something: a new row that would match. When an index can't be precise, the answer is the whole table.

A query using the current time refreshes on an interval you choose. The only queries that can't be live are those with random results or calls to outside services.

**After a dropped connection** the client sends back a sealed token. It holds the position, the query and a fingerprint of the person's access. Simple queries carry on from there. A fresh result is sent when the person's access or the rules changed, when the query uses the clock, when it's the kind that gets run again, or when the position is no longer valid. The library works out what's different, so your code sees changes either way, and rows someone may no longer see disappear from their screen.

Identical queries by people with the same access share one copy. If someone's access changes or runs out while they're connected, their live queries restart.

## Branches and history

A branch is a copy of a tenant that costs almost nothing to make. Creating one writes a single record: its parent, and the moment it started from. The parent's commit thread writes it, so nothing can change in between. Only rows you change in it take up space.

For that to work, the parent has to keep a row's old version when it's overwritten while a branch still needs it. The commit thread moves the old version, and its old index entries, into a separate area called `past`. If no branch or history setting needs it, nothing is kept and there's no cost.

The same area gives you history. Turn it on for a table and you can read it as it was at any time you've kept. Today's access rules apply to the old version and to the row as it is now, so making a row private hides its past too. If the row has been deleted since, only someone with full access can read its past. A column is hidden if it's hidden in either version.

**Reading.** A branch looks at its own rows first, then its parent's, so a long chain of branches gets slower. Chains stop at 16 levels, and any branch can be turned into a full copy. A parent that expires while it still has branches is hidden and kept until they're gone. Reading a table's history at an older moment has no branch to turn into a copy. Looking up one row by its key seeks straight to that key and moment in `past`, so a year of history hardly slows it. Scanning a range at an older moment has to pass the newer versions of each key in that range: after a few versions of one key it seeks forward to the next key and doesn't step through every version, and every version it steps over counts towards the query's row budget. Even with that jump, a range scan in the past over rows that change hundreds of times costs more than a scan of today's data, and pieces 1.18 and 7.5 measure how much before any speed is promised.

**Access.** People's current access always comes from the parent, now. Someone removed from a team loses the branch as well. A branch can have its own tables and rules, so you can try new ones, but they can only hide more than the parent's current rules do and never less. If a row still exists in the parent, you also have to be allowed to see it there now. So when a row is made private after the branch started, it disappears from the branch as well. If the parent has deleted the row, today's rules are applied to the last version it had there, and that version is kept for as long as a branch still holds an older one.

**Merging** replays the branch's changes on the parent and runs every check, unique rule and hook again on the result. If both sides changed the same row, you're shown both and choose, except for columns that merge by themselves. Two different rows that break a rule together are caught only if the rule is written down, as a check, a bound or a unique value. If you need more, open the branch with `track_reads`, and the merge also stops when anything the branch looked at has changed. What it looked at is saved with the branch, for as long as the branch exists. Branches of agents that Lotaki runs check less, so that an approval isn't lost to every small change: what they write, what they read of the same row, and what a call says it relies on. A branch can also be brought up to date before that: Lotaki makes a new one from now and replays the changes on it, with the same checks as a merge, and lists any that clash. A merge too big for one transaction is loaded in stages and appears all at once, the same way `import` works, and what its checks relied on is looked at again just before it appears.

Columbia's tests found that today's databases either branch cheaply or run fast inside a branch, and rarely both ([BranchBench](https://daplab.cs.columbia.edu/general/2026/05/26/branchable-databases-arent-ready-for-agentic-workloads.html)). This design aims at both, and it needs a prototype before anyone relies on it.

## Undo

An agent's run can be undone from the log. Lotaki first works out a plan and shows it to you:

- A column that nobody has changed since goes back to what it was. That's decided per column, so an embedding being refreshed or a colleague editing a different field doesn't get in the way.
- A column someone changed since is left alone and listed.
- A row the run created is deleted, unless other people's rows now point at it. Then it's listed.
- Anything that would break a unique rule is listed.
- Data erased for privacy reasons is never brought back.
- The record of the run itself stays: its steps, approvals and what it spent.

You choose what to do with the list, and then it's applied as one transaction, or in stages if it's too big for one. So a run can always be undone as far as nobody has built on it, and you see exactly what's left. It reaches back as far as the log is kept.

## Erasing a person

You mark which columns are personal and whose they are. Those values are encrypted with a key that belongs to that person, everywhere they're stored: rows, log, history, branches, files and backups. Erasing the person destroys the key, so every copy becomes unreadable at once, old backups included.

The same seal goes on whatever Lotaki works out from those columns, such as embeddings and model answers, and on the saved answers of writes that touched them. When something comes from several people's data, it takes all of their keys to read it. Kept totals are the exception, since one erasure would destroy everybody's total. They're worked out again without the erased person.

A personal file has a key of its own, sealed once for each person whose row points to it. Two people who upload the same file still share one stored copy, and erasing one of them leaves the other's file readable. The receipt lists files kept for that reason.

A personal column can't be part of a row key, since keys are copied into links, history and the log. The same goes for a column you have sealed for another reason.

A few places can't use the key, and those are cleaned directly:

- Search indexes, vectors and ordinary indexes hold readable text. Every lane first confirms it will refuse anything else sealed with that key, so a write already under way can't slip in afterwards. Then the entries are deleted, including old ones kept for history and those of an import still waiting. After that no lane writes anything with this key any more, not even a delete. The key is destroyed as soon as every table has that on the disk, in every second store too, so no log is needed any more to bring one up to date. Last, the files that held these entries are rewritten in full, because a deleted name stays in an old file until then. That's done within 7 days unless you set another time, together for all erasures of those days, and the receipt names the day. In the log these entries are sealed with the person's key from the start, and a backup leaves out the index tables, their older entries and the blocks for fast totals, so neither has anything to clean.
- Exact lookups and unique rules on a personal column use a keyed fingerprint. Sorting by one needs a readable index, and the schema tool warns you about that.
- Everything else is sealed or left out. [One list](storage-pages.md#what-may-be-readable) has a line for every table, log record, file and copy that says what may be readable there, and a test searches all of them for an erased name.
- The log refers to people by an actor record. Erasing unlinks the record, and other people's history stays as it was.

**What's left behind.** An erased value reads as "erased", which is different from empty, and every personal column can hold it in the generated types. One erased person therefore can't make a whole list fail. A value counts as erased only if its key's ID is on the erased list. A key that can't be opened for any other reason is an error, and editing the row keeps the sealed bytes, so a damaged file never turns into an erasure. Checks and unique rules skip it. Lanes refuse only new values sealed with an erased key, so the rest of the row can still be edited, and the old sealed bytes are replaced by the marker when that happens.

The keys have their own backup, kept for a short time you choose. A new key reaches it before any log that uses the key is sent to a backup, so a restored row always has its key. An old key backup is only deleted once a newer one has replaced it. If that job keeps failing, `status` says so loudly, and the date on the receipt moves. `backup verify` opens sealed values as part of its test. The receipt lists what's gone, what's still being rewritten and until when, second stores that were struck off, and the date the last key backup expires. The erasure is complete once all of that is done.

**What protects the keys.** The key files and their backup are sealed with one root key that you supply from outside, such as a file kept elsewhere or a key service. Without that, whoever takes the disk has both the data and the keys. **With it, they still have a lot.** Lotaki seals the columns you mark, personal ones and any other you choose. It doesn't encrypt whole rows, so every column you didn't mark is readable on the disk, and so are the keys of rows and the search and sort indexes, those over personal columns too. If a stolen disk worries you, encrypt the disk. Losing the root key means losing every sealed value, and the docs say so plainly. A wrong one stops the database from opening. You can change it while running: every key file is sealed again, and the old root key is needed until the last key backup made with it has expired. Each key entry records which tenant it belongs to, `meta` names the tenant's own system keys, and the erased-key list pairs each key ID with its tenant's lasting ID, so restoring one tenant in another installation brings only that tenant's keys and erased IDs (opened with the old root key and sealed with the new one, keeping their 16-byte IDs in companion files where file numbers overlap). The key backup is kept somewhere other than the ordinary one.

An erasure counts as a change to every row it touches. If someone had a form open with the old name in it, that value counts as untouched when they save, and their other edits go through.

A restore can't bring someone back. Every key has a random ID that's never used again, even after a restore. Keys made ahead of time are backed up before they're used. After a restore none of the old ones is used for anything new, and they're kept until the last backup that could need them has expired. The IDs of erased keys are kept in a list next to the backups, with no names in it, and it's applied before a restored database opens. The receipt isn't finished until that list has been written. Each version of the list has a number, so a restore notices when it's missing or out of date, and stops.

Text that merely mentions someone, in a column you didn't mark, isn't found by this. The receipt says so. If a rule forbids changing a record and the law requires erasing a person in it, erasure wins and leaves a marker.

## Kinds of data

| Data | How it's stored |
|---|---|
| Ordinary rows | Row store, columns by ID, with a key of one or more columns |
| Time series and events | Rows first, then packed by column in blocks of time |
| Vectors | A column of any size you choose. The raw vector is always stored, apart from what people write |
| Relationships | Links and edge tables, indexed in both directions |
| Locations | A geometry column with a spatial index |
| Documents edited by several people | Each edit is a small row, and a readable version is folded from them |
| Files | A column that points to content stored once per tenant, locally or in object storage. Personal files are sealed |
| Fast totals | Column blocks built from the log |

All of them are in 1.0. Each can be used in one query and changed in one transaction. File contents are stored first and then referred to by the transaction, so a crash can leave an unused file and never a row without one.

### Tables that merge

You can mark a column as merging, or a whole table, and then edits to it don't clash, also when they were made offline. A value takes the newest edit, a counter adds everything up, and sets, lists, maps and text keep both people's changes. Such a column sits next to ordinary ones in the same row and transaction, and the result is there for queries, indexes and rules at once. These are often called CRDT tables, and [merging.md](merging.md) has the rules.

## Tenants

Every key starts with a number for the tenant or branch it belongs to. You can only read and write through `db.tenant("acme")`, and you also say who's asking: `.as_person(ann.id)`, or `.full_access()` for code that acts for nobody. Forgetting either one doesn't compile, and the log records which it was. Using one that doesn't exist is an error the first time you touch it. On a server both come from the login, unless the login has the right to name a person. An agent is named together with the person it acts for, with `.as_agent("planner", ann.id)`, and a service with `.as_service("billing")`.

Some data belongs to everyone, like a list of countries. A `shared` table is stored once, outside the lanes, and every tenant reads it directly. A query then has two moments, one for the tenant and one for shared data, and both are fixed when it starts. Reading a shared row counts as a read like any other, so a write that relied on it runs again if it changed. Deleting one happens in steps. It's closed to new links, every lane confirms that, the lanes are checked, and only then is it removed. Shared tables are written through a handle of their own, which a server gives only to operators.

Tables you define in code are the same for all tenants. Tables and fields added while running belong to the tenant that added them, and nobody else can see their names. They get every feature a normal table has.

Full-text indexes are kept apart per tenant, since a shared one would let one tenant's words affect another's ranking.

Operators can query across tenants through a separate handle that's logged every time.

## Access rules

Rules are written in DTL inside the schema and checked by the core on every read and write. That includes search hits, each step of a graph walk, totals, live updates, files, and hints in error messages.

A rule can use roles, relationships between rows, conditions on the person or the row, or a limit for one task. Customers can make roles of their own, and your operators can have roles across customers. [permissions.md](permissions.md) describes those, and the log of who saw and changed what. This section has the rules that hold whichever of them you use.

- Reading, inserting, updating and deleting each have rules of their own, and each is closed until an `allow` opens it. A `require` is a limit that nothing gets past. Both can speak about a single column, so someone may change the tags and not the title.
- Changing or deleting a row also needs the read rule on the row as it was, whichever call you use. If you couldn't have read it, the answer is "not found". Without that, someone could move a hidden row to their own site by its ID and then read it.
- Setting a link needs the read rule on the row it points to. Otherwise the answer is the same as for a row that doesn't exist, so nobody can test which hidden IDs are real.
- You may move a row to a place where you can no longer see it, if the update rule allows it on both versions. Handing work to another team needs that.
- An update has to be allowed on the row as it was and on the row as it will be. Otherwise someone at one site could pull a hidden row over to their own, or push a row into a site they can't touch. An insert is checked on the new row and a delete on the old one.
- A table without a rule is closed to people. Only code with full access can use it, and the schema tool lists every table in that state.
- A rule can hide a single column as well. The column then arrives marked as hidden and not as an empty value. Filters, sorts, joins, totals and error messages treat it as hidden too, so nobody can work the value out by asking about it. Saving a row never writes a column you couldn't read, and setting one is refused unless a rule allows it. If a hidden column changed since you loaded the row, you're told that a column you can't see was changed.
- Whatever is worked out from a hidden column is hidden too: embeddings, stored model answers, computed columns, recall and files. Text search keeps the words of each column apart and counts only matches in columns you can see. An embedding made from several columns is hidden if any of them is.
- A column that a rule can hide, or that's personal, is declared with a wrapper type that has room for "hidden" and "erased". A rule that hides an ordinary column is refused when the schema is checked.
- A check, bound, unique rule or access rule that reads a column someone may not see can give its value away, one try at a time. So can an action with access of its own that fails depending on something the person, or the models of an agent, may not see. The schema tool lists every one, and you have to mark it as allowed. Its error never names the column. The engine can't see what a worker copies into another table, so that table needs rules of its own. The same goes for what an agent writes, and there the schema tool shows what it could have copied.
- `as_person` takes an ID. The facts that decide access, such as a role or a site, are columns of a table named in the schema. They're read as they are now, also when the rows come from an older moment, and a write checks them again when it commits. Facts that a login or your program supplies itself are marked so in the schema and carry an end time, and they're only as fresh as that.
- A rule can use those facts and look things up in other tables, such as team membership. Whatever it looks up counts as something the query read.
- If a rule needs a fact the person doesn't have, the answer is unknown, and unknown opens nothing, also behind a `not`. Without that, someone with no site would match every row with no site. The same goes for an erased value, an error and a clock in doubt.
- Changing, adding or deleting something a rule depends on, such as a team's members or the folder a row is in, takes the right to give what it opens. The only thing that doesn't is who may see a new row itself.
- Rules are checked again when a write commits, so losing access in between stops it. That includes access that ended by the clock.
- When several identities count at once, as with an agent that works for a person, each has to say yes on its own.
- The schema can say that outsiders write to a column. That hides it from nobody. It limits what an agent may do after reading it, as [agents.md](agents.md) describes.

### When one write causes another

Some writes happen for someone or because of someone, so it has to be clear whose access counts:

| Write | Whose access counts |
|---|---|
| Rows a hook adds to its plugin's own tables | The plugin's. An audit entry doesn't need Ann to have access to the audit table |
| Rows a hook adds anywhere else | The caller's |
| A merge, an approval or an undo | The person who starts it, on every row and column. Changes they can't see are counted, and it waits until someone with enough access agrees |
| An agent's changes, once approved | Both. The agent must have been allowed to make them, and the person must be allowed to approve them |
| Cascades | Full access, since the schema declares them. Checks and hooks still run on every row, and you're told how many hidden rows were touched |
| Rows an import adds, changes or removes | The person who starts it. Each removed row needs their read and delete rules. If a row of that source is hidden from them, or they may not delete it, nothing is removed and they're told the source holds rows they can't replace. The schema can also name who may replace a source, and that person replaces all of it |
| Actions, saved queries that write, and triggers | The caller's, unless an action is declared otherwise. An agent may call one of those only if the schema lists it for that agent |
| A function or procedure that runs in your own program | The caller's, for that one call. An `action` is one transaction that can retry and be previewed; a `procedure` calls outside services and opens transactions of its own, never retries as a whole on a conflict, and is refused by `preview`. Neither can be declared with access of its own. A call made in a branch reads and writes that branch. Its name, what it takes and which columns it writes are part of the schema and change with a migration. The program sees what the caller may see, so offering one takes a right of its own on the program's login, for named functions and tenants. An operator gives that right, and changing the schema doesn't include it |
| Reactors, workers and schedules | An identity of their own |
| An agent Lotaki runs | Everyone in the chain, each checked separately: the person who asked, every agent involved, and the owner of each one a customer made. One that starts by itself has an identity of its own, or its owner's. See [agents.md](agents.md) |
| Changing a table, rule, action or reactor, also through a merge | Only someone with the right to change the schema. Nobody can give an action or reactor access they don't have themselves |
| Making a role, giving it to someone, sharing a row | The person who does it. It takes a right to give, which is separate from using it, and it can't be used for yourself. See [permissions.md](permissions.md) |
| Erasing a person | A right of its own. It reaches every row, hidden ones included, and the receipt counts them |
| Expiry, filling in new columns, upgrades | Lotaki itself, and the log says so |
| Edits made offline | The person's access at the moment the edit arrives |
| A program connected over the network | The login's. A login can be given the right to name a person, and separately the right to full access, each for named tenants. Naming a person never gives more than that person has. Anyone else gets an error |

An approval names the exact position of the branch the person was shown. If the branch has changed since, or the parent changed a row in it, the approval no longer counts and the new difference is shown. For branches of agents that Lotaki runs, only the three things in [agents.md](agents.md) count. Every change must have been shown to, and be allowed for, at least one of the people who approved it, and the log records who approved what. An agent can't approve anything, not even for the person it acts for.

An undo that includes something you can't see waits as a whole, so it never lands half done.

A rule compiles to the same thing whether it runs as a lookup in an index or row by row, and a test compares the two.

## Storage

redb and fjall were the first two candidates. Each command wrote five keys, and every commit was flushed.

| | fjall 3.1.13 | redb 5.0.1 |
|---|---|---|
| Commands/s, 1 per commit | 247 to 272 | 220 to 228 |
| Commands/s, 10 per commit | 2,292 to 2,820 | 1,326 to 1,471 |
| Commands/s, 100 per commit | 19,611 to 24,681 | 4,986 to 5,959 |
| Point reads/s, one thread | 615k to 866k | 2.46M to 3.81M |
| Rows scanned/s | 4.6M to 7.2M | 22.0M to 37.3M |
| Size on disk after the run | 122 to 307 MB | 136 MB |

redb ran with its default commit. These come from a busy M5 Max laptop with data that fits in memory. Trust the ratios more than the totals, and don't publish them.

Neither was safe enough as it is. fjall can open normally with part of the saved data missing when its journal is damaged in the middle, and that breaks rule 1. redb has gaps of its own, and its safe mode writes a quarter of what fjall does.

So Lotaki writes its own log and keeps the tables in `lsm-tree`, the crate under fjall. That's as fast as fjall in the tests, lost nothing silently in 482,260 damaged files, and is ready quickly after a crash however large the database is. [storage-core-plan.md](storage-core-plan.md) says what it rests on and what it doesn't do well.

## Extending it

The core is closed and small. Search, vectors, graph and everything after them are plugins using the same public interface as yours. See [plugins.md](plugins.md), and [crates.md](crates.md) for how the code is split.

## Testing

- Random operations run against Lotaki and a simple in-memory model that keeps every version. Results have to match, now and at older moments.
- A second database is built from a copy and the log, and has to come out the same.
- The process is killed at random during writes. On Linux, unflushed writes are thrown away the way a power cut would.
- Search, vector and live results are compared with a slow version that scans all the rows.
- The same question is asked through each query language and the answers compared.
- Backups are taken during writes, restored and compared.
- Files from every released version are kept and opened by CI.

[cases.md](cases.md) lists the use cases and edge cases. Each row becomes at least one test.

## Who else does this

SurrealDB is the closest: Rust, embeddable, several data models, live queries, plugins, and years ahead. Its core is under a licence that stops you offering it as a hosted database. Turso is rewriting SQLite in Rust and its repository still says it isn't ready for production.

Lotaki has to win on five things: queries where every part is from the same moment, live versions of any query, branches and undo made for agents, tenants you can't mix up, and an API people enjoy. If those don't matter to its first users, stop and rethink.

## Open technical questions

Each needs a small throwaway prototype, and could change the design.

| Question | Why it matters | When |
|---|---|---|
| Can branches stay fast with thousands alive, and with an LSN on every index entry? | Mostly. The prototype passed four of its six marks, and [storage-core-plan.md](storage-core-plan.md) lists what it changed | Reviewed before the file format |
| Do typed query closures compile fast, with readable errors? | It shapes the Rust API | Phase 0 |
| How much does merging recent changes slow a search, with a thousand tenants writing? | It's the promise behind "nothing lags" | Start of phase 3 |
| Does re-running queries for live updates hold up on busy tables? | It's the promise behind "any query can be live" | Start of phase 4 |

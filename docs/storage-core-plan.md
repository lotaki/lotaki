# Storage core plan

Status: draft 12, 30 December 2026. This is phase 1 of [project-plan.md](project-plan.md). No code exists yet. It has been through six rounds of independent review. The rules added after the last one haven't been checked by the reviewer, and [project-plan.md](project-plan.md) lists them.

At the end of this phase you have a Rust library that stores rows safely, keeps a change log, enforces unique values and links, and keeps tenants apart. There's no query language, server, live query or search yet. Those come after, on top of this.

## The app it's built around

The first application is a small shared task board, written new for Lotaki. No existing product is touched. Each workspace is a tenant.

It was picked because it's easy to understand and it needs each thing Lotaki has to be good at: people move the same card at the same time, boards update live, the activity feed is the change log, and later on you search the comments.

| Table | Columns | Indexes |
|---|---|---|
| `member` | id, email, name | unique (email) |
| `board` | id, name | |
| `card` | id, board, lane, position, title, body, assignee | (board, lane, position), (assignee) |
| `comment` | id, card, author, body, at | (card, at) |

`card.board`, `card.assignee`, `comment.card` and `comment.author` are links to other tables. `position` is a text sort key, so moving a card rewrites one row.

The storage core has to support these operations before it's done:

1. Load a board: every card in order, by lane.
2. Move a card, and get a clear conflict if someone else moved it first.
3. Add a comment, and list a card's comments newest first.
4. Refuse a second member with the same email in one workspace, while allowing it in another.
5. Refuse to delete a card that has comments, and allow deleting the card and its comments together.
6. Read the last 50 changes in a workspace, and carry on from a saved position.

## What the code looks like

The core is ordinary blocking Rust and doesn't depend on Tokio, the read and write gate from piece 1.28 included. The async API wraps it in phase 2. Access rules come in phase 3, so until then everything here has full access. These names are a starting point:

```rust
let db = Core::open(path, schema)?;
let ws = db.tenant("acme")?;          // an error if it doesn't exist

// Reads all come from one consistent snapshot.
let snap = ws.snapshot();
let cards = snap.scan("card_by_board", ("b-1",))?;

// Runs again by itself if something it read has changed.
let done = ws.transact(|tx| {
    let mut card = tx.get("card", "c-9")?.ok_or(Error::NotFound)?;
    card.set("lane", "done");
    tx.put("card", card)
})?;

// The change feed, starting after a position you saved.
let changes = ws.changes_after(&done.position, 50)?;
```

A row you loaded earlier remembers its version and the position it was loaded at. If a restore, or a power cut with `soon` writes, has made that position invalid, saving is refused, because the same version number could mean something else by now. `tx.put` compares it with the stored one and returns a conflict if someone changed the row in between. Writing over whatever is there has its own name, `tx.overwrite`, so nobody does it by accident.

Combining changes such as `add` don't raise the version. A card with a view counter would otherwise refuse every form that was open for more than a moment. If you set that column yourself in a `put`, its value is compared too.

## Positions

Every transaction gets the next log sequence number (LSN) in its lane. A bare number isn't safe to hand out, though. After a power cut or a restore the counter can go back, and a client holding "position 3" would then miss new changes numbered 3.

So a position is a timeline, an LSN and a place inside that transaction. The last part matters when a transaction or an import is too big to handle in one go: a job can save where it got to and carry on from there. Every time a lane is opened, it writes a new random timeline ID along with the LSN it starts from. The list of earlier timelines and where each one ended is kept for good, since each start adds only a few bytes and a row loaded weeks ago must still be savable. Following the feed from an old position also needs the log to reach back that far. A saved position is good only if its timeline is on that list and its LSN isn't past the end. Anything else gets a clear "start again" answer.

This covers crashes, restores, and someone copying a folder or a stopped virtual machine and running both. It doesn't cover a machine copied while it's running, memory included, because that copy carries on without opening anything. The docs say to stop Lotaki first. A new timeline is also written after an ordinary restart, so it can't tell a copy from the original. For work that mustn't run twice, such as agents, the database also remembers the machine and folder it last ran in. Rows on disk only need the LSN, since everything stored belongs to the current history.

Positions leave the core as sealed tokens. Clients can't read or compare them, which also stops one tenant from working out how busy its neighbours are. Since a client can't tell which of two tokens is newer, it sends the one it has with each request and gets back one that covers both. The token has room for more than one LSN, because a tenant split over several lanes will need that in 2.0.

## What's on disk

The keys and values of everything Lotaki stores are in [storage-pages.md](storage-pages.md).

```
data/
  home/        tenants, schema, shared tables, which lane holds whom
  keys/        keys for personal data, kept out of everything else
  lanes/0/     one lane: rows, indexes, log
```

`home` is one more lane, with the same keyspaces, commit thread, log, timelines, tests and backup as the others. It holds different things: tenants, schema versions and shared tables, each stored once and never copied into other lanes. It always flushes before it answers, whatever setting is asked for, since lanes rely on what it says. With one place saying which lane owns a tenant, a crash in the middle of a move can't leave two owners or none.

`keys` holds the keys that seal personal data, the key of each agent run, and the secrets tools need, and it's deliberately not a lane. Destroying a key has to destroy it everywhere, so keys never go into a log, into `past` or into an ordinary backup. The log only mentions a key's random ID. The files are sealed with a root key that comes from outside the database. Copies of the database and the short-lived key backup get keys by a route of their own. The keys sit in many small files, each stored twice with a checksum. A file is changed by writing a new one and renaming it, and destroying a key does that to both copies before the receipt says it's gone. The damage tests cover these files too. An SSD may hold the old bytes for a while in places no program can reach, and the docs say that.

These parts are flushed separately, so the order between them has to be spelled out:

- **A key before what it seals.** A person's new key is flushed in `keys` before the first row using it is queued for a lane. A crash in between leaves an unused key, which harms nothing.
- **A branch is made by its parent's lane.** The commit thread writes the branch and starts keeping old values for it in one batch, so no change can slip in between. If the branch also needs older shared rows, that's noted in `home` first.
- **Shared rows count as reads.** `home` tells every lane about each change to a shared table, and a lane's commit thread checks shared reads against those as well. Writes to a shared table can't depend on a tenant's rows, so there's no loop.
- **Taking access away in `home`,** such as a global role, is answered only once every lane's commit thread has confirmed it. A lane that has stopped confirms before it opens. In a tenant's own lane, a change to permissions is flushed to `disk` whatever setting is asked for.
- **Deleting a shared row** closes it in `home`, then waits until every lane's commit thread has confirmed it will refuse new links to it. Only then are the lanes checked, with their branches and any import still waiting, and the row removed.
- **One clock** stamps commits in every lane and never runs backwards. If it jumps forward by more than a few minutes, everything that deletes by age stops and you get an alarm until someone confirms the time. Until then commits are stamped just after the last good time, so a wrong moment doesn't stick. Time that passed while the program was closed or the machine slept isn't a jump. It's checked against a time server or the backup storage if there is one, and otherwise nothing is deleted by age until the clock has run for an hour or someone confirms it. Reading doesn't wait for that: the contents of a run can't be read once their time is over, deleted or not. If the clock turns out to be behind the last stamp by more than a few minutes, you get an alarm, and an operator can set the time back, which starts a new timeline. One wrong moment would otherwise trim the whole log. Each commit also records the `home` position it saw, timeline included. Restoring to a moment brings `home` to that same moment, so tenants are owned by the lanes that had them then. The latest moment you can restore to is the last one that every lane and `home` both cover. The keys never go back: a restore always takes the newest key backup and adds it to the keys that are already there. So a second restore, to a later moment, still finds the keys it needs. The list of erased keys comes from later as well, and is applied after that. No shared row is removed while a snapshot is being taken for a backup.
- **The new lane before the switch.** When a tenant moves, its new lane is flushed before `home` names it as the owner. An old copy is deleted only once the new owner is confirmed to hold the tenant, and a lane is emptied of old copies before a tenant moves in. A tenant keeps its LSNs when it moves, in its values, positions, branches and history. The new lane first raises its own counter above them, and gives the engine the number of the commit that wrote each entry there. Otherwise a tenant that comes back would be hidden behind its own old delete.

None of this waiting happens on a commit thread, so two lanes can't block each other. If a lane has stopped, a shared delete stays closed and unfinished until it's back. When the database opens, it refuses if a lane has seen a later moment of this same `home` than the one that's there. Records that came in with a tenant, from another installation or from a restore, are marked as brought in when they arrive and don't count.

Each lane has one log and these tables beside it. The log is written and flushed first, and the tables follow. Opening after a crash brings them level again from the log.

| Keyspace | Key | Value |
|---|---|---|
| `meta` | tenant, what | Last LSN and timelines of each tenant |
| `row` | tenant, table, row key, part | LSN, checksum, version, columns |
| `unique` | tenant, index, values | LSN, row key |
| `index` | tenant, index, values, row key | LSN |
| `link` | tenant, link, target key, source key | LSN |
| `plugin` | tenant, index, bytes chosen by the index kind | LSN, bytes |
| `block` | tenant, table, time bucket, block number | Packed columns. Reserved for phases 8 and 9 |
| `past` | tenant, area, key, LSN it was replaced at | The old value, with its own LSN |
| `past_order` | tenant, newest moment that still needs it, area, key, LSN it was replaced at | Empty, or a mark that says "added" |
| `at` | tenant, LSN | Where the transaction stands in the log, and the hash of its group |
| `brought` | tenant, LSN | A transaction that came with a tenant from another lane, whole |
| `once` | tenant, caller and a fingerprint of the write key, or a transaction identity | LSN, stored answer, fingerprint of the request |

Branches, layers, moments, key lists, what a task has read, files, roles and the rest are ordinary tables of the core's own in `row`. [storage-pages.md](storage-pages.md) has them, and [format.md](format.md) has the bytes.

**Every value starts with the LSN that wrote it.** Reading at an older moment is then the same for rows, indexes, links and plugin data: if the current value is newer than that moment, look in `past`. Without it, an index entry added after a branch started would show up inside the branch.

**Every value also has a checksum** over its key and its contents, checked on every read. In the tests the checksums of the table files' blocks caught everything on their own, so this is a second fence and not the only one. It costs up to 9% of the CPU time.

**Deletes inside a branch** are written as an "absent here" value, for rows and for index entries, so they hide what the parent has.

**Imports and other staged writes** use the same idea as branches. An import writes its rows, index entries and links under a hidden number of its own, so nobody can see them. Revealing it writes one record: "this layer belongs to the tenant from LSN 300". From then on readers look in both places, treat everything in the layer as written at 300, and take whichever is newer. An edit made at 305 wins over the import, and a branch or a read at 250 still doesn't see the import at all. Afterwards the layer is folded into the tenant's own rows in the background, with replaced values going to `past` as replaced at 300. The folded values carry 300 too, whenever they were staged or folded.

- Ordinary writes always win while an import runs. The commit thread looks in the layer when someone writes to one of its tables, and notes any row, unique value or link that clashes. Staging does the reverse and compares each row with the moment the import started, so it doesn't matter who came first. Waiting layers are also compared with each other.
- The layer keeps a record of what its hooks and access rules read. That's checked again just before the reveal, and so is everything else if the schema or the rules changed while it waited. The reveal is refused while anything on the list is open, and you choose what to do about each one.
- A reveal counts as a change to every table in the layer. Transactions that read those tables and haven't committed yet read again.
- Its log records are marked as staged, and the change feed skips them. If you settle a clash, the staged record gets the right old value before the reveal. At the reveal the feed gets the whole import at LSN 300, in pieces, and a position can point between them. Those records are kept for the usual time counted from the reveal, and the log's size limit doesn't trim them before that. An import too big for the disk stops with an error.
- Folding goes through the commit thread in small batches, oldest layer first. An edit or delete made on top of a layer that isn't folded yet keeps both older values, the tenant's own and the layer's, and takes out of the layer every key it writes or removes, in the same batch: the row, its index entries, unique values and links. That goes key by key, because a unique value can belong to a different row than the one being written. Otherwise a deleted row would come back from the layer. The reviewer's model of these rules, with deletes, index entries and unique values, read every moment correctly in 1,000 random runs. Leaving any one of them out broke it. That includes links.
- Search and other slow indexes are built for the layer before it's revealed.
- A stopped import can carry on for a day. After that, or if you cancel it, its layer is deleted.
- At most four layers wait to be folded in one tenant. A fifth import waits.

Large merges, large undos and cascades over many rows are loaded the same way. A cascade is a layer of deletes. Each row is closed to edits and new links as the cascade reaches it, starting with the parent. Before it appears, the cascade is worked out again for rows that changed in the meantime: one that no longer belongs is dropped, and a new one is added. It doesn't count towards the four waiting layers, so a slow import can't hold up a delete, but at most 16 cascades wait in one tenant.

**Tenant numbers** are 8 bytes, so long names don't bloat every key. They're never used twice. The highest one given out is also kept next to the backups, and a restore starts counting above it. A branch gets a number of its own from the same range, and a record naming its parent, its starting LSN in the lane and its starting LSN in `home`.

**Row keys** are one or more columns: integers, text, UUIDs, dates, timestamps or decimals. Sensor data needs a key like (source, time), and it's a common request anyway. A column that's sealed, for a person or with the tenant's key, can't be part of a row key, because keys can't be sealed. A key whose encoded values go over 1 KB together is refused with an error. So is an indexed value that's too long, unless the index is declared on a prefix or a hash.

**Row parts** split one row over several values. Part 0 holds what people write. Other parts hold what Lotaki works out or keeps for itself, such as embeddings, stored model answers, and who wrote which value of a merging column. A change to a merging column does touch part 0 and doesn't raise the row's version, like `add`. Filling in an embedding doesn't touch part 0, so it doesn't change the row's version, get in the way of undo, or clash with people editing the row. If a transaction used the value to decide something, a change to it does count, as it does for counters.

**The two orders of the log.** The log's files are in lane order, so a copy of the database or a backup can follow the whole lane without merging thousands of tenants. `at` starts with the tenant, which makes "changes in this workspace" a short scan. A tenant that moves in brings its old transactions, and they wait in `brought` until they're as old as the log is kept.

Values inside keys are encoded so that comparing bytes gives the same order as comparing the values:

- Integers are big-endian with the sign bit flipped.
- Floats get the matching treatment, with -0 stored as 0 and NaN refused.
- Text is normalised to Unicode NFC first, so two ways of typing `é` are one key. It ends with a marker, and zero bytes inside it are escaped, so `ab` sorts before `abc` in a multi-column index.
- Nulls sort first. Two nulls don't clash in a unique index, because a row with one in any of its columns has no entry there.

Text sorts by its bytes. Language-aware sorting isn't in this phase.

Column types are bool, integer, float, exact decimal, text, bytes, UUID, date, timestamp, JSON and arrays of the simple ones. Sets, maps, lists of structures and formatted text come with merging tables in phase 10, and piece 0.8 keeps room for them. JSON and arrays can't be part of a key. An index on an array has one entry per item. Arithmetic that overflows is an error, in `add` too.

A row part holds a kind byte, the LSN, in part 0 the row's version, then for each column its ID, a flag byte and the value. One flag marks a value sealed with a key, which phase 7 uses for erasing people. A value worked out from sealed columns, such as an embedding, is sealed the same way, in the row and in the log. When it comes from several people's columns it needs all of their keys, so erasing any of them makes it unreadable. Unknown column IDs are kept as they are. A missing one reads as the value the column had when it was added. That value is fixed at the time, so changing a default later doesn't change old rows.

## What a log record holds

The test for this list is simple: a second store built from nothing but a starting copy and the log has to come out identical.

- The time, the tenant, and who did it, as a reference to an actor record. A person can then be unlinked later without rewriting other people's history.
- The person an agent acted for, and its run.
- For a change set off by another one, how many came before it.
- A fingerprint of the write key and the stored answer, so a resent write is recognised after a move or a failover. An answer from a write that touched personal columns is sealed with those people's keys. After an erasure, a resend learns that it was applied and gets no answer.
- What each key holds afterwards and what goes into `past`, with their LSNs. Without that a crash could lose where an old value belongs.
- For an insert or delete, the whole row part. For an update, the old values of the changed columns and the new row part whole, so opening after a crash doesn't have to read the tables. A part over 8 KB is the exception: there it's only the changed columns, so a small edit to a large body stays small. The first change a branch makes to a row it inherited is always whole, and so is an edit on top of an import that isn't folded yet. If a branch or the history needs the old part, it's in the record whole. The 8 KB are a guess, and piece 1.11 measures them.
- What the change writes to the other tables: index entries, unique values, links and plugin entries.
- For `add`, `max` and similar, the operation and its result.
- For an edit to a merging column, what the edit carries, also when it lost, and a record of its own for each clean-up.
- For a batch of appended rows, the rows themselves, packed. It never points at rows elsewhere, since those can be corrected or thinned out later.
- Staged imports and their reveal, and a tenant arriving from another lane.
- Kinds for schema changes, tenant changes, erasures, and changes Lotaki made by itself, such as filling in an embedding.

Nothing from a sealed column stands in the log in the open. Entries made from one are sealed with that person's key, and so are their fingerprints. Otherwise a name you can sort by would stay readable in the log after the person was erased. [What may be readable](storage-pages.md#what-may-be-readable) has a line for every kind of record, table, file and copy, and what isn't in it is sealed or left out.

Index entries are in the log for one reason: opening after a crash has to work without running a plugin's code, which may have changed since. A second store takes them from the log as well. The test makes them from the rows too, and compares the two. A plugin that keeps something it can't work out again has to keep it in a table.

The log is kept for 7 days or up to a size limit, whichever comes first, and it warns you well before it trims early for size. If a backup hasn't sent that part yet, because its storage is down, trimming still goes ahead so the database can keep running. The gap is recorded in the backup and shown in `status`, and a new full snapshot is taken as soon as the storage is back.

## The commit thread

Callers do their reading and prepare changes on their own threads, index entries included. A slow or broken index kind therefore hurts its own caller and not the lane. They hand over the transaction through a queue with a fixed length. When it's full, callers wait, and tenants take turns.

For each group the thread does this:

1. Take what's waiting, up to 1,000 transactions or 4 MB. A single bigger transaction goes alone, up to a hard limit of 64 MB. It never waits for more to arrive, since the previous flush already gave the queue time to fill.
2. Refuse any transaction prepared under a schema version that has since stopped being valid.
3. For each transaction, check its reads against recent commits and against earlier transactions in the same group. Send the ones that clash back to be retried.
4. Check versions, unique values, links and column bounds, looking at the group's own unsaved changes first and the store second.
5. Assign LSNs and add everything to one batch.
6. Write the batch with the flush setting it needs, publish the new snapshot, and answer.

A transaction is either fully in the batch or not in it, so one bad transaction never fails the others. If the thread itself panics or runs out of memory, the lane stops taking writes and reopens through the normal recovery path.

**Conflicts.** Reads are recorded as keys and index ranges. For each range the caller also keeps a count and a hash of every key and row version it saw, plus the value of any counter or stored answer it used. If you scan a lane and someone adds a card to it, you clash. Without that, two people could each see a lane with one free slot and both take it. Recent changes are kept in memory, 64 MB per lane by default. Tenants that are writing share it equally, and one that needs more can use what the others leave free, so one tenant's import can't push out another's. A transaction older than that window isn't refused. Each range it read is read again and the count and hash compared, on the caller's thread, and only the last moments are left for the commit thread. Comparing LSNs one by one would miss a row that was deleted or moved out of the range. Retries stop after 10 attempts and return a conflict. Edits to merging columns don't count towards that: those for one row wait in a line of their own, and each is prepared on its caller's thread against the result of the one before.

**Reads through a plugin index.** An index kind has to say what a search depended on. If it can't, the answer is "every row in this table", which is safe and clashes more often.

**Hot fields.** `add`, `max`, `min` and list append are sent as operations, so a thousand people adding one don't clash. They don't disturb people working on the same row either. A transaction records which columns it used, and a combining change clashes with it only if it used that column. A block that just takes a whole row and saves it with another column changed hasn't used the counter. To notice the difference, a column declared as a counter comes in a small wrapper, and the transaction records it when your code asks for the number. A column can have bounds, such as "never below 0", and the commit thread checks those against the final number. The same goes for ordinary indexes on such a column: only the commit thread knows the final number, so it works out those entries itself. For `overwrite` and `delete_anyway`, the caller's thread reads the current row first so the block cache is warm across many threads; the commit thread only reads again if an earlier transaction in the same group touched that row, so the index and the log both get the right old value without stalling the single writer on cold disk lookups. Similarly, `Store::write` compares the expected LSN on `row` and `unique`, while derived and monotonic trees (`index`, `link`, `plugin`, `past`, `past_order`) write straight into memory once the row's LSN holds. Anything more on a counter, such as a plugin index, a computed column, a kept total or another rule that reads the column, turns `add` into an ordinary change that can clash. The schema tool tells you so.

**Checks at the end.** Unique values and links are checked when the transaction ends, so you can swap two unique values or add two rows that point at each other.

**Write keys.** A write can carry a key, made by the caller, with the time inside it.

- The key is looked up before the block runs. If it's there, the block doesn't run and you get the first answer.
- It's checked again at commit, so two copies sent together can't both apply. The second waits for the first one's flush.
- It belongs to the caller who made it. The same key from someone else is a different key. The same key with a different request is refused.
- If the first write was only `soon` and the second asks for `disk`, the answer waits for a flush.
- Keys last 24 hours, or longer if you set it for an app that works offline. An older one is refused as "too old to tell", never applied a second time. Transactions made offline on merging tables carry the device's ID, the branch and a number, and don't need a key, so this limit isn't theirs. Their answers are kept as long as `merge.keep`. Age is counted from the time inside the key, for refusing and for cleaning up, so a phone with a fast clock can't slip a repeat through.
- A key more than 5 minutes in the future is refused before anything happens. Clients get the server's time when they connect and use that, so a wrong clock on a phone doesn't matter.

**Old values.** The thread keeps a list of every moment somebody may still read from: the start of each branch, and the reach of each history setting. A value written at one LSN and replaced at a later one is kept if a branch starts at or after the first and before the second. History isn't a single moment: everything replaced since its reach is kept. One old branch and a row edited a thousand times therefore keep one old value. A deleted row is the exception: its last value is kept too while a branch still holds an older one, because access rules are checked against it. It goes to `past`, with a line in `past_order`, in the same batch. Index entries and unique values get lines of their own, or they'd never be freed. `past_order` finds the changed and deleted rows since a branch started, long after the log has been trimmed. Added rows replaced nothing. While a moment is still needed they get a line there too, marked as added.

The branches prototype (piece 0.3) tested this with a model that keeps every version. Its report is in [prototypes/branches.md](prototypes/branches.md), and no one independent has reviewed it yet. These rules came out of it:

- A write compares with the newest live moment and doesn't go through a list. With 10,000 branches a list made every write about 1.5 times as slow.
- A read leaves out levels and `past` lookups that can't matter, using the last LSN of each tenant. For a chain of 16 fresh branches that took a row from 5.2 times the parent's time to 1.1.
- A new value notes where the old one went. It costs 8 bytes, and without it reading an edited row in a branch takes more than twice as long as in the parent.
- An index entry that comes from `past` looks for its row there first.
- A branch of a branch reads its grandparent at the earlier of the two starting moments.
- The current value and `past` are read from one snapshot of the store.
- No key may be the start of another key, row keys included.
- An "absent here" value goes to `past` too when it's replaced. A first write to an inherited row leaves a marker there that says "inherited until now". The log says so too, and undoing that write takes the branch's own row away, so it's inherited again. As an ordinary insert it would be undone with "absent here", and the row would vanish from the branch.
- Clean-up runs beside the commit thread, one at a time for each tenant. On the commit thread it held up a write for almost 0.2 seconds. Beside it, the longest wait was 8 ms.

Two marks weren't met. A write that has to keep an old value takes about 1.5 times as long, before the flush. That happens once per row after each new branch, and the prototype found no way around it. And when 100 branches each need their own old version of the same rows, reading 200 of them takes about 7 times as long as in the parent. A single such row takes almost 9 times as long from an older branch. Filing old values by the newest moment that needs them brings that down to about 3, but it can't be used while history is on. [storage-pages.md](storage-pages.md) therefore keeps them filed by when they were replaced. Piece 7.2 has to measure whether turning such a branch into a full copy solves that.

If your program stops waiting for an answer, the write may still go through. That's true of every database, but the docs have to mention it.

## Two ways to save

| Setting | Flush | Who sees it |
|---|---|---|
| `disk` | Before anyone sees it | Everyone, after the flush |
| `soon` | Within the time you set, 50 ms by default | Readers of this database, straight away |

`soon` still hands every batch to the operating system before it's reported, so a program crash loses nothing. A power cut can lose the last moments, and the new timeline is what tells clients that happened. Anything that saves its own position (indexers, jobs, copies, backups) only ever reads what's been flushed. A `disk` write flushes everything before it in the lane.

A database held only in memory is a separate way to open Lotaki, for tests. It isn't a setting for a single write.

## The storage engine: our own log, with tables beside it

fjall was the pick for speed. The review then found that it can lose saved data without saying so when its journal is damaged in the middle. Piece 0.4 tested four ways out, on Linux and macOS, with every byte damaged in turn, power cuts at every step and failed flushes. [prototypes/own-log.md](prototypes/own-log.md) has the numbers. An independent reviewer then found 14 problems, seven of them serious. The prototype was changed and tested again, and the same reviewer checks it next.

**The choice is a log of our own, and `lsm-tree` for the tables.** That's the crate fjall itself is built on, used directly.

| | Our log and `lsm-tree` | fjall 3.1.13 |
|---|---|---|
| Damaged files that lost something silently | 0 of 690,764, not counting 51 cases of the exception below | 0, but only with ten workarounds that depend on its private journal |
| Power cuts, failed flushes | 0 wrong in 119,873 states, and nothing lost in 2,358 runs. After one of those runs the lane didn't open, see below | 0, with the same workarounds |
| Moves a second, 64 writers | 7,200 | 6,700 |
| 200 rows from memory, 99th percentile | 14 ms | 17 ms |
| Ready after a kill, 1 million rows | 0.4 s calm, 1.5 s on a busy machine | 1.4 s calm, 15 s on a busy machine |

Speed isn't the reason. The two are level there. The speeds in the table are from before the changes that followed the review. The reasons are that recovery rests on a format we own, and that opening is quick whatever the size. An earlier version of this page also claimed less memory than fjall. That comparison wasn't fair, because fjall ran with buffers four times as large as ours, so it's gone. With buffers of the same size ours used less in every round, 37% to 83% of what fjall did, but the machine was too busy to say anything about running out of memory. The machine was busy with other work, so the numbers compare the two and promise nothing. Four marks weren't met reliably by either: a write's 99th percentile with one writer and with 64, the 99th percentile of 200 rows, and no write over 1 second when the data is larger than memory. Piece 1.6 measures them again on a calm Linux server before anything is claimed.

redb was the other way out, alone or behind our log. It reads about twice as fast. Alone it writes a quarter of what fjall does, and with `soon` it loses what was saved when the program is killed. Behind our log its checkpoints held writes up for as long as 9 seconds.

**What recovery needs.** Each of these was left out once, and a test failed. There are three exceptions: 20 and 23 were never left out, and leaving out 6 only did harm with redb behind the log.

1. `disk` flushes the log before anyone hears that it's saved. `soon` hands it to the operating system first.
2. Each group in the log says up to where the log had been flushed. If a readable group says so about a part that can't be read, the lane refuses to open and says which part. There are three more proofs: the list of log files says where the next file starts, each table says how far it's durable, and `reached` says how far the log was flushed. The log has to go at least as far as all of them. Only an unreadable end behind all four is an unfinished write and is dropped.
3. After a flush the next group starts in a new 4 KB block, so one bad block can't take a group together with the proof that it was flushed.
4. When a lane goes quiet, it writes a mark into a block of its own and flushes it, so the last real write has something after it too. It does the same right after opening, if it carried anything over. Otherwise the last write before a crash could go bad months later without a word.
5. Each group carries the hash of the one before it, and the tables carry the hash they belong to. Files from another history are noticed that way.
6. `at` names the hash of the group it points to, and a reader gets a log file's contents only after the end of that file fits the next one.
7. The log is flushed before a table is. A log file is deleted only once every table is durable past it.
8. A table's point in the log moves when its file is on the disk, and not when its memory is full.
9. At open, the folders are flushed, and an end that isn't proven is copied into a new file. Nothing is ever added behind an end that may be unfinished.
10. After a failed flush or write the lane stops. Reads go on. It has to be opened again, and it never tries the same file twice.
11. The list of log files is replaced as a whole, and never written in place.
12. Before the engine opens its files we check two things it doesn't: the checksum of the list of tables, and the end of each table file. The second one keeps a damaged table from ending the whole process.
13. A panic in one of the engine's threads stops that lane and no other.
14. The caller's old value and LSN are compared with what's there. If they don't fit, the transaction is refused.
15. Every running read holds on to the files and the memory it started with. A flush keeps, for each key, the newest version and what each running read sees. A merge keeps only the newest, because the reads still have the old files. The files a merge replaces go when the last read that holds them ends, or at the next opening.
16. The last LSN of a tenant, which reads use as a shortcut, is raised before a write becomes visible.
17. The note about where an old value went, and the hint from an index entry to its row, are checked before they're believed.
18. Every group's checksum starts from a random number in the head of its file. Otherwise somebody could store a value that looks like a group and claims a flush that never happened, and a power cut in the wrong place would lock the lane.
19. A write is answered as soon as it's flushed and visible. If the next file or a checkpoint fails after that, the lane stops, and the answer was still "saved". A failed flush has an error of its own, which says that the write may be there after opening.
20. Dropping a range takes effect at once for new reads. Running reads keep their rows, because they hold the files. The record is flushed first, then the tree, and only then do the files go. So the log always knows about it, and nothing from before the drop has to be repeated on rows that are gone.
21. An opening that fails waits for the engine's threads to end before it says so. Otherwise they keep the folder, or run beside the next opening.
22. One program opens a lane once at a time, and a file lock checks that. A view that's still in use counts as open.
23. A group's place and checksum are final only once it's flushed. An opening that copies an unproven end into a new file gives those groups new checksums, so nobody outside is told about a group that isn't flushed.
24. A lane is made in a folder of its own and gets its name last. An opening never deletes tables, apart from files the engine's own list doesn't name. If something is missing in a finished lane, it refuses. Only one of the two lists of log files may be missing.
25. An opening flushes `reached` as it finds it before it writes to it. After a kill the newer half may never have reached the disk.
26. A skipped number is above everything before it and below 2 to the 48th, and an arriving tenant can't raise the counter above 2 to the 47th.
27. The log has to reach back to the point of every tree, and a tree without a point counts as 0. Otherwise the lane refuses.
28. A restored tenant stays closed until its entries are made again from the rows, and a mark in the tables says so. Each restore gives its marks a number of their own, and only the record with that number takes them away, once every tree is durable past the tenant's last transaction. An interruption can't lose that, and neither can an older restore that's still in the log.

Rules 2, 4, 15 and 18 to 23 were changed or added after the review of 30 December, and so was `reached`. Leaving out 2, 4, 15, 18, 19, 21 or 22 makes a test of the prototype fail. Rules 24 to 26 came from the second review, and 27 and 28 from the third. The number in 28 is from the fourth. The prototype has 27. **The prototype doesn't have these four:** 23, where its reader hands out groups that aren't flushed, 24, 25 and 26. In the review a lane without its small files deleted its own tables, and a power cut soon after a kill made a healthy lane refuse. Piece 1.3 builds all four with the review's tests.

**One problem is in the engine itself.** If a flush fails after the engine has renamed its `current` file, of that file or of its folder, it goes on with the old version number. A merge that's already running can then write over the very file `current` names. If the program ends at that moment, the lane refuses to open and needs its backup or a repair. It's never silent, and it happened in one of 1,308 runs. The log can't rebuild the table, though, because it only has what's newer. So we carry a small change to `lsm-tree`: after a failed change to its list of files, the tree takes no other one and never uses that number again. The change is 14 lines ([own-log-lsm-tree.patch](prototypes/own-log-lsm-tree.patch)). With the order of events forced, 2,490 of 23,278 power cuts left a table that doesn't open without it, and none of 12,250 with it. In runs where every flush fails once, 29 of 102,460 met the cause without it, and none of 102,669 with it. The damaged files, power cuts with threads and during recovery, full disks and speed haven't been run on the changed engine. Piece 1.6 does that before anything rests on it.

On macOS an ordinary `fsync` doesn't reach the disk. Rust's own `sync_all` and `sync_data` do, so nothing calls the C function.

**Old versions live in two places.**

- **For reads that are running,** which last minutes, the engine keeps them. Filing them in a table of our own cut writes to less than half while an old moment was held. The first version kept old values by number, and many short reads that overlap then left no moment to let anything go: in the review's test the same 500 rows grew from 0.4 to 26 MB. Now each read holds its files (rule 15). Those rows stay at 1.5 MB, and a move takes 25% less processor time when reads overlap.

  | Reads that overlap all the time | Before | Now | What those reads need by themselves |
  |---|---|---|---|
  | None | 26.5 MB | 20.0 MB | 0 |
  | 3 | 176 MB, and growing | 40.0 MB | 16.8 MB |
  | 10 | 193 MB, and growing | 91.2 MB | 55.9 MB |

  That's a table of 8.8 MB, rewritten completely between one read and the next. The limit is three times the size without reads, plus what all running reads need. The mark first said "what the oldest read needs", and with 10 reads nothing can meet that, because ten moments of a table that's rewritten in between need most of that room by themselves. A read that never ends still holds its files, so the time limit stays. Without any reads, the busy machine didn't settle whether holding files makes writing slower: single series gave between 0.68 and 1.06 of the speed before, with the same processor time and a quarter less written. Piece 1.6 has to settle it on a calm machine.
- **For branches and history,** which last months, only what somebody needs goes to `past`, as described above. The writer has to read the old value for that, once for each row after a new branch.

The two haven't been tested together, nor has a branch on data larger than memory. Pieces 1.18 and 7.2 have to do that on the calm Linux machine with data three times memory, a year of history and 1,000 branches beside 64 writers, and to show what it costs before higher layers rely on it.

**What we depend on that isn't documented.** The format of the engine's `current` file, its list of tables and the end of a table file, how a merge drops old versions, that a merge asks for its filter right after picking its tables, and that a file stays while something still holds it. If a format changes, every lane refuses to open, so it can't go wrong silently. The version is pinned, and a new one goes through the model test and the test for the last point before it's used. Without the last one, a read at an older moment was wrong in the test made for it, and random tests didn't notice.

**Memory.** The tests had five tables with up to 16 MB waiting in memory for each. There are more tables here, and many lanes, so all of them share one budget and the fullest one is written out first. Piece 1.6 builds and measures that.

**What stays uncertain.** Anything written since the last recorded flush looks like an unfinished write if its place on the disk is damaged, and it's treated as one. Usually that's only the last write before a crash. With many `soon` writes and one `disk` write behind them, it can be that whole run. If the end of the newest log file is gone altogether, `reached` tells. After a power cut that also damaged the end, it can miss the `disk` writes of the last second. If the end of the log and the newer half of `reached` are both damaged, it can be up to a second further back. It takes a crash and a damaged block in the same small stretch of the file. Closing it completely would mean a second flush for every write. The docs say so. Real power cuts and Linux on real hardware haven't been tried yet, and that's part of 1.4.

Reporting the two problems to the authors of fjall and `lsm-tree` is worth doing, and that's your call since it's public.

## Limits that belong here

- A row over 4 MB is refused. Large content belongs in a file column.
- A transaction ends after a time limit, 30 seconds to begin with.
- Snapshots held by an application last 5 minutes at most. Backups, index builds and moves can hold one longer, and `status` shows what that costs in disk space.
- Some disk space is held back, so that a lane which stopped on a full disk can be opened again and you can still delete things. In the tests it couldn't be opened without any space.
- Deleting a row others link to is refused, or cascades if the schema says so and it fits in one transaction. Larger cascades come in phase 4.

## Room for plugins

The plugin host comes in phase 3, but these have to be here from the start, because they sit in the middle of a write:

- A list of before-commit hooks, run on the caller's thread as the last thing before the transaction is queued. Reads made by a hook count in the conflict check, and hooks run again on a retry. A hook can ask for a full read that ignores access rules, which it needs for checks like "only one of these per customer". The core never passes what it saw back to the caller.
- An index kind trait for indexes updated in the transaction. It turns a row change into entries to add and remove, on the caller's thread. The ordinary and unique indexes are written against it too.

Every table, index and hook has an owner name, which is `core` or a plugin, and the owner is saved in the schema. That's what later lets the database notice a missing plugin.

## Sketches before the format is settled

Time series, locations, shared documents, files and fast totals are all in 1.0 and come much later. Piece 0.5 writes a page for each, and one each for `home`, keys, staged imports, branches, sealed and erased values, the record of what an agent saw, and agent runs, whose contents can need the keys of many people. It also tests the key files with 3 million keys, since every run gets one. Piece 0.8 can't start without them. Each page shows the key, the value, the log record, a read inside a branch, an undo and an erasure.

This is where the five kinds of data stand:

| Data | Starting point |
|---|---|
| Time series | New readings are ordinary rows with the key (source, time). Later they're packed into blocks, by time bucket first and then source, so dropping old data removes whole blocks. Each reading keeps its LSN inside the block until no branch, snapshot or history needs it. A correction is an ordinary row that wins over the block until the next packing |
| Fast totals | Column blocks built from the flushed log, read together with recent rows. The same block format as time series |
| Shared documents | Each edit is a small row of its own, so people typing together never clash. The readable version is folded from them |
| Tables that merge | The result sits in part 0 like any other value. The time and author of each value sit in a row part of their own. Every added or removed item is a small entry of its own, so a million removed ones don't make the row big. [merging.md](merging.md) lists what an edit carries. The page has to show a late edit, a clean-up and a branch as well |
| Roles, shares and the access log | Roles and shares are rows, in the tenant or in `home`. What was read is packed into blocks of its own next to the lane, so it doesn't take turns with commits. The page has to show what `wait` flushes, a share for each tenant, a full log, one chain for each tenant with sealed blocks, a starting point that moves up, and where the newest hash is kept. For roles it shows which entry rests on which, and the life of what they name |
| Files | The row holds a hash and a unique object name. A personal file has a key of its own, sealed once for each owner. A file is kept while any row, old version, branch, log record or backup still needs it |
| Locations | A geometry value and an ordinary index kind. Nothing new in the format |

## Testing

| What could go wrong | How it's tested |
|---|---|
| Wrong logic: conflicts, unique values, links, tenants | Random operations against an in-memory store, compared with a simple model. The commit loop can be stepped by hand, so a failure replays from its seed |
| Wrong results at an older moment | The model keeps every version. Random reads at random LSNs, on rows, every index and a test plugin index, are compared |
| The log is missing something | A second store is built from a copy and the log, and what they contain is compared. Indexes are rebuilt and compared too. Packed blocks may be cut differently, so it's their rows that count |
| Two stores behaving differently | The same random operations in memory and on the disk, compared |
| Failed flush, full disk, torn write | Every write and flush made to fail in turn, on Linux, and a small file system that's really full |
| Process killed | A child process writes and is killed at random, thousands of times, with both save settings |
| Power cut | Linux only, with a filesystem or block device that throws away unflushed writes. Clients, an indexer and a copy hold positions across the cut, some reads hold an old moment, and each run writes on in what was left |
| Damaged files | The end of the newest file is cut off or zeroed at every length. Every byte of a small log and of the table files is changed in turn, after a clean close, after a crash and while the database is open. Lotaki has to work fully or report an error, and never quietly drop saved writes or return a wrong value. The one exception is what was written since the last recorded flush |
| A check that does nothing | Each rule of recovery is left out once, and a test has to notice |
| Healthy files refused | Unfinished writes of many sizes, with pages reaching the disk in any order. Every one of those databases has to open |
| Order between `home` and the lanes | Power cuts between every pair of flushes: new keys, branches, moves, shared deletes, reveals |
| Encoding | Property tests that byte order matches value order, plus fuzzing of the decoders |

Killing a process doesn't imitate a power cut, because the operating system still holds the data and writes it out. The power cut row is the one that proves the flush works, so it isn't optional. The rig for all of these is piece 1.4, early in the phase, and nothing that stores data is merged before it has passed.

## Order of work

[building.md](building.md) has the pieces, what each one needs and how closely you review it.

## Targets

These are goals for the task board on an ordinary Linux server with an SSD, with 1,000 workspaces and 1 million cards. They're guesses until the end of the phase, and they're frozen before Lotaki is first measured.

| Operation | Goal, 99th percentile |
|---|---|
| Load a board of 200 cards | under 5 ms |
| Move a card, one user | under twice the disk's own flush time |
| Move cards, 64 users at once | under 25 ms |
| Open the database after a crash | under 5 seconds |

An LSN on every index entry, a checksum on every value and changed columns in the log all cost something in space and speed. The first measurements have to show how much.

## Left out of this phase

DQL, DTL, the async API, the server, public branches, more than one lane for tenants, live queries, search, vectors, changing the schema of an existing database, backups, general checks on rows, expression indexes and the public plugin interface.

Until the format is frozen in phase 13, a new version may refuse to open an older file. Don't keep anything in it that you can't recreate.

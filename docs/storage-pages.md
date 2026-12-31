# Storage pages

Status: draft 5, 30 December 2026. This is piece 0.5. Nothing here is built. It was reviewed four times together with the file format. Every round found one more place where the name of an erased person stayed readable, so this draft turns the rule around: [one list](#what-may-be-readable) says what may be readable, and everything else is sealed or left out. The fifth and last round found six problems in that, and a second plan review found four more (concurrent edits during an erasure, restoring one tenant's keys in another installation, distinct quota rows in `used`, and neighbours in `seen_range` and `relied`). [Round 6](reviews/storage-review.round6.md) checked the answers and found ten more problems. Two of them are answered in [format.md](format.md). **The other eight are open.** They're about erasing people and tenants, moving a tenant while somebody is erased, and restoring one twice. Piece 0.12 works them out, and nothing about keys or erasing is built from this page before that's clean. The key files were tested, see the end.

Everything Lotaki stores is on this page, including what's built years later, because the file format has to have room for it from the start. For each thing you see its key, its value, what the log says about it, how a branch reads it, how it's undone and what erasing a person does to it. [storage-core-plan.md](storage-core-plan.md) explains the rules behind it. Piece 0.8 turns this page into bytes.

## What all pages share

**Numbers.** Each kind has a range of its own, is given out once and never used again:

| Number | Size | Given out by |
|---|---|---|
| Tenant, branch, layer | 8 bytes, one range for all three | `home` |
| Table, index, hook, column kind, index kind, permission, role in the schema | 4 bytes each | The schema, in `home` |
| Column | 2 bytes, inside its table | The schema |
| Plugin | 2 bytes. 0 is `core` | `home` |
| Lane | 4 bytes | `home` |

Tenants 0 to 15 are reserved. 1 is `home` itself. 2 is the installation, for accounts and anything else that exists before a tenant does.

**Two groups of numbers.** What your code declares gets its numbers from `home` and is the same in every tenant. What a customer adds while running gets numbers from the upper half of the range, in their tenant only. So two customers can both have table number 2,147,483,700, and the tenant in front of the key keeps them apart.

**A value** starts with a byte for its kind, the LSN that wrote it and a checksum over its key and contents. If an older value of the same key was saved in `past`, the LSN it was saved under is there as well, 8 bytes. The speed prototype measured the LSN with an unseeded xxh3 checksum of 8 bytes at up to 9% on reads and 3% on writes. crc32c cost up to 63% on lists, so it isn't used. The report is in [prototypes/storage-speed.md](prototypes/storage-speed.md), not reviewed yet.

**A row part** is a list of columns, each with its number, a flag byte and its bytes. The flags:

| Flag | Meaning |
|---|---|
| 0 | A plain value |
| 1 | Empty |
| 2 | Sealed with one key |
| 3 | Sealed with a list of keys |
| 4 | Erased |
| 5 | Stored elsewhere: the bytes are in the row's own entries, or in a file |
| 6 to 15 | Reserved. A reader that doesn't know a flag reports an error when somebody asks for that column, and keeps the bytes when it writes the row again |

**A life.** Rows that others refer to by key and that decide something (people, teams, sites, projects) carry a random 8-byte number from when they were made. A role names the key and the life. It can't be the LSN of the insert, because after a restore the counter can give the same LSN to something else.

**Entries of a row.** Some columns are made of many small things: the edits of a document, the items of a list. They sit behind the row under its own key, so the whole row is one stretch:

`row: tenant, table, row key, part, column, entry` and an ordinary row has parts and no column or entry. Parts from 128 on have entries, the ones below have a value. That way no row is the start of another key.

**Which trees there are.** [storage-core-plan.md](storage-core-plan.md) has the list: `meta`, `row`, `unique`, `index`, `link`, `plugin`, `block`, `past`, `past_order`, `at`, `brought` and `once`. Every other name on this page, such as `branch`, `moment`, `layer`, `seen` or `file`, is an ordinary table in `row` that belongs to the core. What's written below as a name, a colon and a list is then the key of a row in it.

**A tenant that moves** keeps its LSNs. Its old transactions wait in `brought` until they're as old as the log is kept, and its list of timelines in `meta` says which stretch it spent in which lane.

**Areas for old values.** `past` takes anything from any keyspace, with the area in its key. One rule covers rows, entries, index entries, links, unique values, plugin data and blocks.

## What may be readable

**Whatever holds data has a line below that says what may stand there in the open. Anything the line doesn't name is sealed or left out.** That covers every tree, every table of the core's own, every kind of record in the log, every file and every copy. A new one can't be built before it has its line. [spec/check_readable.py](spec/check_readable.py) collects the names of trees, tables, records and a lane's files from this page and from [format.md](format.md), keeps a list of the other files and copies by hand, and fails if one of them has no line here. It can't see whether a line is right, or notice a new column in a table that has its line. Piece 7.8 does that part: it writes a marked word into every sealed column, produces every record, file and copy there is, erases the person and searches all of it for the word.

**A sealed column** is one you marked as personal, or one you had sealed for another reason, like a salary. The first is sealed with the key of the person it belongs to, the second with the tenant's key. Everything below holds for both.

**In the open wherever they stand:** numbers, LSNs, positions, times, lengths, counts, flags, kinds and states. Random IDs and the IDs of keys. Row keys, since a sealed column can't be part of one. Values of columns that aren't sealed. The names your team gives to things: tenants, roles, plugins, agents and branches, and the schema itself. The docs say that such a name shouldn't be a person's.

**Sealed wherever they stand:** values of sealed columns and whatever is worked out from them, with the keys of all the people they belong to, and the tenant's key if one of the columns is nobody's. Text that somebody wrote into Lotaki's own tables, like why a branch exists, with the key of whoever wrote it, or with the tenant's key if Lotaki has none for them. Answers of a model, with the run's key and the keys of the people it has read about. A value that's copied from one place to another keeps its flag and the IDs of its keys.

**A fingerprint** ([how it's made](format.md#records-in-the-log)) stands where a sealed value has to be found again or compared. Whoever holds the tenant's key can still test a guess against it, so it stands in the open only where a line says so.

**Worked-out entries** are what `unique`, `index`, `link`, `plugin` and `block` under an index number hold, and what `past` and `past_order` hold for these. You can't sort by a name or search in a text without having it readable, so this is the one place where sealed values stand in the open. They stand in the table files of their own lane and nowhere else. No backup and no export has them, and a tenant that moves takes its entries along sealed.

| Tree | In the open | Sealed or left out |
|---|---|---|
| `meta` | LSNs and timelines | |
| `row` | What's in the open everywhere. For the core's own tables, the next list | Sealed columns |
| `unique` | A worked-out entry. A sealed column that's only looked up exactly stands there as a fingerprint | |
| `index` | A worked-out entry | |
| `link` | A worked-out entry. It only has row keys | |
| `plugin` | A worked-out entry, and the index kind's own bytes | |
| `block` | Under a table's number: as in the rows. Under an index number: a worked-out entry | Under a table's number, a sealed column is sealed as a whole if all readings have one source, and value by value if several share the block. Its lowest and highest value stand inside the seal, and in a shared block it has none |
| `past` | For a row as in `row`, for anything else a worked-out entry | |
| `past_order` | Moments and LSNs, and the old key as in `past` | |
| `at` | LSNs, a place in the log, a hash | |
| `brought` | As in the log | As in the log |
| `once` | The caller's row key, a fingerprint of the write key and one of the request, or a transaction's ID | The stored answer, with the keys of the people it's about |

| Table | In the open | Sealed or left out |
|---|---|---|
| `tenant` | Names, lane, state, settings | |
| `number_range` | Numbers | |
| `schema_version` | The schema and who made it | |
| `plugin` | Name and versions | |
| `global_role` | As `role` | As `role` |
| `global_entry` | As `entry` | As `entry` |
| `branch_need` | Numbers | |
| `confirm` | Numbers | |
| `erasing` | IDs of keys, numbers | |
| `clock` | The time, and who confirmed it | |
| shared tables | As in your own tables | Sealed columns |
| `key_list` | IDs of keys | |
| `branch` | Name, numbers, who, end | Why it exists |
| `moment` | An LSN and a count | |
| `layer` | Kind, state, numbers | |
| `clash` | Tree, a fingerprint of the key, which side was chosen | The key itself, if a sealed column goes into it. Both versions keep the flags they had |
| `relied` | As `seen_range` | As `seen_range` |
| `seen` | Row key, LSN, numbers of columns, step | |
| `seen_range` | Which index, LSN, count, a fingerprint of what was found. Bounds only for an index without a sealed column | For an index with one, no bounds are kept at all, see [below](#what-a-task-has-read) |
| `run` | Agent, version, IDs, state, budget, times | What it was asked |
| `run_step` | Tokens, cost, times | What was sent and answered |
| `run_call` | IDs and the time | Tool, row, how it ended |
| `approval` | A fingerprint of what's agreed to, who, when, used or not | The text |
| `session` | IDs, numbers of columns, seen outside text or not | The summary |
| `memory` | Row keys, key list | The text |
| `device` | IDs, a number, a link to its owner | |
| `file` | A random object name, size, counts, times. The content's hash if it isn't personal | A personal file's name, its hash as a fingerprint, its file key |
| `role` | Name, who made it | |
| `role_part` | Numbers and IDs | |
| `entry` | Who and what as row keys and numbers, times | The condition, if it names a value of a sealed column |
| `opened` | Row key, number of the column, who, when | |
| `limit` | Whom, what, end, which plugin | The reason |
| `same_human` | Row keys of the accounts, the kind of proof | The login names |
| `used` | Row key or fingerprint of the human, day, counts, fingerprints of counted row keys | |
| `to_decide` | Row keys, numbers of columns, what was chosen | The values of both days keep the flags they had |
| `access_use` | Row key of the human, day, counts | |
| the actor record | Its row key and kind | Name and login, which are personal |

| Record in the log | In the open | Sealed or left out |
|---|---|---|
| 1 | Times, numbers, row keys of the actors, the task's ID | |
| 2, 3, 4, 23 | As in `row` | Sealed columns, the old values too |
| 5 | The operation | What was given and the result, in a sealed column |
| 6, 7, 8 | Identities, places, times | The contents, by a flag as in a column |
| 9 | As in `once` | As in `once` |
| 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 24, 25, 27, 28, 29 | Numbers, IDs and times | |
| 21 | IDs of the keys, row keys | |
| 22 | A tenant, a tree, numbers of tables or indexes, LSNs and times | It has no room for anything else |
| 26 | Lines of `meta`, `row` and `brought`, and entries that no sealed column goes into. The IDs of the keys | Every other entry, its fingerprints and its lines for `past` and `past_order` included |
| 128 to 255 | What's in the open everywhere | Anything else |

| File or copy | In the open | Sealed or left out |
|---|---|---|
| Table files | As the trees | |
| Log files | As the records | |
| `lane.a`, `lane.b`, `reached`, `spare` | Numbers and hashes | |
| Key files and their backup | Numbers, times | Every key |
| Files a plugin keeps for its index | A worked-out entry | |
| Content of stored files, on the disk, in object storage and in backups | A file whose column isn't sealed | Any other, with a key of its own |
| The numbers and the list of erased keys next to the backups | Numbers and IDs of keys | |
| The offline copy on a device | What its user may read. A device is out of our reach until it comes back, and the receipt says how many haven't | |
| Files of the access log | Tenant, number, hash of the entry before, and the list from row keys to blocks | The rest of each entry, with the tenant's log key, and sealed values in it with their own key first |
| Temporary files of a sort or a large result | Nothing | Everything, with a key that's only in memory. What's left of them is deleted when the database opens |
| Backup | `meta`, `row`, `at`, `brought`, `once`, `block` under a table's number, `past` and `past_order` for these, and the log, each as above | Every worked-out entry is left out |
| The copy of roles next to the backups | As the tables it's made of | As the tables it's made of |
| A tenant on its way to another lane | As in a backup, and its entries as sealed lines of record 26 | |
| A second store | It's a lane. All of the above holds for it, and an erasure [waits for it](#sealed-values) | |
| Errors, `status`, metrics, crash reports | Numbers, row keys, names of tables and columns | A value never appears, sealed or not |
| An export you asked for | Everything you asked for. The receipt of an erasure says that Lotaki doesn't know where your exports are | |

**What this list can't cover** is what the machine keeps by itself: memory that's written to a swap file, a memory dump after a crash, snapshots of the file system, and remains of deleted files on the disk. Encrypting the disk covers those, and it covers the worked-out entries as well if somebody takes the disk.

## Home

`home` is a lane whose tenant number is 1. Everything in it is an ordinary table, so history, backup and tests are the same as elsewhere.

| Table | Key | Holds |
|---|---|---|
| `tenant` | number | Name, lasting name, lane, state (open, moving, waiting for a decision after a restore, closed, deleted), settings |
| `number_range` | kind | The next free number. Also written next to the backups |
| `schema_version` | version | The whole checked schema, the plugins with their versions, who made it, and which steps every lane has confirmed |
| `plugin` | number | Name, version, data version |
| `global_role`, `global_entry` | see roles | Roles that count in many tenants |
| `branch_need` | branch | Which older moment of `home` it still reads |
| `confirm` | what, lane | The lane has seen this change. For taking access away and for deleting shared rows |
| `erasing` | key ID | Tenant and step, until the key is gone and on the list next to the backups |
| `clock` | 1 | The last confirmed time and who confirmed it |
| shared tables | their own | Rows every tenant reads |

*Log:* like any lane. *Branches:* a tenant's branch reads shared rows at the moment it started. *Undo:* only for shared tables. *Erasing:* shared rows can have personal columns, sealed like any other.

## Keys

Keys sit in files of their own, and never in a lane, a log or an ordinary backup.

- A **file** holds up to 1,000 keys and exists twice, as `a` and `b`. Its head has the file number, a generation that goes up with every change, the number of the root key, and a file key sealed with the root key. The body is sealed with the file key, which is new each time the file is written.
- An **entry** has a random 16-byte ID whose first 4 bytes are the file number, 8 bytes for the tenant it belongs to (`0` for an unbound run key in a batch, `1` for `home`, `2` for the installation), 1 byte for the kind of key, 32 bytes of key and an end time. So finding a key takes no index, and a key backup knows which keys belong to one tenant.
- **Restoring one tenant in another installation** keeps its 16-byte key IDs unchanged, because every sealed column covers its key IDs. Where the first 4 bytes name a file number the target installation already uses, the brought keys sit in a companion file `<number>.<part>` (also as `a` and `b`, sealed with the target's root key and with the tenant's new number in each entry), which lookup checks beside `<number>`. The list of erased keys next to the backups pairs each key ID with its tenant's lasting ID, with no person names, so a restore brings that tenant's erased IDs along too.
- **People's keys** fill one file after another. **Run keys** are made in batches, with one batch in one file, so when they've all expired the files are deleted whole; a run's row also names its key ID. The secrets of plugins and tools have files of their own, and `meta` names the IDs of a tenant's own sealing, fingerprint, log and monthly question keys.
- **Changing a file** writes `a` anew, flushes, renames and flushes the folder, then does the same with `b`. The change counts once both are done. After a stop, the copy with the higher generation wins and the other is written again before the database opens to anyone.
- **Changing the root key** writes every file again, four at a time. More at once made readers wait. Files of 1,000 keys are a middle way: with 250 the change took 126 seconds and with 4,000 a stolen file would hold more. Destroying a key takes about the same in all three.

What's in a lane about a key is only its ID.

## Sealed values

| Flag | Layout |
|---|---|
| 2 | Key ID (16), nonce (12), sealed bytes, tag (16) |
| 3 | Number of a **key list** (8), nonce, sealed bytes, tag |

- A key list is a row `key_list: tenant, number` with the sorted IDs. The key for the value is worked out from all of them together, so if one is gone, nobody can open it. An agent's run that has read about 90 people names one list in each step, and doesn't repeat 90 IDs.
- The seal covers the format byte and the key IDs, and not the place the value is stored in. A hook can therefore copy a sealed value into its own `carried` column, and a merge can move it. That a value sits in the right place is what the checksum over the key is for.
- **Looking up a sealed value** uses a fingerprint, made with a key that belongs to the tenant. Unique values and exact lookups store the fingerprint. Erasing removes it.
- **A column that's nobody's can be sealed too,** with a key that belongs to the tenant. The layout is the one of flag 2. The rules for personal columns hold for it as well: it can't be part of a row key, and its index entries are readable in the lane's own table files and sealed in the log. The tenant's key goes when the tenant is deleted, after record 22 for all its trees is flushed.

*Log:* the same sealed bytes. *Branch:* the same bytes, and a key destroyed today is gone in every branch. *Undo:* puts back sealed bytes, which read as "erased" if the key is gone. *Erasing* goes like this:

1. **`home` records the key in `erasing`, and every lane confirms that it refuses new values with this key** (a stopped lane confirms before it opens again). From here on the person's values count as empty for every new index entry. If an ordinary write touches a row that still has worked-out entries with a value of theirs before step 2 has reached that row, the transaction first rewrites that row's entries across the tenant, its branches, waiting layers, `past` and `past_order` without the name (carrying each entry's original LSN and note, as in step 2), and then applies the write, putting only scrubbed entries into `past` where an older moment needs them. That way the row never drops out of an older branch or `as of` read, and never shows up twice in a branch.
2. **Fingerprints and worked-out entries with a value of theirs are deleted or rewritten,** row by row, in every branch, in waiting layers, and in `past` and `past_order`. That includes entries that hide something. An entry over several columns is written again without the name, keeping the LSN and note of the row version it came from (and its `replaced_at` LSN in `past`), and so is each one that hides it in a branch or a layer, all in one transaction for a row. Otherwise the row would vanish from older branches or show up twice there. When a lane finds none with the name any more, its commit thread writes record 21 and switches over in the same turn: **from then on it writes no line sealed with this key at all.** Deleting the person's row only deletes the row, because no entry of it is left, in the parent of a branch neither.
3. **Every tree is made durable past the last line with this key,** in the lane and in each second store that belongs to it. After that nobody needs a sealed line about this person again.
4. **The key goes,** its ID is added to the list of erased keys next to the backups (with the tenant's lasting ID), and the row in `erasing` is removed. From this moment on rows, history, log, files and backups are unreadable.
5. **The table files with worked-out entries are merged down to the last level,** so that nothing older than the deletions is left in them. A delete in a tree like this only covers the old entry, and the old file still has it. That goes for `unique`, `index`, `link`, `plugin`, `block`, `past` and `past_order`, and for the files a plugin keeps. A key that's deleted names the person as well, so the deletes themselves have to be gone too. Many erasures share one such pass. It has to be done within 7 days, unless you set another time, and the receipt names the day. Piece 7.8 measures what it costs.

- **A lane that a tenant has left** still has its old entries in files, and record 22 doesn't remove all of those. So a move out starts the same pass there and in its second stores, with the same 7 days, whether anybody is erased or not. If a person is erased before it's done, the receipt names that lane and its day too. A lane that was only made to restore one tenant is deleted as a whole once the tenant has moved out.
- **A second store that's too far behind** doesn't hold this up for ever. After a time you set it's struck off, and it can only come back with a new starting copy. The receipt names it until somebody confirms that its files are gone.
- **A column that's sealed later** is sealed by a change that Lotaki makes itself, in every place that can have its values: rows, `past`, branches, waiting layers, packed blocks with their lowest and highest values, copies in `clash` and `to_decide`, stored answers in `once`, and old transactions in `brought`. A stored file is written again with a key of its own, and the old one is deleted unless another row that isn't sealed needs it. Bounds in `seen_range` and `relied` are taken out, and those ranges count as changed. The record of the change has the old value sealed too. Then `row`, `past`, `block`, `brought` and `once` are merged down like above.
- **Log files and backups from before that change** still have the values in the open. A tenant that moves afterwards takes old transactions along, and the move seals such values in them before they're written, so no new file gets any. The receipt of an erasure counts from the end of the change, and names the day the last file from before it is gone.

## Branches

| | Key | Value |
|---|---|---|
| The branch | `branch: tenant, branch number` in the parent's lane | Parent, starting LSN in the lane and in `home`, who, why (sealed), end, what it's for |
| A moment that's still needed | `moment: tenant, LSN` | How many branches start there, and the reach of a history setting. Imports, moves and backups note theirs here too |
| A row in a branch | `row: branch number, …` | As in a tenant, or "absent here" |
| An old value | `past: tenant, area, key, LSN it was replaced at` | The value with its own LSN |
| What to free | `past_order: tenant, newest moment that needs it, area, key, LSN it was replaced at` | Empty, or the mark "added" |

- **Old values are filed by when they were replaced.** Filing them by the moment that needs them would be faster when 100 branches each hold their own old version (3 times the parent's time and not 9). It can't be used while history is on, and two ways of filing would double the rules. A branch that gets slow this way can be turned into a full copy.
- **Rows added since a branch started** replaced nothing. They get a line in `past_order` too, with a mark that says "added". It's written only while a moment is needed, and freed like the others. With it, "what has changed in the parent since?" is one short scan, however long ago that was. Piece 7.2 measures what the extra line costs.
- **A new value notes where the old one went,** 8 bytes. A reader checks that before it believes it. If there's no note, it looks in `past`.

*Log:* a record for starting, ending and merging a branch, and each change in it under the branch's number. *Undo* in a branch is the same as in a tenant, except for the first change to a row that was only inherited. Undoing that takes the branch's own row away, and the parent's shows again. *Erasing* works through the key, and readable index entries are removed in every branch.

## Imports and other layers

| | Key | Value |
|---|---|---|
| The layer | `layer: tenant, layer number` | Kind (import, merge, undo, cascade), starting LSN, state, LSN it was revealed at. What's still in the layer is what's left to fold |
| Its rows, entries, links | As in a tenant, under the layer's number | As in a tenant |
| What clashes | `clash: tenant, layer, area, fingerprint of the key` | The key (sealed if a sealed column goes into it), both versions with the flags and key IDs they had, and what you chose |
| What its hooks and rules read | `relied: tenant, layer, number` | As in `seen_range` below |

States go one way: filling, ready, revealed, folded, or cancelled. Revealing is one record in the lane. From then on a read looks in the tenant and in each revealed layer that isn't folded, and takes the newest at its moment.

*Log:* staged records carry the layer's number, and one record reveals them. *Branch:* one that started before the reveal doesn't see it. *Undo:* a layer of deletes and old values. *Erasing:* waiting layers are cleaned like the tenant.

## What a task has read

Agents that Lotaki runs, and branches opened with `track_reads`, need to know later whether something they saw has changed.

| | Key | Value |
|---|---|---|
| A row | `seen: tenant, run or branch, table, row key` | Its LSN, which columns, in which step |
| A list | `seen_range: tenant, run or branch, table, index, number` | Where it began and ended, the LSN it was read at, count, fingerprint of what was found, the shape of the question without its values |

**Where a list began and ended** is kept in one of two ways:

- *An index without a sealed column:* the bounds as they were asked for.
- *An index with one:* never the bounds, not even sealed. Somebody can ask for names from "Bauer" to "Berg" when nobody is called that, and then there's no person whose key could seal it. What's kept is the row just before the range and the one just after it in the raw index at that moment (hidden rows included, with no values stored), each as a row key and the LSN of the version that stood there, or "the beginning" and "the end". In an index over an array a row stands in several places, so the number of the item is kept as well. Checking the range again looks up where these two rows stand in the index at that version. The range gets a little wider that way, so now and then something counts as changed that wasn't in it. It never misses anything.
- If one of the two versions is gone or erased, the range counts as changed.
- *A search in a plugin's index* on a sealed column depends on every row of the table.

Above 10,000 rows in one table, single rows become ranges. *Log:* yes, because a copy of the database has to be able to go on with a run. *Branch:* these are tables outside branches. *Undo:* never touched. *Erasing:* a person's row keys in `seen`, `seen_range` and `relied` go at once for ended runs, `track_reads` branches and waiting layers (marking any active range whose neighbour was removed as changed), and with the run's contents or when the run ends for a run that's still going.

## Agent runs

All of these are tables of the agent plugin, outside branches, so dropping a run's branch never removes its record. A step in a branch and its record are one transaction, since both are in one lane.

| Table | Key | Holds |
|---|---|---|
| `run` | run ID | Agent, version, who started it, for whom, session, state, key ID, key list, branch, budget, how many changes came before it, when its contents end |
| `run_step` | run, step | What was sent and answered, as a `carried` value with the run's key and the key list. Tokens and cost in the open |
| `run_call` | run, step, call | Tool, row, time, how it ended. Sealed with the run's key only |
| `approval` | approval ID | What exactly is agreed to (a hash and the text), what it relies on, who has to agree, who has, when it ends, used or not |
| `session` | session ID | Runs in it, summary, the set of columns it holds, whether it has seen outside text |
| `memory` | memory ID | Text, which rows it's about, its key list |

*Erasing:* the key list does the work. The rows that name a person's rows are removed when the run has ended.

## Time series

A new reading is an ordinary row with the key (source, time). Later, readings are packed:

- `block: tenant, table, time bucket, source, block number`: columns one after another, compressed, up to 4,096 readings of one source. For each reading its LSN, and for each column that isn't sealed the lowest and highest value. A sealed column has them inside its seal, and in a shared block it has none.
- **One source for each block.** That lets a block's personal columns be sealed with that source's owner, and lets one source be read or erased by itself. Sources with few readings share a block and aren't sealed as a whole: their personal values stay sealed one by one.
- **A correction** is an ordinary row and wins over the block until the next packing.
- **LSNs in a block** may go once no moment before them is needed. Then the block has one LSN for all.
- **Packing again** writes a new block, and the old one goes to `past` if a branch or history needs it.
- **Dropping old data** deletes whole buckets: one record in the log, one range in the table.

*Log:* appended readings as they came, packed. Packing itself isn't a change and isn't logged. A copy packs for itself. *Branch:* its own rows first, then readings in the parent's blocks up to its moment. *Undo:* removes or restores readings as rows. *Erasing:* as above.

## Fast totals

`block` as well, under an index number in place of a table, built from the log and never logged itself. Each block says up to which LSN it's complete, and a query reads everything newer from the rows. A row that was changed or deleted is marked in a small list next to the block. It can always be built again from the rows.

*Backup:* left out, like every worked-out entry. A missing block means no claim, so a query reads the rows until it's built again. That's slower and never wrong, and a restored tenant doesn't have to wait for it. *Branch:* uses the parent's blocks up to its moment, and its own rows on top. *Erasing:* a total over several people is worked out again without the person, and blocks with readable values of theirs are rewritten.

## Shared documents

| | Key | Value |
|---|---|---|
| The readable version | part 0 of the row | Text or structure, and up to which edit it goes |
| An edit | an entry of the row: `document column, edit number` | The change, its author, its transaction |
| A snapshot for editors | an entry with a mark | The state with identities, so that opening a long document doesn't read every edit |

Characters typed one after another by one person are one run with a first identity and a length, so a page of text costs a few identities and not one for each letter. Edits older than the last snapshot are dropped once no moment and no device needs them.

*Log:* the edits. *Branch:* continues with edits of its own. *Undo:* a new edit that takes the change back. *Erasing:* edits of personal columns are sealed. The author is a link to the actor record.

## Tables that merge

The result is an ordinary value in part 0. What merging has to remember sits beside it.

| | Key | Value |
|---|---|---|
| Who set a plain value, and when | part 1 of the row | For each merging column: counted time, transaction, place in it, author |
| An item, a key of a map, a tag of a set | entry: `column, item identity` | Its place, when it was last moved, when each field was set and by which transaction, alive or removed |
| A marker for a removed place | entry with a mark | What it hangs on, and how many places it stands for |
| What an answer was | `once: tenant, transaction identity` | Accepted at LSN, or refused with the reason, what it replaced and where it hung |
| What a device has reached | `device: tenant, branch, device ID` | Its number, a link to its owner |

- **An identity** is the transaction's 16 random bytes and a 2-byte place in it. A row that has many keeps a small list of transactions and uses its short numbers, or a list of 100 items would spend 1.8 KB on identities.
- **Counters** need nothing here. Adding is an operation in the log, and `once` keeps it from counting twice.
- **A late edit** reads part 1 and the entries it names, decides by counted time, and changes part 0 only if it wins. The log has it either way.
- **A clean-up** removes entries that are older than `merge.keep` and that no moment, no log record and no place hanging on them needs. It's logged, so that a copy cleans up the same things.

*Branch:* writes entries of its own over the parent's. A merge applies its edits again, with their identities. *Undo:* takes the edit out and works the column out again from what's left in the log. *Erasing:* values in entries are sealed like the column. The device's link to its owner is cut.

## Files

| | Key | Value |
|---|---|---|
| The column | in the row | Content hash, name, size, type, object name. If it's personal, the hash is a fingerprint, the name is sealed, and the key's ID is there |
| The object | `file: tenant, object name` | Size, how many rows and old versions point to it, since when none does, a sealed file key for each owner |

- The content is stored first, then the row. An object nobody points to after a day is deleted.
- **Counting** goes along with rows: a value that's written, moved to `past` or freed changes the count in the same batch.
- When the count reaches zero, the object waits until the log and every backup that could need it have expired.

*Log:* the reference, never the content. *Branch:* a reference in a branch counts too. *Undo:* puts the reference back, and the content is still there as long as the log is. *Erasing:* the person's sealed copy of the file key goes. If no owner is left, so does the object.

## Locations

A geometry is a column kind stored as bytes. Its index is a list of grid cells, each an entry in `plugin` that belongs to one row. A shape gets at most 32 cells, and the exact check happens on the row. Nothing here is new to the format.

## Roles, shares and what they rest on

In the tenant's own lane, always flushed.

| | Key | Holds |
|---|---|---|
| `role` | role number | Name, who made it. Those of the schema are in `home` |
| `role_part` | role, part ID | A permission or another role, who added it, what that rested on |
| `entry` | entry ID | Who (kind, key, life), what (a role, a rank on a row, a right to give), where (the tenant, or a table, key and life), from, until, condition, giver, what the giver's right rested on |
| `opened` | table, row key, column | An ordinary edit that opened something: who, when, what that rested on |
| `limit` | limit ID | Whom, what, reason, end, which plugin made it |
| `same_human` | account | Which human it belongs to, who said so and what proved it |
| `used` | human, limit or wall, day | Portions of filter questions and the count and fingerprints of distinct rows looked at in this period, or the side of a wall that was opened and until when that's remembered |
| `to_decide` | ID | After a restore: a fact that differs, on both days with the flags it had, what was chosen, and which administrators may choose |

- Indexes go both ways: by who, by where, and by what something rests on.
- "What it rested on" is a list of up to 8 IDs of `entry`, `role_part` or team rows. More than that is stored as "administrator has to look".
- `used` names the human by actor, and by a fingerprint of the login once the actor has been erased. Distinct rows counted under a quota sit there as keyed fingerprints and go when the period ends or when that person's row is erased.
- **A year of history** for these, and for every column a rule depends on, is the ordinary history setting. So "who could see this on 3 March" is a read at that moment.

**The copy next to the backups** holds these tables, the teams, the columns rules depend on and the checked rules, with a number. What's sealed in a table is sealed in the copy, under the same key. It's written once a day, and what changed since is in the log that's sent there.

*Branch:* a branch can have rules and roles of its own, which only narrow. Entries are read from the parent, now. *Undo:* never brings access back by itself, it's listed. *Erasing:* the actor is unlinked. Entries of the person go.

## The access log

It isn't in the lane's keyspaces, so writing it doesn't take turns with commits. Each lane has a folder `access/` with files that are only added to.

- **A file** belongs to one lane and one day. It has entries of many tenants, so that one flush serves everyone who's waiting.
- **An entry** has the tenant in the open, its number in that tenant's chain, the hash of the entry before it in the chain, and the rest sealed with the tenant's log key. Values in `edits` inside it are sealed with people's keys first. The chain covers the sealed bytes, so it still holds when a key is gone.
- **A question** kept for investigating is an entry of its own kind: the question, the moment it ran at, and what was typed, sealed with a month's key and a key list of the people it matched. The history of such a table is kept as long as the log.
- **`wait`** adds the entry and flushes the file. **`soon`** adds it and flushes once a second. What a hook, commit or refusal writes goes the same way. An `edits` entry only refers to the change in the lane, and is filled in from the lane's log before that's trimmed.
- **Packing.** After a day, each tenant's entries are packed into blocks and compressed. The hash of each original entry stays in the block, because the chain is made of those.
- **Finding** "who looked at patient 7": a list from (tenant, table, row key) to blocks, built with the packing. For today it reads the day's file.
- **A tenant's share** is counted in `access_use: tenant, human, day` in the lane.
- **Moving up the start:** when old blocks go, a signed row says which entry is now the first and what the hash before it was.
- **The newest hash** of each chain is written into `home` once a minute, sent along with the backup, and to any other place you name.
- **Sealing again by person,** when a column becomes personal: new blocks that name the entries they replace, then the column's key goes.

*Branch:* entries name the branch and sit in the tenant's chain. *Undo:* never. *Restore:* the newer log stays next to the restored one, and the chain goes on from the newer one.

**Its size has to be watched.** We guess 100 to 200 bytes for an entry about one row and about half a kilobyte for a list of 50. A million reads a day would then be 0.1 to 0.5 GB before packing. Piece 3.19 measures it, together with what it costs in speed.

## What plugins need

- **A record says who made it.** Besides the person, each change in the log names the hook, worker or action that added it. A merge leaves out what a hook added and lets it be made again.
- **An index has a kind and a version of that kind,** and a second one can stand beside it while it's built.
- **One transaction can cover several tenant numbers of one lane:** a branch, its parent's tables outside branches, and the tenant.
- **Every table, index and column kind has an owner,** so a missing plugin is noticed.

## What 0.8 has to settle

The exact bytes of everything above, the kinds of log records with their numbers, and which parts an older version may skip. The log is files of its own, which 0.4 settled. Two things wait for a measurement: how large a block of readings should be (8.1), and the packing of the access log (3.19).

## The key files, tested

A throwaway program in Rust with `ring`, on a busy laptop, with 3 million keys in 3,000 files, 337 MB with both copies. The marks were written down first.

| | Mark | Result |
|---|---|---|
| K1 | First key within 1 second, under 100 MB | 3 ms to open and 0.2 ms for the first key. Only a list of files is needed. The memory was measured in the same process that had made the keys, so that number isn't certain |
| K2 | 100 runs at once, 99th percentile under 10 ms | 2.0 and 6.3 ms in two runs |
| K3 | One key destroyed in under 10 flushes, 100,000 expired ones in under 10 seconds | 17 to 20 ms, about 5 flushes. The 100,000 took 0.03 seconds, because they sit in files of their own |
| K4 | New root key in under 60 seconds, no reader held up for more than 10 ms | 39 seconds with 4 threads. Readers waited 1.2 ms at the 99th percentile and 19 ms at worst, against 1.7 and 51 without a change under way, so the machine was the cause. With 16 threads it took 33 seconds, and the 99th percentile rose to 47 ms. **The 10 ms weren't met in every single read, with or without the change** |
| K5 | A stop after any step loses nothing and brings nothing back | 120 stops, no mistakes. Leaving out the repair on opening was caught |
| K6 | Any damaged byte in one copy is survived, in both is reported | 3,672 cases, no mistakes. Reporting damage as "erased" was caught |

Checking both copies of all files took 0.17 seconds, so it's done on every open. All of this has to be measured again on a quiet machine and on Linux, in piece 1.12.

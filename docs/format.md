# File format, version 0

Status: draft 7, 30 December 2026. This is piece 0.8. Nothing here is built. It was reviewed four times. The fourth time found eight problems, and personal values that stayed readable were among them again. The fifth and last round found six more in this page and [storage-pages.md](storage-pages.md), and a second plan review found three more (`once` keys in record 9, fingerprint inputs, and tenant attribution in key files). The answers are in here. [Round 6](reviews/storage-review.round6.md) checked them and found ten more in these pages, two of them here: empty values in `unique`, and limits the reader didn't check. Both are answered, and nobody independent has checked that.

[storage-pages.md](storage-pages.md) says what is stored. This page says which bytes. Version 0 is for phases 1 to 12, and a new version of Lotaki may refuse an older file until version 1 is fixed in phase 13.

[spec/format_reference.py](spec/format_reference.py) is a slow and simple version of what's on this page. It writes the test values in `spec/cases/format/`, right and damaged ones, and the Rust code has to give the same bytes (pieces 1.3, 1.7 and 1.8).

## Rules for all of it

- Numbers in keys are big-endian. Numbers in values are little-endian if they have a fixed size, and otherwise 7 bits at a time, lowest first, in the shortest form only.
- Everything has exactly one way to be written. A reader refuses any other, so that two stores with the same contents have the same bytes and can be compared by hash.
- A reader that meets something it doesn't know reports an error. It never guesses and never skips, apart from the few things marked "may be skipped".
- Every length is checked against what's left before anything is read or reserved.
- `n` below is a number of 7 bits at a time, `s` the same with a sign (0, -1, 1, -2 written as 0, 1, 2, 3), and `b` is a length as `n` and then that many bytes. `u8`, `u32` and `u64` have a fixed size.

## Keys

A key is the parts in the table below, one after another in that order, without anything in between. No key of a tree is the start of another one.

| Number | Bytes |
|---|---|
| Tenant, branch or layer. 2 to the 64th minus 1 is never given out, since its bytes are eight `FF` | 8 |
| Table, index, link | 4 |
| Lane | 4 |
| Part of a row | 1 |
| Column | 2 |
| Tree, see the next table | 1 |
| LSN | 8 |

**The trees and their keys.** The number stands for the tree in checksums, in the log and in `past`.

| Number | Tree | Key |
|---|---|---|
| 1 | `meta` | tenant, which thing (1 byte, see below) |
| 2 | `row` | tenant, table, row key, part. For an entry of a row: tenant, table, row key, part, column, kind of entry (1 byte), entry |
| 3 | `unique` | tenant, index, values |
| 4 | `index` | tenant, index, values, row key |
| 5 | `link` | tenant, link, row key of the target, row key of the source |
| 6 | `plugin` | tenant, index, the index kind's bytes, written as a value of type bytes |
| 7 | `block` | tenant, table or index, and the rest from phase 8 |
| 8 | `past` | tenant, tree, the old key without its tenant, LSN it was replaced at |
| 9 | `past_order` | tenant, newest moment that needs it (an LSN), tree, the old key without its tenant, LSN it was replaced at |
| 10 | `at` | tenant, LSN |
| 11 | `brought` | tenant, LSN |
| 12 | `once` | tenant, 1, fingerprint of the write key (16 bytes), length of the caller's actor row key (`u16` big-endian, 2 to 1,024), row key of the caller's actor record. Or tenant, 2, transaction identity (18 bytes) |

- **Parts 0 to 127** of a row have a value and no entries. **Parts 128 to 255** have entries and no value of their own. So a row part is never the start of an entry.
- **Kinds of entries:** 1 an edit of a document and 2 a snapshot of one, both with a number of 8 bytes. 3 an item, a key or a tag and 4 a marker for a removed place, both with an identity of 18 bytes. Others can be added, as long as each has a fixed length.
- **A reader checks every key it's given:** the numbers and the shortest rest that its tree can have, a tree from 2 to 7 in `past` and `past_order`, an LSN that isn't above the transaction's own, and a moment in `past_order` that's below the LSN behind it. A key that begins with eight `FF` never comes from a record.
- **Core's own tables,** such as `branch`, `moment`, `layer`, `clash`, `relied`, `key_list`, `seen`, `file` and everything in [storage-pages.md](storage-pages.md#home), are ordinary tables in `row` with numbers below 1,024. Their columns are fixed by the piece that first needs them, and add nothing to the format.
- **`meta`:** 1 is the last LSN of the tenant (`n`). 2 is its list of timelines, oldest first: how many (`n`), then for each the timeline (`u64`), the first and the last LSN that count for this tenant (`n`, `n`) and the lane (`u32`). There's at least one. The LSNs go up, only the last one is open, with a last LSN of 0, and none is above this transaction's. 3 is the IDs of the tenant's own keys: its column-sealing key (16), fingerprint key (16) and access-log key (16), then how many monthly `questions` keys (`n`), and for each the month (`n`, months since January 1970, strictly ascending) and its key ID (16). Tenant 0 stands for the lane.
**A value in a key** starts with `00` if it's empty and `01` otherwise. Row keys have the mark too, although they can't be empty, so there's one way to do it.

| Type | Bytes after the mark |
|---|---|
| Bool | `00` or `01` |
| Integer, timestamp (microseconds since 1970, UTC) | 8, big-endian, sign bit turned |
| Date (days since 1970) | 4, the same |
| Decimal with a fixed number of places | 16: the value without its point, as an integer, the same |
| Float | 8. For a negative number every bit is turned, otherwise only the sign bit. -0 is written as 0, and NaN is refused |
| UUID | 16 as they are |
| Text | UTF-8 of its NFC form. Each `00` becomes `00 FF`, and `00 00` ends it |
| Bytes | The same, without NFC |

For a descending column every byte is turned, the mark included, so empty values come last there.

**How long a key may be.** The values of one row key together, encoded, take at most 1,024 bytes, and so do the values of one index entry. A plugin's bytes have the same limit. Anything longer is refused before it's written. A reader that doesn't know the schema can't tell values from a row key in `index`, so it only checks both together.

**NFC follows Unicode 17.0.0** and stays there for this version of the format, whatever the program is built with. A character that version doesn't know is left as it is. Otherwise a healthy row could be refused after an update.

## Values

Every value in every tree starts with a head of 17 bytes, or 25:

| Bytes | |
|---|---|
| 1 | Kind of value |
| 8 | The LSN that wrote it |
| 8, only if the kind has 128 added | Under which LSN the newest saved older value of this key lies in `past` |
| 8 | Checksum: xxh3, 64 bits, without a seed, over the tree's number (1 byte), the whole key, the fields above and the contents |

| Kind | Contents |
|---|---|
| 1 An ordinary value | See below |
| 2 Absent here: a delete in a branch or a layer, which hides what the parent has | None |
| 3 Inherited until now: only in `past`, in a branch that wrote a row it had only inherited | None |
| 4 Added: only in `past_order`, for a row that replaced nothing | None |

An old value in `past` keeps its kind, its LSN and its contents. Only the checksum is new, since the key is another one. A value whose checksum is wrong is an error that names the tree and never the key's contents.

**What an ordinary value holds:**

| Tree | Contents |
|---|---|
| `row`, part 0 | The row's version (`n`), then the columns as described below. The version goes up with every change except one that only combines or merges |
| `row`, other parts | The columns |
| `row`, an entry | What its kind says, from phase 10 |
| `unique` | The row key (`b`) |
| `index`, `link`, `past_order` | Nothing |
| `plugin` | The index kind's bytes |
| `at` | Number of the log file (`n`), where the group starts in it (`n`), which commit of the group it is, from 0 (`n`), the group's checksum (`u64`) |
| `brought` | The transaction's records as they stood in the old lane's log |
| `once` | Time it runs out (`s`), fingerprint of the request (16 bytes), 1 applied or 2 refused (`u8`), the answer (`b`), with a flag in front like a column, since it can be sealed or erased |

**The columns of a row part** are: how many, then for each one its number as a step from the one before, together with its flag (step × 16 + flag), then the length and the bytes. Columns are in the order of their numbers. Empty and erased ones have no length. All the others do, and so will the reserved flags 6 to 15, so a reader can pass over a column it doesn't know and keep its bytes. Asking for that column is an error. A column number over 65,535, a column that comes twice or bytes left over at the end mean the row is damaged.

A reader works out the value, and refuses it if writing it again would give other bytes. That covers a bool of 2, text that isn't NFC, a number with a byte too many and one that doesn't fit its type.

| Type | Bytes in a row |
|---|---|
| Bool | 1 |
| Integer, date, timestamp | The shortest form, with 0, -1, 1, -2 written as 0, 1, 2, 3 |
| Decimal | The value without its point as a signed number (two's complement), big-endian, in as few bytes as hold it with its sign: 200 is `00 C8`, -56 is `C8`, 0 is `00` |
| Float | 8, big-endian. -0 stays -0, and NaN is refused |
| Text, bytes, UUID | As they are. Text is NFC |
| Array | The type of the items (`u8`), how many (`n`), then each: 0 for an empty item, otherwise its length plus one (`n`) and its bytes as in a row. Types: 1 bool, 2 integer, 3 date, 4 timestamp, 5 float, 6 decimal, 7 text, 8 bytes, 9 UUID |
| JSON | One byte for the kind, then the contents: 0 null, 1 false, 2 true, 3 integer (`s`), 4 float (8 bytes), 5 decimal (places after the point as `n`, then `b` as for a decimal), 6 text (`b`), 7 list (how many, then the items), 8 object (how many, then name as `b` and value). Names are sorted by bytes, and a name that comes twice is refused. At most 100 levels deep, and an empty list or object is a level too. Text here isn't changed to NFC, since JSON says nothing about it |
| A kind from a plugin | The bytes of the built-in type it's stored in. Which kind it is stands in the schema |
| A list of structures, set, map, formatted text | Reserved for phase 10. The flag "stored elsewhere" points to the row's entries |

**Which kind a JSON number gets.** Without a point or an exponent and inside 64 bits, it's an integer. Otherwise it's a float if the shortest text of the nearest float means the same number, so `0.1` and `1.0` are floats. Otherwise it's a decimal without zeros at the end, up to 38 digits and up to 38 places after the point, and more than that is refused. `-0` is a float.

**Sealed bytes** are laid out as in [storage-pages.md](storage-pages.md#sealed-values), with ChaCha20-Poly1305. The key for a value with a key list is made with HKDF-SHA256 from the keys in the order of their IDs.

## Records in the log

A transaction is one commit record and its changes, in the order they were made. Transactions in a group follow each other without gaps, the first one has the group's first LSN and each next one is one higher.

A record is its kind (`u8`), the length of what follows (`n`), then the fields below. Nothing may be left over.

**Four groups of fields come back often:**

- *Origin:* a `u8`, with 1 added if the change is staged and 2 if something other than the caller added it. Then the layer (`n`) if staged. Then the kind (`u8`: 1 hook, 2 worker, 3 action, 4 trigger, 5 Lotaki itself) and its number (`n`), if added.
- *Place:* tenant (`n`), table (`n`), row key (`b`), part (`u8`).
- *Now:* what the key holds afterwards. A `u8`: 0 for nothing, otherwise the kind of value, with 64 added if it carries another LSN than this transaction's, and 128 if it has a note where its newest older value lies. Then that LSN (`n`) if the 64 is there, and that note (`n`) if the 128 is.
- *Kept:* what goes into `past` because of this change. How many entries (`n`), by the LSN they're filed under, lowest first and none twice. For each: the kind of the old value (`u8`), with 64 added if it's filed under another LSN than this transaction's, and 128 if it has a note of its own. Then the LSN it's filed under (`n`) if the 64 is there, the LSN the old value carries (`n`), its note (`n`) if the 128 is there, and its contents (`b`) if it's of kind 1. Kind 3, inherited until now, carries the LSN it's filed under.

| Kind | What it is | Fields |
|---|---|---|
| 1 | Commit | Time (`s`, microseconds). Tenants: how many, each `n`, lowest first and none twice. Who: how many, each the row key of an actor record (`b`), the first is the caller. Task (`b`, may be empty): an ID that Lotaki gave out, and never a text. How many changes came before it (`n`). The `home` position it saw: timeline (`u64`), LSN (`n`). Schema version (`n`). Number of records that follow (`n`) |
| 2 | Insert a row part | Origin, place, now, contents (`b`), kept |
| 3 | Update a row part | Origin, place, now, `u8`: 1 if only the changed columns are here, otherwise 0. Then the changed columns with their old values (`b`), the new part whole or only the changed columns of it (`b`), kept. All of them have the form of a row part, so for part 0 the version stands in front. Old and new name the same columns, and one that wasn't there before is empty in the old ones. If a column is sealed in the new part, its old value is sealed here and in *kept*, also when it stood in the open until now |
| 4 | Delete a row part | Origin, place, now (0, or kind 2 if the delete has to hide what the parent has), kept, and the old contents (`b`), which are empty if *kept* has them |
| 5 | Combine | Origin, place, now, operation (`u8`: 1 `add`, 2 `max`, 3 `min`, 4 append), what was given (`b`) and the result (`b`), `u8`: 1 if the whole new part follows (`b`), otherwise 0. Then kept. What was given and the result are each a list of columns, as in a row part, with the same single column in it and no version. So both have a flag, and in a sealed column both are sealed |
| 6, 7 | Merging edit, clean-up of a merging column | From phase 10, see [merging.md](merging.md) |
| 8 | Appended rows, packed | From phase 8 |
| 9 | Write key or transaction identity | The key in `once` without its tenant (`b`), its contents (`b`) |
| 10 | Branch started | Branch (`n`), parent (`n`), starting LSN (`n`), `home` position as above |
| 11, 12 | Branch ended, merged | Branch (`n`) |
| 13 | Layer made | Layer (`n`), kind (`u8`: 1 import, 2 merge, 3 undo, 4 cascade) |
| 14, 16 | Layer revealed, cancelled | Layer (`n`) |
| 15 | A step of folding | Layer (`n`), `u8`: 1 if there's more to fold, 0 when it's done. What's folded leaves the layer in the same transaction, so what's left in the layer is what's left to do, and no key has to be named |
| 17 | Tenant arrived | Tenant (`n`), database ID (16) and lane (`u32`) it came from, its list of timelines as in `meta`, how many transactions it brought (`n`) |
| 18 | Tenant left | Tenant (`n`), new lane (`u32`) |
| 19 | Schema version | Version (`n`) |
| 20 | A step of it confirmed | Version (`n`), step (`n`), lane (`u32`) |
| 21 | Erasure | Key IDs: how many, 16 bytes each. Rows they touch: how many, each a place. Written when step 2 finishes in the lane |
| 22 | Range deleted: old buckets of a time series, a tenant or a branch that's gone, entries that are made again | Tenant (`n`), tree (`u8`, not `at`), from and to (`b`, `b`), the end not included. Which bytes they can have stands [below](#ranges) |
| 23 | Worked out by Lotaki, such as an embedding | As an update, kind 3 |
| 24 | This transaction is an undo | Timeline (`u64`) and LSN (`n`) of what it undoes |
| 25 | The clock | `u8`: 1 confirmed, 2 set back. The time (`s`) |
| 26 | What the changes write to other trees | The sets of keys that sealed lines here use: how many (`n`), then for each how many IDs (`n`, at least 1) and the IDs, 16 bytes each, in their order. Then how many lines (`n`, at least 1), and for each a `u8`: with 1 added the line is sealed, with 2 it names its tenant, with 4 it's about an entry of a row. Behind it which set, from 0 (`n`), if it's sealed, and the tenant (`n`) if it names one. Then an open line has the tree (`u8`), key (`b`), now, contents (`b`) if it's of kind 1, and kept. A sealed one has the tree (`u8`) and the rest sealed (`b`, at least 28 bytes) |
| 27 | Numbers skipped | The LSN the next group starts at (`n`). It stands alone in its group and takes one LSN itself, as if it were a transaction. The number is above that LSN and below 2 to the 48th. Anything else is damage |
| 28 | Lane opened | The new timeline (`u64`), the one before it (`u64`), the last LSN that counts of that one (`n`) |
| 29 | A tenant's entries are made again | Tenant (`n`), the number of the mark (8 bytes). It takes the mark with this number away, and does nothing if there's none, see below |
| 128 to 255 | May be skipped by a reader that doesn't know them. They must not change what's stored, and must not hold a value from a sealed column in the open | |

Every record stands behind the commit record it belongs to, apart from 27. A reader refuses a kind below 128 that isn't in this table, and a number that isn't among the ones listed for its field.

**Rules for the lines of record 26:**

- The IDs in a set are in ascending order and none twice, and so are those in record 21. No set is there twice, and every set is used by a line.
- **A line names its tenant exactly when the commit record names more than one.** The tenant is one of those, and the key of an open line can't have another one of them in front. An opening has to know whose line it is without opening it, because it leaves some tenants' lines alone. In an open line the key says it too, unless it's the number of a branch or a layer.
- The 4 is only for a tree that holds rows: `row`, or `past` and `past_order` for one. The part is then from 128 on, and in every other line for a row it's below 128. A sealed line can't have it, since rows aren't sealed as lines.
- A sealed line is never for `meta`, `row` or `brought`.

**In a commit record** stands the number of the tenant, never the one of a branch or a layer. Records 22 and 29 stand only in transactions with a single tenant, and 29 names that one.

<a id="ranges"></a>**The ends of a range** are the tenant's 8 bytes and then one of these, so that no value fits in:

| Tree | What may follow the tenant |
|---|---|
| `row`, `unique`, `index`, `link`, `plugin` | Nothing, or a number of a table, link or index (4) |
| `block` | Nothing, that number (4), or that and a time (12) |
| `past` | Nothing, a tree (1), or a tree and a number of a table or index (5) |
| `past_order` | Nothing, a moment (8), or a moment and a tree (9) |
| `brought` | Nothing, or an LSN (8) |
| `meta`, `once` | Nothing |

`from` is below `to`. `to` can also be the number after the tenant's own with nothing behind it, which means up to the end of this tenant.

**What each tree takes from records 2 to 5 and 26:**

| Tree | Now | Contents | Kinds in *kept* |
|---|---|---|---|
| `row` | 0, 1, 2 | A row part, or what the kind of entry says. A column with flag 2 has at least 44 bytes, one with flag 3 at least 36 | 1, 2, 3 |
| `unique` | 0, 1, 2 | The row key | 1, 2 |
| `index`, `link` | 0, 1, 2 | Nothing | 1, 2 |
| `plugin` | 0, 1, 2 | The index kind's bytes | 1, 2 |
| `past` | 0, 1, 2, 3 | What was there, in the form its tree has. 3 is only for a row, and carries the LSN it's filed under | None |
| `past_order` | 0, 1, 4 | Nothing | None |
| `meta`, `brought` | 0, 1 | See above | None |
| `once`, `at` | Never. Record 9 writes `once`, and the store fills `at` | | |

- An LSN in a record is at least 1. A branch starts below the LSN of its own record 10, and an undo is above what it undoes. The last LSN of a tenant in `meta` isn't above this transaction's, and a transaction in `brought` is below it. The one in *now* is below this transaction's, and a note isn't above it.
- If *kept* has entries and the key still holds something, there's a note, and it names the last of them. If *kept* is empty, a note at this transaction's LSN is only right if an earlier record of this transaction kept something for the same key.
- A key has 1 to 4,096 bytes. *Kept* follows the same rules for contents as its tree does. A reader refuses whatever doesn't fit this page, and the lane then counts as damaged.

**No value from a sealed column stands in the log in the open,** whether it's sealed for a person or with the tenant's key. [What may be readable](storage-pages.md#what-may-be-readable) has a line for each kind of record, and what isn't in it is sealed or left out. This is how each place where one could stand keeps it out:

| Where | How it's kept out |
|---|---|
| 2, 3, 4 and 23: contents, old columns, *kept* | The column's own flag says that it's sealed. What's worked out from a sealed column is sealed the same way |
| 5: what was given and the result | A flag each, as a column has |
| Row keys, wherever they are: places, who, `link` | A sealed column can't be part of a row key |
| 9: the write key and the request | Only fingerprints. The answer is sealed with the keys of the people it's about |
| 6, 7, 8 and the entries of a row | Their contents have a flag, like a column. Their identities are numbers |
| 15 and 22: places in a tree | 15 names none. The ends in 22 have no room for one |
| 26: index entries, unique values, links and plugin entries as soon as one sealed column goes into them, and their lines for `past` and `past_order` | Sealed, see below |
| Lotaki's own tables, such as `clash` and `seen_range` | They have a line each in [that list](storage-pages.md#what-may-be-readable) |
| 1, 10 to 14, 16 to 21, 24, 25, 27 to 29 | Numbers, IDs and times. There's no text in them |

A **fingerprint** is the first 16 bytes of HMAC-SHA256 with the tenant's fingerprint key, over a 1-byte domain tag (1 column value in `unique` or `index`, 2 write key in `once`, 3 request in `once`, 4 key in `clash`, 5 human login in `used`, 6 counted row key in `used`, 7 text in `approval`, 8 personal file hash in `file`), the 4-byte table or index number (big-endian, 0 where none applies), the 2-byte column number (big-endian, 0 where none applies), and the canonical bytes of the value (for a column value, its key encoding above without the leading `01`, so text is NFC; an empty value is never fingerprinted and stands as `00`). An ordinary hash wouldn't do, because anybody can hash a list of names and compare, and the domain tag stops a fingerprint from one column or table matching another.

**A row with an empty or erased value in a unique rule has no entry in `unique` for that rule,** also if only one of several columns is empty. A key there has no row key in it, so two such rows would have the same key, and one would take the other's place.

A column that's sealed later has its older values in the open in log files and backups from before. The receipt of an erasure gives the day on which the last of them is gone.

**A sealed line** is made with the key of the person, with the tenant's key if the column is nobody's, or with all keys of the row's list, as in [storage-pages.md](storage-pages.md#sealed-values): nonce, sealed bytes, tag. Sealed are key, now, contents and kept, in the form a line in the open has. The seal covers the tree's number, the IDs and the tenant too, so a line can't be moved to another tree or another tenant. The IDs stand in the record, since a key list is a row, and `row` can be ahead or behind.

**Opening after a crash** never meets a line it can't open. An erasure first has every lane refuse new values sealed with that key. Lines that take an entry away or hide it (*now* 0 or 2, and nothing kept) are still written while the entries are being removed, or a row that's deleted in the meantime would leave its entry behind. Once none is left, in `past` and `past_order` neither, no line with this key is written any more. Lotaki waits until every tree is durable past the last one. Only then does it destroy the key. So a missing key is damage. [The whole order](storage-pages.md#sealed-values) is on the other page, with the files that are rewritten afterwards.

**A restore never opens a sealed line.** A backup has no worked-out entries: no `unique`, `index`, `link` and `plugin`, no `block` under an index number, and nothing that `past` and `past_order` hold for any of these. They're made again from the rows, because the log can name people whose key is long gone. The blocks under an index number can wait: a missing one makes no claim, and a query reads the rows until it's there.

- **A mark says that they're missing.** Before the first transaction is repeated, each of the four trees gets one for each tenant that's restored, also for one that's only in the log and not in the backup's tables, in the same table file as the tree's point. The key is eight bytes `FF` and the tenant (8). The value is of kind 1, carries LSN 0, and its contents are **the number of this mark: 8 random bytes, new for every restore** and the same in all four trees. One mark covers the tenant with all its branches and layers.
- **While a tenant has a mark in any of them, it's open to nobody.** An opening looks for marks in all four trees before it repeats anything, so an interruption can't hide anything. For such a tenant it leaves alone every line for these four trees, and those about them for `past` and `past_order`, up to the record 29 with the number of the mark. That goes for all six trees, wherever the mark was found. The log can also have a record 29 from an earlier restore. It has another number, so it changes nothing.
- **Making them again** is a chain of transactions of Lotaki's own. The first removes what's there with record 22, tree by tree, in `past` too, and in `past_order` moment by moment. Then come the entries, with record 26. Then all six trees are flushed. **Record 29 follows only when each of them is durable past the last transaction of this tenant that's in the log,** whichever it was. If another one comes in between, for example an erasure, the wait starts again.
- **After an interruption** there are two cases. If this record 29 isn't in the log, the work starts again from the first transaction. If it is, every tree already holds all the entries, and nothing that was left alone is needed any more.
- **An entry carries the LSN of the row version it comes from.** An older one is filed under the LSN at which its row version was replaced or deleted. Which moment needs it is worked out from the branches, moments and history settings that are there now.
- **In a branch or a layer, a row version also hides the entries that the row below it has and it doesn't.** Each of those becomes an "absent here" under the branch's own number, for exactly as long as the row version counts. Without them, a search in the branch would find a changed row under its old name too. If the same key also gets an entry of its own, as a unique value can that went to another row, that entry stands and not the "absent".
- **An erased column counts as empty,** so a row with several people in it is still found by its other columns. An ordinary erasure writes those entries in its own transactions, one for each row, carrying each entry's original row-version LSN and note (and its `replaced_at` LSN in `past`), together with the "absent here" that a branch or a layer needs against them. If a write touches such a row between step 1 and step 2, that write rewrites the row's entries everywhere first in the same transaction.
- **A lane that's restored as a whole** is where marks are made, and nowhere else. A single tenant is restored in a lane of its own first, and then it moves in like any other tenant. A lane with marks doesn't let a tenant move out until its mark is gone.
- **Tenants open one by one,** each as soon as its entries are there, and the ones somebody is waiting for go first.

**A second store is a lane like the first.** It can read the key store, so it opens sealed lines the way the first does after a crash. Its starting copy comes straight from the first store and has the worked-out entries in it, so nothing has to be made again. For that the first store can't have a mark: after a restore, second stores start from a new copy, once the marks are gone. The first store knows every second store by name and how far each is durable. An erasure waits for all of them before the key goes.

**Nothing has to be looked up to repeat a transaction.** After a crash each tree starts from its own point, so `past` can be behind while `row` is ahead, and the old value can't be read there any more. So a record says what each key holds afterwards and what goes into `past`, in full, and a reader works out neither.

- **There's one exception.** Record 3 with only the changed columns and record 5 without the whole part need the part as it was. They're allowed only if the value that counted until now stood under this very key, and was of kind 1. It's in the same tree, so it's there. The whole new part is needed, however large it is, for the first write of a branch or a layer to a row that it only inherited, and for an edit on top of a layer that isn't folded yet. There the layer's value counts, and it stands under another key.
- **An entry in `past`** has no other record. It's filed under this transaction's LSN, or under the LSN of the reveal if a layer is folded. An edit on top of a layer that isn't folded yet keeps two old values, so *kept* can have two entries.
- **An entry in `past_order`** always has a line in record 26, because nobody can work out later which moment needed it.
- **Old values that nobody needs any more** are taken out by a transaction of Lotaki's own, with a line in record 26 for `past` and one for `past_order`.
- **What arrives with a tenant** is written as record 26, for `row` and `past` as well. Its values keep their LSN and their note.
- **What's folded from a layer** is written as record 26 too, with a second line that takes the key out of the layer. Its values carry the LSN of the reveal, because that's when they began to count for everybody. A branch from before that has to go on seeing the old ones.
- **Several records for one key in one transaction,** such as two adds, count as one change. Only the first has anything in *kept*, and *now* of the last one holds.
- **The note proves nothing if it's missing.** After a delete and a new insert, the writer doesn't look whether `past` still has something. So a reader that needs an older value and finds no note looks in `past`.
- **A range goes in this order:** record 22 is flushed in the log, whatever setting was asked for. Then the tree is flushed, so that its point lies behind every change that came before. Then the files go, and only then does the next group begin. Without the first step a power cut could leave a range that's gone and a log that has never heard of it. Without the second, an add to a row in the range could be repeated when the row is already gone.

**LSNs stay with what they numbered.** A tenant that moves keeps the LSN in all its values, its note where the older one lies, and with them its positions, branches and history. The new lane first raises its own counter above them with record 27, but never above 2 to the 47th. A tenant with a higher LSN is refused before its first row is copied. One arrival could use up the lane's numbers otherwise, and this way 44 years at 100,000 commits a second are left.

## Files

**Making a lane.** `home` first notes that the lane is being made. Then everything in the table below is made in a folder `<name>.new` next to its final place: the first log file with its head, `reached`, every tree with nothing in it, and last `lane.a` and `lane.b`. All of it is flushed, the folders too. Then the folder gets its final name, the folder around it is flushed, and `home` notes that the lane is there. `home` is made the same way, before any other lane.

- **An opening deletes no folder but one that ends in `.new`.** It never deletes a table because something else is missing. The engine only removes table files that its own list doesn't name, which are left from an unfinished flush or merge.
- In a folder with its final name, everything in the table below has to be there, apart from `spare`. One of the two lists may be missing, and is written again from the other. If both lists, `reached`, a log file or a tree is missing, the lane refuses to open and says what's missing. So it does if a log file has only its head although the list or a tree says there was more.
- If `home` says that a lane is there and it isn't, or if there's a lane and no `home`, the database refuses to open.

A lane is a folder:

| Name | What it is |
|---|---|
| `lane.a`, `lane.b` | Which log files count, twice |
| `0000000001.log` and so on | The log |
| `reached` | Up to where the log was flushed, so that a missing end is noticed |
| `spare` | Zeros, 64 MB unless set otherwise. It's deleted when the disk is full, so that the lane can be opened and things can be deleted, and made again when there's room |
| `tables/<name>/` | One tree of `lsm-tree` 3.1 for each table, in the crate's own format |

Checksums and hashes here are xxh3, 64 bits, and only the one of a group has a seed. Numbers are little-endian.

**`lane.a` and `lane.b`** hold the same, 64 bytes, 32 for each log file and the checksum: `LTKLANE1`, format version (4), lane (4), database ID (16), timeline (8), generation (8), how old versions are kept (4, always 1 in version 0), how many log files (4), then for each its number (8), the LSN its first group starts at (8), the last LSN before the file (8) and the hash of the group before it (8), and a checksum over all of it (8). The two LSNs are usually neighbours. After record 27 they aren't, and with only one of them the skipped numbers would be forgotten at the next opening. A group that starts further on without such a record in front of it is damage, and no unfinished write.

- A change writes a new file, flushes it, renames it over `lane.a` and flushes the folder. Then the same for `lane.b`. A new log file is used, and an old one deleted, only after both are done.
- At open the readable one with the higher generation counts, and the other is written again. If neither can be read, the lane refuses to open. So it does if they name different lanes or databases.
- **The timeline** is written here first, and record 28 follows in the log, as the first transaction of the lane's commit thread. If the program ends in between, nothing was committed under that timeline. The next opening takes another new one, and its record names the last one that has a record in the log as the one before.
- The prototype had one such file. The second one is new and goes through the same damage and power cut tests in piece 1.3.

**A log file** starts with `LTKLOG01`, lane (4), four zeros, its number (8), database ID (16), a random number (8) and a checksum over that (8), 56 bytes in all, and then zeros up to 4 KB. The random number is the seed for every group in this file. Nobody who only reads or writes data ever sees it, so nobody can store a value that passes for a group. It never goes into an error message, a listing or a debug page. It's written, flushed and its folder flushed before `lane.a` names it. A new one is started at 64 MB, at every open that finds something to carry on from, and never in the middle of a group.

**A group** is one flush worth of transactions:

| Bytes | |
|---|---|
| 4 | `A7 4C 47 72` |
| 4 | Length of the contents |
| 8, 8 | First and last LSN |
| 8 | Up to which LSN the log was flushed when this was written |
| 8 | Checksum of the group before it |
| 4 | Lane |
| 4 | Kind: 1 transactions, 2 filling up to the next 4 KB block, 3 quiet mark |
| 8 | Checksum: xxh3 over the contents with the file's random number as its seed, then over the 48 bytes above with that result as its seed |

- "Up to which LSN the log was flushed" is always below the group's own first LSN. A group that says anything else is damaged, and so is a commit group whose LSNs don't fit the number of commits in it.
- After a flush, filling goes up to the next 4 KB block, so no group shares a block with something that was flushed before. A quiet mark stands in a block of its own.
- Filling and quiet marks carry the last LSN again as their last and the one after it as their first. They name the group before them, and aren't links of the chain themselves.
- Filling is zeros. It has a head of its own, so if fewer than 56 bytes are left in the block, it goes on to the end of the next one.
- If filling is damaged, it's skipped, but only if the next group fits the chain.

**`reached`** is 8 KB: two blocks of 4 KB, written in turns and flushed. Each is `LTKREACH`, format version (4), lane (4), database ID (16), a counter (8), the last flushed LSN (8), that group's checksum (8), a checksum over all of it (8), then zeros. After every flushed group the newest value is written, without a flush, into the block that wasn't flushed last. A thread flushes that block at most once a second, and then the two change places. **Nothing is ever written into the block that was flushed last,** or one bad moment could spoil both. A clean close and a quiet mark write and flush both. **An opening flushes the file as it finds it, before it writes anything,** because after a kill the newer block may never have reached the disk. Then it writes and flushes both, one after the other. A checkpoint and a new log file don't need to, since the tables' point and the list of log files prove the same.

If one block can't be read, the other counts and the first is written again. If both can't, the file is missing or it belongs to another lane or database, the lane refuses to open. **What it can't notice:** somebody puts an older `reached` of the same lane back by hand, and the end of the log is missing too. Files of a lane belong together, so a copy or a restore always takes all of them. If only `reached` is lost and the log is whole, `lotaki doctor` can make a new one. It says first that a missing end can't be noticed then, and asks.

In the prototype no cost could be shown. With 64 writers on macOS it's at most about 10% of the moves, and piece 1.3 measures it on a calm machine. Every lane has one more thread for it, and many lanes in one program haven't been measured.

**The tables' point.** Each tree holds one entry under a key of eight bytes `FF`, a tenant number that's never given out. Longer keys that begin with them are marks, see [above](#records-in-the-log). Its contents are the database ID (16), the lane (`u32`), the last LSN the tree is durable up to (`n`) and that group's checksum (`u64`). It's written with the entries it speaks for, in the same table file. At open, each tree takes from the log what comes after its own point.

**Where the log has to reach.** At open, the readable log has to go at least as far as each of these, with the same checksum there: the point of every tree, the higher readable half of `reached`, the start of the next log file, and every "flushed up to" that can be read behind a damaged place. If one of them lies further, the lane refuses to open and says which. Only what lies behind all of them counts as an unfinished write and is dropped.

**It also has to reach back far enough.** "The last LSN before the file" of the oldest log file may not be above the point of any tree. A tree without a point counts as 0. A skipped number moves the points as a transaction does. So a file that ends with one is only deleted once every tree's point has passed it. Otherwise something between the two is missing, for example because a table folder came from an older copy, and the lane refuses to open and names the tree.

**Numbers in the engine.** An entry's sequence number comes from the commit that wrote it into this lane, shifted so that nothing the engine counts for itself comes near it. For an ordinary write that's the LSN in the value. For a tenant that moved in and for a layer that's folded it's a later one, because the value carries an earlier LSN. Without that, a returning tenant's rows would be hidden behind the delete that emptied the lane. The shift is an addition of 2 to the 48th, so the engine's own small numbers stay below every entry. LSNs therefore stay below 2 to the 48th as well, which is 89 years at 100,000 commits a second, and a write or an arriving tenant beyond that is refused. Blocks are checked by the engine's own checksum on every read that misses the cache.

**Dropping a range** (record 22) in a tree takes effect at once for new reads, and running reads keep their files. The engine removes only files that lie in the range as a whole. A file fresh from memory never does, because it also holds the tables' point, so only files made by a merge go that way. Everything else is cleaned by ordinary deletes.

**The key files** are written as in [storage-pages.md](storage-pages.md#keys): `LTKKEYS1`, file number (4), generation (8), number of the root key (4), a nonce (12), the file key sealed with the root key and that nonce (48), count (4), a second nonce (12), then the entries, each 16 bytes of ID, 8 bytes of tenant, 1 byte of kind, 32 of key and 8 of end time (65 bytes), sealed together with the file key and the second nonce, and their tag (16). The seal of the file key covers everything in front of it, and the seal of the entries covers everything in front of them, so a head can't be put on another body. Keys brought into another installation whose 4-byte file number already exists there sit in `<number>.<part>.a` and `.b` in the same layout.

## What the reference program covers

Every type in a key and in a row, arrays and JSON, the key of each tree except `block`, the head of a value with its checksum, groups, filling and quiet marks, the head of a log file, `lane.a` and `reached`. It has a reader that takes every record of version 0 apart, 1 to 5 and 9 to 29, and refuses what doesn't fit this page. The cases have 110 groups it must refuse and 25 that look odd and are right. Its xxh3 gives the same results as the Rust crate `xxhash-rust` 0.8.21 for 1,108 lengths and 4 seeds each.

[spec/recovery_model.py](spec/recovery_model.py) makes random changes to a tenant with branches, branches of branches and imports that wait to be folded, lets it move away and come back, and writes everything as these records. After each step it reads every row and index entry of every branch and compares them with a plain list. Now and then it throws away all index entries and makes them again from the rows. At the end it makes each tree again from every earlier point with nothing but the bytes. With `broken` it leaves out one rule at a time and shows that this is noticed.

[spec/restore_model.py](spec/restore_model.py) restores a lane with two tenants again and again, so that its log holds earlier restores or parts of them. The program ends at random points, with each tree at any place the rules allow. No tenant opens with an entry missing or one too many, and no line is needed whose key is gone. It also runs with one rule left out at a time and notices each.

[spec/check_readable.py](spec/check_readable.py) checks that every tree, table and kind of record has its line in the list of what may be readable.

[spec/erasure_model.py](spec/erasure_model.py) goes through an erasure while rows are deleted and changed in a tenant and a branch, ends the program anywhere, and checks that every store opens, that every row is found, and that no name is left. [spec/neighbours_model.py](spec/neighbours_model.py) checks that a change to a list is noticed when only the rows beside it are kept. Both leave out their rules one at a time as well. They're small models without bytes.

Not covered: records 6 to 8, what an entry of a row holds, the contents of `at`, the inside of a sealed line, unique values, links and clashes in the recovery model, waiting imports and reads at older moments in the erasure model, merging files down to the last level, the key files (they were tested in a program of their own), and the records of later phases. Each of those gets its reference code and cases before the piece that builds it starts.

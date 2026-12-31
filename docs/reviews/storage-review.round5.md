# Storage review, round 5 (30 December 2026), level Deep

Checked: the frozen copy `storage-r5`. Nothing in it was changed. Tests are in `storage-review-tests/round5/`. **Ran** means a small program of mine, which models the text or calls your programs. **Read** means text against text.

**Result: 6 findings that somebody would run into (1 high, 4 medium, 1 low with several parts).** All of them can be fixed with a few sentences and a few lines of the reader. The list, the five steps and the marks hold as a design.

## Findings

### 1. High. A delete during an erasure can leave a lane that won't open again (claim 5). Ran
`storage-pages.md`, step 1: lines that only take something away "are still written, sealed with it, until the key goes". Step 3 makes the trees durable only "past these deletions", the ones of step 2, and then says "After that nobody needs a sealed line about this person again". `format.md`, "Opening after a crash", says the same.

- **Steps:** Ann is being erased. Step 3 has flushed every tree up to LSN 10. Before step 4, somebody deletes Ann's row. LSN 12 takes her entry out of `index`, sealed with her key. The key goes. The program is killed before `index` is flushed again. At the opening `index` starts at 10 and needs line 12. Its key is gone, "a missing key is damage", and the lane refuses to open. The same goes for each second store.
- **Test:** `window.py`: 4,108 of 20,000 random runs end with a lane that can't open. With either fix below it's 0.
- **Fix:** no sealed line with this key is written once step 2 is done, because its entries are gone by then. A delete then only removes the row. Or: the lanes confirm a second time that nobody writes such a line any more, and step 3 flushes past the last one.
- **In a branch (read):** deleting an inherited row there needs an "absent here" (*now* 2) under the entry's key, with the name in it. That isn't "*now* 0 and nothing kept", so step 1 refuses it, though `cases.md` promises "Works, and its entries go too". If it's let through after step 2, the name stays in `index`. Say that this line is left out too.
- **Changing another column (read):** `design.md` says "the rest of the row can still be edited". If the row has an index over name and city, changing the city makes a new entry with the name while the key still exists. Say that from step 1 on the name counts as empty for new entries.

### 2. Medium. A tenant that moved leaves the name in the old lane's files (claim 4). Read
Step 5 doesn't say in which lanes. Step 3 names "the lane" and its second stores.

- **Steps:** a tenant moves from lane A to lane B on Monday. A gets record 22. `format.md`, "Dropping a range": the engine "removes only files that lie in the range as a whole", a file fresh from memory never does, and the rest "is cleaned by ordinary deletes". Ann is erased on Tuesday, in B. Nobody merges A's files, so her name can stay there with no date on the receipt. The same goes for A's second stores, and for the lane of its own in which a single tenant is restored before it moves in. `cases.md` promises the opposite ("a tenant that moved").
- **Fix:** step 5 covers every lane that had the tenant and hasn't been merged down since, with its second stores. Or a lane that a tenant leaves is always merged down within the same 7 days, and an erasure names that day too.

### 3. Medium. A column marked as personal later: the change misses places, and the date is too early (claim 4). Read
The change goes "through rows, `past`, branches and waiting layers", then "`row` and `past` are merged down". The receipt names the day the last log file and backup "from before" is gone. Missing are:

- **`brought`.** It holds old transactions "as they stood in the old lane's log". Steps: Ann's name is written in the open on day 0. The column is marked and sealed on day 1. The tenant moves on day 2. The new lane's log now has the old transaction as an open `brought` line of record 26, in a log file and backups from *after* the change. The receipt's date doesn't cover those, nor `brought`'s own table files.
- **`block` under a table's number.** Packed readings hold the column in the open, with lowest and highest value. For a time series that's most of the data, and it's in the backups.
- **Bounds already kept in `seen_range` and `relied`.** They were allowed while the column wasn't personal.
- **Open copies** in `clash`, `to_decide` and the answers in `once`, which "keep the flags they had".
- **The content of a stored file** whose column becomes personal. It was stored without a file key.
- **Fix:** name all of these in that bullet, merge `block`, `brought` and `once` down as well, and seal the old transactions in `brought` or let a move wait until none from before is left. The date counts from the last file that got such a line.

### 4. Medium. A sealed column that's nobody's is readable in the log and in every backup (claims 2 and 3). Read
`storage-pages.md` allows sealing a column that isn't personal, with the tenant's key. `design.md` says that Lotaki seals "personal ones and any other you choose". But every rule in the list goes by "personal":

- `row`: only "Personal columns" are sealed, and "values of columns you didn't mark as personal" may stand in the open everywhere. That contradicts the bullet itself.
- Record 26 leaves "entries that no personal column goes into" in the open. With an index on a sealed `salary`, each salary is readable in the log and in the backed-up log. The page says that worked-out entries stand "in the table files of their own lane and nowhere else".
- `block` keeps the lowest and highest value "for each column that isn't personal", and that's in the backup too. `seen_range`, `relied` and `clash` have the same gap.
- **Fix:** say "sealed column" where it now says "personal column" in these places, and seal such lines with the tenant's key.

### 5. Medium. The neighbouring rows miss a change in an index over an array (claim 7). Ran
`storage-core-plan.md`: "An index on an array has one entry per item." So a row stands in several places, and a row key with an LSN doesn't say which one is meant.

- **Steps:** a person's nicknames are an array with an index. The list from 1 to 3 finds nothing. Both neighbours are kept as row 5, which stands at 0 and at 6. Later row 4 comes in at 1. The check looks up row 5, takes the same place for both, reads an empty range and reports no change.
- **Test:** `neighbours.py`: with one entry for each row 0 of 60,000 were missed. With one for each item 456 were, or 414 if the last place is taken.
- **Fix:** keep the number of the item as well. Or: if a neighbour has more than one entry in this index, the range counts as changed as soon as anything in the table changes.

### 6. Low. The check, the reader and the page don't agree everywhere (claims 2 and 8). Ran

**a) `check_readable.py` doesn't look at files and copies.** The page says it "fails if one of them has no line here", after naming "every file and every copy". `readable.py`: with a new file added to the lane's table in `format.md`, or the line for backups, table files, access log files, temporary files or the second store taken out, it still passes. Without a line today: the content of stored files and their backup, the list of erased key IDs, the highest numbers next to the backups, and the offline copy on a device (piece 5.14). Fix: compare the file tables too, keep a list of copies by hand, and say what the program doesn't check.

**b) The reader accepts what the page forbids** (`strict5.py`):
- LSN 0 in records 10 and 24, though "an LSN in a record is at least 1".
- A list of timelines that's empty, whose last one is closed, or with two open ones, in record 17 and in `meta`, though "the last one is open".
- A line for `row` with a row key of 3,000 bytes. The limit is 1,024, and record 2 refuses it.
- A fingerprint of 20 bytes in a key of `once`, which has 16.
- An open line that names tenant 20 and has a key of tenant 21, when the commit names both. An opening goes by the name, so it would leave the wrong line alone.

**c) It refuses what the page allows:** record 21 with its key IDs not in ascending order. The page gives an order for record 26 only. A writer built from the page would make a log that the reader calls damaged. Say it for 21 too.

**d) Not forbidden, but worth a rule:** a branch that starts above its own transaction, a last LSN in `meta` or a transaction in `brought` above this one.

## Claim by claim

| | Verdict |
|---|---|
| 1 | Held for 5 of the 8, see below. The other three left something open |
| 2 | Broken: findings 4 and 6a. For trees, tables and kinds of records the program does notice a missing line |
| 3 | Broken for sealed columns that are nobody's (4). No line lets a personal value out |
| 4 | Broken after a move (2) and for a column marked later (3). Held for writes under way, history, waiting imports, backups and temporary files, as far as reading goes. A delete in a branch is open (1) |
| 5 | Broken in the window between steps 3 and 4 (1), in both stores |
| 6 | Held. My changes to `restore_model.py` that broke a rule were noticed. One thing to say: a tenant that exists only in the restored part of the log, and not in the backup's tables, needs a mark too |
| 7 | Held for one entry per row: phantoms, deleted neighbours, an empty table, history or none. Broken for arrays (5). Descending order, several columns, unique indexes and branches I only read. They change the order and not the rule |
| 8 | Broken in small things (6b, 6c). Everything from rounds 3 and 4 is refused |
| 9 | Held. Of my own changes, 4 to `restore_model.py` and 6 to `recovery_model.py`, all were noticed. The slowest one, no line in `past_order` for old entries that are made again, took until run 72, so runs with fewer than 100 say little. I didn't run your left-out rules of `recovery_model.py`. Neither model has erasures, second stores or neighbours in it, and the page doesn't say so under "Not covered" |
| 10 | Nothing found beyond finding 1, where "still written until the key goes" breaks the older "opening never needs a missing key" |

## The 8 findings of round 4

| | |
|---|---|
| 1 Fast totals in backups | Closed. Also in shared blocks |
| 2 Bounds of lists | Closed for ordinary indexes. For arrays see 5 |
| 3 Second stores, copies of values, column marked later | The first two are closed. The third is open in part, see 3 |
| 4 Earlier record 29, lost line, whose mark | Closed |
| 5 LSNs of a second store | Closed, it makes nothing again |
| 6 "Absent here" | Closed, on the page and in the model |
| 7 Strict reader | Every example is refused. New ones are in 6 |
| 8 The erasure's own lines | Closed as such, but the answer opened finding 1 |

## What really harms, and what's wording
- **Harms if it's built as written:** 1 (a lane that won't open), 2, 3 and 4 (readable values that the receipt or the page denies), 5 (an agent isn't told of a change).
- **Small:** 6. For 6c the page and the reader only have to agree.

## Ran, read, not tried
- **Ran:** `window.py` (20,000), `neighbours.py` (3 times 60,000), `readable.py`, `strict5.py`, round 4's `strict.py` on the new reader (its last part no longer fits the new list), `mutants5.py`, `check_readable.py`, `restore_model.py` (1,500 lanes, all five rules noticed), `recovery_model.py` (40 runs from seed 5000, no mistake).
- **Only read:** findings 2, 3 and 4, and everything about access log files, plugins' own files and key files.
- **Not tried:** the merge to the last level in the real engine and what it costs, a crash in the middle of such a merge, and the full `format_reference.py check`, which was still running on your side.
- This was the last round the rules allow. The answers to these findings will be unchecked unless the owner decides otherwise, and 1 to 5 are about stored data and privacy.

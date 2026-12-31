# Storage review, round 3

Level Deep. Reviewed: the frozen copy `storage-r3`, the `lsm-tree` patch with its report, and the third version of `briefs/1.2.md` in `briefs-r3`. My tests are in `storage-review-tests/round3/`.

**Result: not done, but much closer.** The new records are a real improvement. With one rule changed, my own model could make every tree again from any point. The patch does what it says. Seven findings would really harm the engine or somebody's privacy if they were built as written. The last three are about the test programs and wording.

## Would harm the engine or people

### 1. High. A crash can bring back a wrong row where an import is waiting to be folded
Claims 1 and 2. **Run on a model:** `rebuild3.py page`.

A record with only the changed columns is allowed "only if this very key held a value of kind 1. It's in the same tree, so it's there." Now an import that was revealed but isn't folded lies on top of the tenant's own row. Both keys hold a value of kind 1, and the one that counts is the layer's. Somebody adds 1 to a counter. The record has the counter and nothing else. After a crash, it's put on the tenant's own old row, so every other column goes back to before the import. Nothing notices, since each value has a right checksum.

28 of 200 random runs came back wrong. With the rule changed as below, 0 of 250, and 0 of 250 more with many layers and branches.

Record 5 has this at any size, record 3 for parts over 8 KB. The page says that the recovery model leaves this case out.

Way out: "They're allowed only if the value that counted until now stood under this very key." An edit on top of a waiting layer is always whole.

### 2. High. After an ordinary crash, an entry sealed with a key list can't be opened
Claims 2 and 8. **Read only.**

An index entry of a row that belongs to several people is sealed with a key list. The log holds only the list's number. The list itself is a row, `key_list: tenant, number`, in the tree `row`.

- If `index` is behind and `row` is ahead, the `Reader` has to look in `row`. The brief forbids that: "If not, leave it alone, reading included."
- Even if it were allowed, `row` shows a later state. A list that has been removed since is gone.
- Which tree a sealed line is for stands inside the seal. So the `Reader` can't ask `needs` before it has opened the line.

This contradicts "Nothing has to be looked up to repeat a transaction". Such a lane would call it damage and refuse.

Way out: in the log, put the key IDs themselves in front of the sealed bytes, and the tree's number too. The IDs are no secret.

### 3. High. If a restore is interrupted, rows can stay hidden for good
Claim 6. **Run on a model:** `restore.py`. The two points at the end are read.

Entries with an erased key are passed over, and "if any entry was passed over, the tenant isn't open yet". Nothing says that this is written down. While the log is repeated, tables are flushed and their points move on. If the program ends before the entries are made again, the next opening repeats nothing, passes over nothing, and opens the tenant. Rows that others share with the erased person are missing from every list on that index, and nobody is told.

- **Which LSN do the new entries carry?** The page doesn't say. If it's the LSN of the repair, a branch from before finds the row but not its index entry.
- **Which moment stands in `past_order`?** The same page says that "nobody can work out later which moment needed it", and here it has to be worked out later. It can be, from the branches that are still alive. Then say so.

Way out: write a durable "not open, make entries again" for the tenant before the first entry is passed over, and take it away in the transaction that finishes. New entries carry the LSN of the row version they come from.

### 4. High. Two more places where personal values stay readable in the log
Claim 6. **Run with the reference program:** `privacy.py`.

- **Record 15,** "Layer folded up to here", names the last key in the open. For the index on a name, that key contains the name. Folding an import of customers writes such records as it goes.
- **Record 5** has what was given and the result as plain bytes, with no flag as a column has. Appending to a personal text puts the whole text into the log. I found no page that refuses combining on a personal column. After a crash, the column would also come back without its seal.

Both survive an erasure and are in every backup.

Way out: seal the key in record 15 like the entry it names, or name the place by a hash or a count. In record 5, write both values as a column with its flag, or refuse combining on personal columns.

### 5. Medium. An import into a branch can't always be folded
Claims 4 and 8. **Run:** `fold3.py`.

An import in a branch covers a row that the branch had only inherited. Folding it files "inherited until now" under the reveal, for example 5. The page also says that for this kind "the LSN it carries is this transaction's", for example 28. The reference reader refuses a value that's filed under a lower LSN than it carries. It also refuses the other choice, 5. So no valid record exists. A strict `Reader` would refuse it before it's written, and the layer would wait for ever.

Way out: this kind always carries the LSN it's filed under.

### 6. Medium. A dropped range can disappear without a record of it
Claims 1 and 8. **Read only.**

"The tree is flushed before any file goes" protects what came before the drop. Nothing says that record 22 itself has to be flushed before the files go. With `soon`, the power can fail in between. Then the files are gone, the log has never heard of it, and the index still names the rows. The prototype does flush the log first, so only the text has the gap.

Way out: "Record 22 is flushed first. Then the tree, up to just before it. Then the files go."

### 7. Medium. Nothing says that the log has to reach far enough back
Claim 5. **Read,** in the page and the prototype.

"Where the log has to reach" only looks at the end. If a tree is older than the oldest log file, everything in between is missing. That happens with a table folder from an older copy, or one whose `current` was lost, which the engine then starts empty. The prototype has the check ("the tables end at ..., but the log starts at ..."). A builder who follows the page wouldn't.

Way out: add it as a rule: the oldest log file has to start no later than right after the lowest point of any tree. A tree without a point counts as 0.

## Tests and wording

### 8. Medium. The reference reader accepts much that the page forbids
Claim 4. **Run:** `second3.py`. This matters because the Rust reader is checked against it.

Accepted, and plainly forbidden by the page:

- kind 3 in `row`, kind 4 in `index`, kind 4 in *kept*
- contents in an index entry or in a line for `past_order`
- a record 2 whose contents are no row part, and the same for the old columns of record 3
- record 3 or 5 with only the changed columns although *kept* says "inherited until now"
- a combine on column 70,000, and a key of 5,000 bytes
- a second record for the same key that has something in *kept* too

It also accepts some things the page doesn't mention, such as a value with LSN 0, or a note to this transaction although *kept* is empty.

### 9. Medium. What `recovery_model.py` can't notice
Claim 3. **Run:** `mutants.py`. It does test what it's named for: each of its six `broken` rules is noticed. But I put eight mistakes into its writer, and six weren't noticed in 150 runs each:

- `past_order` names a wrong moment
- the note points one too low
- old values are never cleaned
- a branch's first write keeps no "inherited until now"
- a branch deletes an index entry where it has to hide the parent's
- an import writes no index entries

The reason: it compares each tree with its own writer, and reads only rows, once at the end. Its head says that "reading each branch and moment is compared with a plain list". That list, `seen`, is filled and never read. In 100 runs, *kept* never had two entries. There's no branch of a branch, no second layer and no tenant that comes back.

Way out: read rows and index entries of every branch after each step, and follow the notes while reading. `rebuild3.py` does the first and can be used.

### 10. Low. Wording
**Read.**

- "If a list ... is missing, the lane refuses" and "the readable one counts, and the other is written again". Say that one lost list is replaced.
- "In a folder with its final name, everything has to be there." `spare` is in that table and may be missing.
- The brief wants `tenants` in rising order. Record 1 has no order on the page, so two people can write different bytes.
- "An opening deletes no folder but one that ends in `.new`" is right for folders. The engine itself does delete table files that `current` doesn't name. So rule 24, "An opening never deletes tables", needs that exception.

## The claims

| | Verdict |
|---|---|
| 1. All 14 closed | **Mostly.** See the table below |
| 2. Every tree from the log alone | **No,** because of 1 and 2. **Everything else I tried held:** two and more layers, a branch of a branch, leaving and returning, several records for one key, delete and new insert, and cleaning between new branches |
| 3. The recovery model tests that | **In part** (9) |
| 4. Same bytes, strict reader | **The bytes: yes.** I wrote the sample group again from the page alone and got the same. **The reader: no** (8), and one case has no valid record (5) |
| 5. Making a lane, missing files | **Held on paper** for each step of making one: a crash leaves either a `.new` folder without data or a whole lane. Missing: 7 |
| 6. Personal values | **No:** 2, 3 and 4 |
| 7. The patch | **Held** |
| 8. No rule breaks another | **No:** 2, 5 and the list in 10. I found nothing else in the new brief that breaks the page, record 28 and trimming included |

## The findings of round 2

| | |
|---|---|
| 1, 8, 9, 10, 11, 12, 14 | Closed in the text. Rules 23 to 26 aren't built, and the page says so |
| 2 Restore past an erasure | Partly: 3 |
| 3 Names in `past_order` | Closed there. Two other places: 4 |
| 4 First write in a branch | Closed. The same mistake with a waiting layer: 1 |
| 5 Folded values | Closed for a tenant, open for a branch: 5 |
| 6 The note | Closed |
| 7 Dropped range | Closed for what came before the drop. New: 6 |
| 13 Different bytes | Closed, except the order of tenants |

From round 1, only finding 1 (personal entries in the log) is still open, through 2, 3 and 4 here.

## The patch

**Run:** my own test, `patch_test.rs`, on the crate with and without it. A change fails after its version file is written, `current` then names that file, and a merge follows. With the patch, the merge is refused and the file stays as it was. Without it, that check fails. 180 flushes, merges and dropped ranges from three threads on a healthy tree: none refused.

**Read:** every change of the list after a tree is made goes through the patched function, under the lock that's held anyway. The flag is set just before the first write and taken back only after the last flush. A mistake before that doesn't stop the tree. I found nothing that deletes the new or the old table files after a failure. A failure before `current` is touched also stops the tree. That's cautious, and it fits rule 10.

I looked for a reason why it would fail one of the runs that are still open, and found none.

## What I ran, and what I didn't

- **Run:** the models above, the reference program's cases (all the same as the files), `recovery_model.py` as it is, my patch test. The machine's load was between 390 and 480.
- **Only read:** findings 2, 6, 7 and 10, and the author's results for the patch.
- **Not run:** the crate's own unit tests. They didn't compile here, because some crates they need are missing. Nothing was run on the prototype this time, since it hasn't changed. No real power cut, no Linux.
- **What my model leaves out:** several staged writes to one key in one layer, clashes with a waiting import, unique values, links, clean-up in a second thread, and the removal of a range's files before the point moves.

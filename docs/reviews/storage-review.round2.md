# Storage review, round 2

Level Deep. Reviewed: the frozen copy `storage-r2`, and after that the change to `format.md` in `briefs-r2` (*before*, records 2 to 5 and 26). My tests are in `storage-review-tests/round2/`.

**Result: not done.** The engine itself held up well. What breaks is mostly in the text: five serious problems, three of them in how the new records rebuild the trees.

The machine had a load of 90 to 130, so some runs are smaller than I wanted. What didn't finish is listed at the end.

## Findings, most serious first

### 1. High. A lane whose small files are gone throws away its full tables without a word
Claims 4 and 5. **Run:** `only_the_tables_are_left`, `damage_in_several_files`.

1,000 rows, saved and in the tables. Then the list of files, `reached` and the log go missing. Only `tables/` is left, as after a copy that stopped or a cleanup by hand. The lane opens at LSN 0 with 0 rows, and the tables are deleted from the disk. The same happens if the log is there but is empty or has only its head.

Cause: `Lane::open_` takes "no list, no group, no readable `reached`" for a start that never finished, and removes the folder with the tables. It never looks whether a table has a point above 0.

The pages have the opposite gap. They have no rule for making a lane at all. `format.md` says "If neither can be read, the lane refuses to open", so a power cut while a lane is being made leaves a folder that can never be opened. A builder will solve that alone, and probably as the prototype did.

Way out: write down the order for making a lane. Say that an unfinished start is only one where no tree has a point or any entry. Never delete tables at opening, refuse instead.

### 2. High. After a restore, the log holds entries that nobody can read, and the page calls that damage
Finding 1 of round 1, reopened. **Read only.**

`format.md`: "So opening never needs an entry it can't read any more, and one that it does find is damage." That's true for a crash. A restore repeats the log from an older state, and takes the newest list of erased keys. So every restore that goes past an erasure meets sealed entries (record 26, kinds 2 and 3) whose key is gone, and refuses. The same goes for the second store built from the log (piece 1.21). With a key list, one erased person also makes entries of other people's rows unreadable.

Way out: an entry whose key is on the erased list is skipped, since the erasure removed it from the trees anyway. Only a key that's missing for another reason is an error. Say what happens to a row's entry under a key list, because that row still exists and may need its index entry.

### 3. High. An erased person's name stays readable in the log through `past_order`
Finding 1 of round 1, second hole. **Run:** `refbefore.py`, with the reference program.

An index entry made from a personal column is sealed in record 26. Its line in `past_order` isn't. The page says "That goes for index entries, unique values with their fingerprints, links and a plugin's entries", and the new text says that an entry in `past_order` does have a record of its own. The key of that line contains the whole old index key, so the name. The reference program writes `Ann Example` in plain bytes. It stays in the log and every backup of it after the erasure.

Way out: name `past_order` and `past` in that sentence, and test for the bytes with a branch open.

### 4. High. The new records can't rebuild a branch's first write to an inherited row
The change in `briefs-r2`. **Run on a model:** `rebuild.py`, cases 1 and 2.

"Only the changed columns of a part over 8 KB need the part as it was, and that's in the same tree, so it's there." Two things are wrong with that:

- Record 5 (combine) needs the old part too, at any size. It only has the one column and its result.
- In a branch that had only inherited the row, the branch's own key holds nothing. The part belongs to the parent, as it was when the branch started. If the parent has changed it since, that value is in `past`, which is another tree at another point.

So a branch that adds 1 to a counter, or changes one column of a big part, can't be repeated from its records: 6 of 9 pairs of points fail, which is every one where `row` is behind the write.

Way out: if *before* is 1, the record always holds the whole new part. The same for the first write in a layer. Correct the sentence.

### 5. High. A folded import files old values under the wrong LSN, and a branch reads a wrong row
The change in `briefs-r2`. **Run on a model:** `rebuild.py`, case 6, and `fold.py`.

`storage-core-plan.md` says that folding puts replaced values into `past` "as replaced at 300", the reveal. `format.md` now says an entry in `past` goes "under the key with this transaction's LSN", which is the fold at 350. Take a branch that started at 320, and a later change of the row at 400. It looks for the first entry above 320, finds the one at 350, and gets the value from before the import. It should see the import.

The value has the same kind of contradiction. The plan treats it "as written at 300", and `format.md` says it "keeps the LSN it had". That's 120, when it was staged, so a branch from 250 would see an import that was revealed at 300.

Way out: say that a folded value carries the reveal's LSN, and give record 26 a field for the LSN under which the old value is filed.

### 6. Medium. The note about where the older value lies gets lost
The change in `briefs-r2`. **Run on a model:** `rebuild.py`, cases 3 and 4.

- **A tenant arrives.** Its values bring their note (the field with 128) and entries in `past`. Record 26 has a place for the kind and the LSN, and none for that note. The value rebuilt from the log lacks it.
- **Delete, then insert again.** *Before* is 0, "nothing", so there's no old note to follow. But `past` still has the value from the delete, and the head is defined as "under which LSN the newest saved older value of this key lies in `past`".

A reader that trusts a missing note tells a branch that the row wasn't there. One that always looks anyway is right but slow. And two stores with the same contents no longer have the same bytes, which the page promises.

Way out: add the note to record 26 and to *before* 0, or say that a missing note proves nothing.

### 7. Medium. After a dropped range, a record can need a row that's already gone
The change in `briefs-r2`. **Run on a model** (`rebuild.py`, case 5), order of steps **read** in `drop_range`.

The engine removes the files of a range at once. The tree's point moves later. If an add or a change to a big part came shortly before, and then the program ends, opening repeats that record and the row isn't there. The page says it always is. The prototype can't show this, since it only writes whole rows.

Way out: move the point past the range first, or say that a missing row is right if a later record 22 covers it.

### 8. Medium. After a kill, `reached` breaks its own rule
Claims 4 and 5. **Run:** `killed_then_opened_then_the_power_goes`.

The page: "Nothing is ever written into the block that was flushed last", and "an opening write and flush both". After a kill, the newer block was only written. If it matches the end of the log, the code flushes nothing and takes that block for the flushed one. The next save then goes into the block that really was flushed last. Until the next flush, neither block is safe. If a power cut spoils both, a lane with a whole log refuses to open: "both blocks of `reached` are damaged".

I kept the flushing thread back to hold that moment still. Normally it lasts up to a second after opening.

Way out: flush the file at every opening, as the page says. There's also no repair described for a lane whose log is whole and whose `reached` is gone. Both blocks are in one 8 KB file.

### 9. Medium. One tenant can use up a lane's numbers for everybody
Claim 7. **Run:** `very_high_numbers`.

The prototype doesn't have the limit, as its report says. A tenant arriving with LSN 2^48 - 2 left the lane at 2^48, and it went on writing. With the limit built as written, that lane would refuse every write of every tenant from then on. No page limits how far an arrival may raise the counter.

Way out: refuse an arrival that raises the counter by more than a set amount, and check it before the first row is copied.

### 10. Medium. Record 27 may go backwards
Claim 6. **Run:** `a_jump_back`.

A record 27 that says 3 after LSN 6 is accepted, and the next write gets LSN 3 again. The reference program accepts it too. The page has no rule. It takes a bug or a crafted log to get there, but opening is where it should be noticed.

Way out: "The number is above the last LSN and below 2 to the 48th. Anything else is damage."

### 11. Medium. Rule 23 isn't in the prototype, and the page says it is
Claim 9. **Run:** `the_feed_shows_what_is_not_flushed`.

"The prototype has all of them." With LSN 1 flushed and LSN 2 not, its reader hands out both, and `at` answers for 2. Rule 23 says nobody outside is told about a group that isn't flushed.

### 12. Low. An older `reached` hides a missing end
Claim 4. **Run:** `an_older_reached`. A lane at 1,005 whose log ends at 502 refuses, rightly. With a `reached` from an older copy of the same lane, it opens at 502 without a word. Somebody whose lane refuses may do exactly that. The page doesn't name this case.

### 13. Low. Places where two people would still write different bytes
Claim 8. **Run** unless it says read.

- **Changed columns in record 3** are "in the form of a row part". Part 0 starts with the row's version, and the reference leaves it out.
- **JSON decimals:** the reference also refuses more than 38 places after the point. The page only limits the digits. 602 of 30,000 random numbers came out differently, for example `8589623829247211e-43`.
- **JSON depth:** 101 nested empty lists pass in the reference. Counting the lists, the page allows 100.
- **An entry in `past` for "inherited until now"** needs an LSN in its head. *Before* 1 has none, and the page doesn't say which.
- **Two changes to one part in one transaction,** such as two adds: the page doesn't say that only the first may be marked as kept. If both are, the second overwrites the first in `past` (`rebuild.py`, case 7).
- ***Before* 4,** nothing but kept, is accepted by the reference and has no meaning on the page.
- **Read:** contents of filling must be zeros in the reference, and the page doesn't say so. It doesn't say what happens with fewer than 56 bytes left in a block, or which LSN record 27 itself takes.
- **Read:** the page says the reference covers records 9, 25 and 28. It doesn't. There are no cases for `meta`, `unique`, `at`, `brought` and `once` either. Its reader doesn't look inside records 2 to 5 and 26.
- **Read:** no record says that old values were cleaned out of `past`. If `past_order` is ahead of `past` after a crash, cleaned values would come back with no line left to free them. Say how that's logged.

### 14. Low. Two gaps in the list of files
**Read.** `lane.a` holds the timeline, and nothing says what counts if a crash falls between writing it and record 28. The uncertain time of `reached` is "the last second", and the report itself says it's a second plus one flush, which took up to 944 ms.

## The claims

| | Verdict |
|---|---|
| 1. All 14 findings closed | **No.** 10 are, 1 isn't, 3 are partly |
| 2. Reads that hold files | **Held.** 272,258 looks from 6 threads beside flushes, merges and 22 dropped ranges, none wrong. With the pins left out, 50 of 35,415 were wrong, so the test can see it. Files nobody held were gone, also after a kill |
| 3. No stored value stops a lane | **Held** in what I ran and read |
| 4. No flushed save goes silently | **No.** Findings 1 and 12. The other silent cases I found are ones the page names |
| 5. The proofs never refuse a healthy lane | **No.** Finding 8, and a creation cut short (1) |
| 6. The list keeps skipped numbers | **Held** in the author's tests that I reran. The order for `lane.a` and `lane.b` held on paper: 33 states, 0 wrong. Three wrong orders were noticed. Finding 10 |
| 7. Adding 2 to the 48th | **Held** for the order of entries. The limit isn't built, and one arrival can use it up (9) |
| 8. The same bytes from the page alone | **Nearly.** 270 keys, 259 cells, 20,000 random ones, groups, `lane.a` and `reached` were the same. The exceptions are in 13 |
| 9. Numbers match the report | **Yes,** every number I checked. One claim doesn't: rule 23 (11) |
| 10. All rules on the pages, all tested | **No.** Missing: making a lane, restoring past an erasure, a jump backwards, how far an arrival may jump. No piece names sealed entries at opening |

**The new change, in one line:** trees can be rebuilt from the records for ordinary inserts, updates, adds and deletes (36 pairs of points, all right). They can't for a branch's first write (4), a fold (5), an arrival or an insert after a delete (6), or a dropped range (7).

## The findings of round 1

| | |
|---|---|
| 1 Index entries readable after erasure | **Open:** findings 2 and 3 |
| 2 Overlapping reads grow tables | Closed, rerun: with 1, 3 and 10 reads the table stays level, at most 1.3, 1.8 and 3.8 MB |
| 3 A crafted value stops a lane | Closed, rerun |
| 4 Missing end of the newest file | Partly: findings 1, 8 and 12 |
| 5 Recovery rule 2 | Closed, rerun |
| 6 Tenant move | Partly: findings 6 and 9 |
| 7 Format ambiguous | Partly: finding 13 |
| 8 Pages don't match | Closed, read |
| 9 Unfair memory comparison | Closed, the claim is gone |
| 10 Three rules missing | Closed, read |
| 11 Last save unprotected after opening | Closed, rerun |
| 12 "Failed" can mean "saved" | Closed, rerun |
| 13 Order of piece 1.6 | Closed, read |
| 14 Dropped range under running reads | Closed in the engine, rerun. Finding 7 is new |

## The idea for `lsm-tree`

**Read only.** It holds as worded. Every change to the list of files goes through one function, `upgrade_version_with_seqno`, and a merge that's already running passes it too. So the stop has to be checked there, under the lock that's already held. A failed merge doesn't delete the files it made, so the list that `current` names stays whole.

## Run, not finished, not tried

- **Run:** the author's `format` tests (3) and 11 of 13 `round2` tests, all right. The random test with 6 seeds of my own and no threads: 78 cuts, 39 dropped ranges, 32 returning tenants, all right. I turned flushes off for speed there, which changes nothing in a simulated cut. My own 8 engine tests, the second encoder, two models.
- **Not finished:** the random test with threads, the comparison without the pins in the overlapping reads, and the end of the `review` tests (`power_cuts_with_held_moments`). I stopped my own runs after a long wait. Of the damage in several files, 3 of 5 scripts ran.
- **Not tried:** a real power cut, Linux, and the patch itself.

# Storage review, round 4

Level Deep. Reviewed: the frozen copy `storage-r4`, compared with `bak90/docs`, and then the new answers about marks and skipped numbers in `briefs-r6/docs/format.md`. My tests are in `storage-review-tests/round4/`.

**Claim 1 fails again.** The log records are closed now: every value and every index entry in records 2 to 5 and 26 has a place where it's sealed. But personal values still stay readable in three places outside of those records: column blocks in backups, the bounds of long lists, and the entries of a second store (findings 1 to 3). The fixes for these three don't change the file format.

**The marks are better in `briefs-r6`, and two holes are left** (finding 4). The larger one: restoring a lane from a backup older than an earlier restore opens the tenant with its entries missing. It takes no crash.

Nothing is built, so no real data is at risk. "Would harm" means: if somebody builds what the pages say.

## Would harm people: claim 1

### 1. High. A backup holds readable personal values in the blocks of fast totals
**Read.** The pages contradict each other:

- `storage-pages.md`, Fast totals: these are "`block` as well, under an index number", "never logged", and at an erasure "blocks with readable values of theirs are rewritten". So they hold readable personal values.
- `format.md`: "A backup has no `unique`, `index`, `link` and `plugin`". `block` isn't in that list, and neither is what `past` holds of old blocks.
- `design.md` says that a backup has "nothing to clean".

A backup from before the erasure therefore keeps, for example, a column of salaries in the open. Rewriting the lane's own blocks doesn't reach it. After a restore the old blocks are back too, with the erased person in every total, because nothing says that they're built again.

Totals have the same problem without any column. A total over one person is that person's value, and two backups, one from before the erasure and one from after, differ by exactly that value.

For time series, a block keeps "for each column the lowest and highest value". In a block that several sources share, only the single values are sealed. The lowest and highest are somebody's real value, and the page doesn't say that they're left out.

Way out: a backup leaves out `block` under index numbers and what `past` holds for it. They're built again from the rows, before the tenant opens. In a shared block, personal columns have no lowest and highest value.

### 2. Medium. The bounds of a list over more than 100 people can stay readable
**Read.** `storage-pages.md`: the column with the bounds "takes the keys of the people whose rows they name or found, up to 100 people".

A branch with `track_reads`, or a rule that an import runs, lists 5,000 customers by name. The bounds are two names. The page doesn't say which 100 people count, or that the two in the bounds are always among them. If they aren't, erasing one of them leaves the name readable for whoever has the branch's key, in the rows, the log and the backups. A branch can live for years. Agent runs have a rule for this ("above 100 people, values are left out"). Branches and imports have none.

Way out: the people named by the two bounds always count. Above 100 people no bounds are kept, and the read counts as "every row in this table".

### 3. Medium. Nothing removes a readable entry from a second store
**Read.** A second store "never opens a sealed line", and it makes its entries from the rows. An erasure deletes the readable entries in the first store with lines in record 26, and those are sealed. The rows themselves don't change, since only their key goes. So the second store sees record 21 and nothing else, and no page says what it has to do with it. The key's end also waits only for lanes, not for a second store that's behind. The name stays readable in its `index`, `plugin` and `past`.

Way out: record 21 tells every follower to remove the entries of the rows it names, in all branches and layers. The receipt isn't finished until each follower has confirmed it, or lists the ones that haven't.

### Smaller gaps in claim 1

- **Copies of whole values in Lotaki's own tables.** `clash` holds "both versions" of a row, and `to_decide` "a fact that differs, on both days". Either can be a personal column. The four new rules cover keys, bounds, hashes and texts, and not a copied value. `design.md` says in general that everything is sealed. One more rule would do: a copied value keeps its flag and its key. *Mostly wording.*
- **Open fingerprints.** `storage-core-plan.md` says entries are sealed "and so are their fingerprints". But the key of `clash` and record 9 have fingerprints in the open, in the log and in backups. The tenant's key outlives the person, so whoever runs the database can still test a guess such as an email address. Nobody can read them. Say so, or seal them. *Wording, unless the owner wants more.*
- **Marked as personal later.** The page says older values stay in the open in log files and backups "from before". The change that seals them is itself a record 3 with the old columns in plain bytes, and it's written after the marking (**run:** `privacy4.py`). The date on the receipt has to count from the end of the sealing. The page also doesn't say that `past`, branches and waiting layers are sealed again. *Would harm a little: the date would be too early.*

## Would harm the engine

### 4. High. An earlier record 29 takes the new mark away, and the tenant opens with nothing in its lists
Claim 4. **Run:** `restore_more.py`, with the `opening` of the author's own `restore_model.py`.

**What `briefs-r6` closes.** The two mistakes the brief reviewer found are the first two I had found in `storage-r4` with `marks.py`: word for word, 795 of 1,260 crashes ended open and wrong there, and `past` could need a key that's gone. With the new text, `restore_model.py` finds nothing wrong, and neither did I with two tenants in one lane and up to three crashes (60,000 openings). There, waiting for all six trees helps the other tenants too, since the trees belong to the whole lane.

**a. What's left, and it's serious.** Lines are left alone "up to record 29". A lane that was restored once has a record 29 in its log. Restore it again from a snapshot taken before that, together with the log. The old record is repeated, the new marks go, and the lines before it were all skipped.

- The tenant opens with no index entries and no unique values. Lists are empty, and a second person can take the same email address.
- If a line of somebody erased comes after the old record, the lane refuses instead, at every try.

It happens during the restore itself. The author's model misses it because its log never begins with a record 29.

The same goes for a second restore that begins before the first one is finished: whichever record 29 comes first takes away the marks of both. That one I only read.

Way out: each mark carries a number of its own, for example the LSN at which its restore ended, and record 29 names it. A record 29 that names another one does nothing, and lines stay alone up to the right one. I haven't tested this fix.

**b. Medium. What happens between the last entry and record 29 can get lost.** The trees have to be "durable past the last of these entries". If something else is written for the tenant after that and before record 29, such as an erasure that takes an entry away, an opening leaves it alone and then opens the tenant. The entry is back, with the erased person's name in it. 18 of 27 crashes in the model.

Way out: durable past everything before record 29, and nothing for this tenant in between. Then 0 of 8.

**c. Low. Whose line is it?** A mark and record 29 name a tenant. Branches and layers have numbers of their own, and those stand in their entries' keys. For a sealed line, the key can't even be read. Say that the tenants in the commit record decide, that a change in a branch always names its tenant there, and that one mark covers all its branches and layers. *Wording.*

**Skipped numbers:** the answer is right. Record 27 takes an LSN itself, so a point can stand on it, and a file goes only after that. Read, not run.

### 5. Medium. A second store that follows the log can't finish making its entries
Claim 4. **Read.** "Making them again is a chain of transactions of Lotaki's own." Each takes an LSN. A second store that follows the first has no LSN to give: the next number belongs to the next transaction of the first store. So it can't write its own record 29. Either the tenant stays closed for ever, or a record 29 of the first store arrives, from a restore over there, and opens it with everything missing (as in 4a). The new text in `briefs-r6` doesn't change this.

After that, the sealed lines go on arriving and are never opened. `storage-core-plan.md` says that a copy works its entries out from the rows. `format.md` only describes doing that once. A second store of a lane into which one tenant was restored has a third problem: the mark isn't in the log, so it doesn't know that the tenant is closed.

Way out: a follower works its entries out for each transaction as it's repeated, outside of the log, and needs no record for it. Whatever sets a mark in a running lane needs a record of its own.

### 6. Medium. "Absent here" entries aren't mentioned, and branches then show wrong rows
Claim 4. **Run:** `remake.py`, on the author's own recovery model with the entries thrown away and made again.

The page says that an entry carries the LSN of its row version. In a branch or a layer, a row that was changed or deleted also needs entries that hide the parent's. No row version has those as its value, and the page doesn't name them. Without them, 97 of 150 lanes gave wrong lists. With them, 0 of 150, also after 15 more steps. The rest of the rule is right: LSNs, what's filed when, and which moment needs it.

For unique values one key can need both, to hide the parent's owner and to name a new one. Then the new one wins. My test doesn't cover unique values.

Way out: one sentence. "In a branch or a layer, each row version also hides the entries that the row below it has and it doesn't."

### 7. Medium. The reader accepts a range that deletes another tenant's rows
Claim 5. **Run:** `strict.py`. The mistakes from round 3 are all refused now. These are new, and the reader accepts all of them:

| What it accepts | Harm |
|---|---|
| Record 22 of tenant 20 that goes up to table 2,000 of **tenant 21** | Deletes another tenant's rows |
| Record 22 with a name in its bounds, in `index` or `past` | A personal value in the open, which the page rules out |
| Record 26 with a key that starts with eight `FF` | Overwrites a tree's point or a mark |
| A record for tenant 2^64-1 | The same |
| A line for `row` whose contents are no row part, and one for `unique` without a row key | A damaged row goes in with a right checksum |
| "Inherited" in `past` with another LSN than the one it's filed under, or for an index entry | Finding 5 of round 3, by another way in |
| A key of `past` that names no tree | A value nobody can find |
| A record of kind 50, or 27 in the middle of a transaction | Something unknown is skipped without a word |
| A sealed column of 3 bytes | Damage is noticed only when somebody reads it |

The page has its part in the first one. It says that both bounds "begin with that tenant", while the reader and the recovery model use the next tenant's number as the end for "the whole tenant". Allow exactly that number with nothing behind it, or give those bounds a form of their own.

One thing the page allows is refused: the same set of keys twice in one record 26. *Wording.*

### 8. Low. An erasure forbids the very lines it needs
Claim 7. **Read.** First "every lane confirms it will refuse anything else sealed with that key", and then the entries are deleted. In the log, those deletions are lines sealed with that same key. The same goes for an edit of a shared row in between, which has to take away an entry with the old name. Built strictly, the erasure refuses itself. The wrong way out would be to write the line in the open.

Way out: "refuses every new value sealed with that key. Lines that only take something away are still allowed until the key goes."

## Claims

| | Verdict |
|---|---|
| 1. Nothing personal stays readable | **Fails** for backups (1), long lists (2) and second stores (3). The fields of records 1 to 29 themselves hold, read one by one. What's left in the log is the bounds in (2), which are contents of a row, and columns marked later, which the page mentions. |
| 2. All ten closed | Seven are, see below. 3, 5 and 8 aren't completely. |
| 3. Every tree again from the log alone | Holds without a restore, sealed lines included: the IDs and the tree stand in the open, and the key goes only after every tree is past it. After a restore it holds with the text in `briefs-r6`, apart from 4. |
| 4. Marks | **Fails** (4, 5, 6). |
| 5. Strict reader | Fails (7). |
| 6. The recovery model notices last time's mistakes | Holds. All eight are noticed within three runs (`mutants.py`). One new mistake isn't, see below. |
| 7. Rules agree with each other and with brief 1.2 | Not quite: 7 and 8. The brief in `briefs-r6` says what's still needed for marks. It also has the `Reader` check the form of each record before it's written, so the gaps in 7 matter there. |

## The ten findings of round 3

| | |
|---|---|
| 1 Changed columns on top of an import | Closed. The author's model with that rule: 60 new seeds, 10,452 trees, none wrong |
| 2 Key lists in sealed lines | Closed |
| 3 Interrupted restore | Closed for a first restore with `briefs-r6`. Open for a second one, see 4 |
| 4 Records 15 and 5 | Closed. Record 5 was searched for the bytes in `privacy4.py`, 15 was read |
| 5 "Inherited" under the reveal | Closed in *kept*. Still accepted as a line for `past`, see 7 |
| 6 Record 22 is flushed first | Closed |
| 7 The log reaches back to every point | Closed |
| 8 What each tree takes | The cases from last time are closed, others are open, see 7 |
| 9 The recovery model | Closed for last time's mistakes |
| 10 Wording | Closed |

I found nothing from rounds 1 and 2 that came back.

## What was run and what was only read

- **Run:** the reference program writes the same case files again, byte for byte. `recovery_model.py` with 60 new seeds and with `broken`: all nine noticed. `restore_model.py` from `briefs-r6`. My `marks.py`, `restore_more.py`, `remake.py`, `strict.py`, `privacy4.py` and `mutants.py`.
- **Models, not the engine:** `marks.py` and `restore_more.py` have three trees instead of six. `marks.py` takes the sentences of `storage-r4` literally, and next to that the kindest reading I could find.
- **A gap in the author's model:** an edit on top of an import has to keep both old values. I made the writer keep only the newest, and 100 runs didn't notice, because two old values for one key came up once in 60 runs. With more imports and branches in the mix it's noticed in run 2. So change the weights and add it to `broken`. The rule itself held.
- I also let a move forget the notes. Nobody notices, and reading stays right, since a missing note proves nothing. The page still says that they're kept.
- **Only read:** findings 1, 2, 3, 5 and 8, the answer about skipped numbers, brief 1.2, `storage-core-plan.md`, `design.md`, `permissions.md` and `agents.md` as far as they speak about personal values, backups and copies.
- **Not tried:** the inside of a sealed line, record 9, the key files, unique values and links in any recovery model, records of phases 8 to 10, anything on `lsm-tree`. Whether an erasure also removes old names that were deleted earlier but still lie in table files that nobody has merged. `design.md` says that "the files are rewritten" and not which ones. That's worth a test in piece 7.8.

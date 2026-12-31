# Lotaki storage: adversarial review, round 6

Level: Deep. Read: the frozen copy `r6/docs` and `storage-since-r5.diff`. Tests: `storage-review-tests/round6/`, output in `results.txt`. `<ref>` below is a copy of `docs/spec/format_reference.py`.

**Not clean. 10 findings: 2 high, 6 medium, 2 low.** Two are remainders of round 5 (1 and 10), and eight are in the new text. By the owner's rule this goes to them, since no round follows.

The steps for one lane, one name and one person do hold. What breaks is what lies outside `erasure_model.py`: lanes the tenant isn't in, a deleted tenant, a name that changed, several columns in a unique rule, and tenants restored twice.

## Findings

### 1. High. A lane the tenant has left, or is moving to, still needs lines sealed with a key that's gone
*Remainder of findings 1 and 2 of round 5. Claims 1, 2 and 6.*

Step 3 makes trees durable "in the lane and in each second store that belongs to it". A lane the tenant left isn't one of them, and step 1 lets a stopped lane confirm later.

**Steps, old lane:** a customer moves from A to B. `home` names B. A stops before its trees are durable past the customer's sealed lines (the old copy is deleted only after the switch, scale.md 22). Ann is erased in B and the key goes. A opens, a tree needs an old sealed line, and a missing key "is damage" (format.md 230). A refuses for every customer in it. The row in `erasing` is gone by then too, so A finds nothing to confirm.

**Steps, new lane:** Ann is erased in A while B still follows A's log. A finishes steps 2 to 4. B now has to read lines of record 26 whose key is gone, and its own log and trees weren't waited for either. The pages say nothing about an erasure during a move.

**Test:** `lanes.py`, first part. 12,257 of 20,000 made-up stops leave lane A shut, and none if step 3 waits for A. The number only shows that it's easy to hit in the model, not how often it would happen. The new-lane case is steps only.

**Fix:** step 3 waits for every lane, and its second stores, whose log still has a line with the key, during and after a move. Say what a move does while an erasure runs (simplest: one waits for the other). A lane that's lost for good needs a way to be struck off, like a second store. Today only second stores have one.

### 2. High. The tenant's key goes too early when a tenant is deleted
*New text. Claims 1 and 3.*

storage-pages.md 194: "The tenant's key goes when the tenant is deleted, after record 22 for all its trees is flushed." A flushed record says nothing about the trees, and second stores aren't mentioned.

**Steps:** a customer with a sealed salary column is deleted. The record 22s are flushed, the key goes, and the program ends before a tree is durable, or a second store is behind. At the next opening the tree starts from its old point and meets a line sealed with the tenant's key. The lane refuses for all its customers. It's the mistake of round 5's finding 1 with another key.

**Test:** `lanes.py`, second part: 15,961 of 20,000 as written, none with the fix.

**Fix:** the key goes once every tree, in every lane and second store that had the tenant, is durable past the last line sealed with it. The same goes for keys of people in that tenant.

### 3. Medium. A carried note is wrong once two names become the same empty one
*New text. Claim 7.*

Steps 1 and 2 keep each entry's "original LSN and note". The note says where the newest saved older value **of this key** lies (format.md). Without the name, entries that had different keys get the same one, so the newest older value is another.

**Example:** index over name and city, history on. (Ann, Berlin) until LSN 9, (Anna, Berlin) from 11 to 12, (Ann, Berlin) again from 12 with the note 9. After the erasure all three are (empty, Berlin). The newest older one is filed under 12, but the note still says 9. A read as of 11 follows it, finds something that ended at 9, and misses the row. The note passes the check of rule 17, because there is an entry at 9.

**Test:** `names.py`. 0 wrong answers in 40,000 rows before the erasure, 13,477 with notes carried over, 0 with notes worked out again.

**Fix:** keep the LSN and work the note out again for the new key, or leave it out, which makes a reader look in `past`. Say too which entry wins if two of one row get the same key in one transaction (a "hides" and a "there" in a branch, or two names in an array). Brief 1.2 refuses a key named twice.

### 4. Medium. In `unique`, two rows with an empty or erased value do clash
*New text. Claims 7 and 11.*

format.md 224: an empty value "stands as `00`, so two empty values never clash in `unique`". The key in `unique` is tenant, index and values, without a row key. Two rows with `00` therefore have the same key, and that is a clash. Step 2 makes it worse: "An entry over several columns is written again without the name", with no exception for `unique`.

**Steps:** unique over name and city. Ann and Bob are both in Berlin, and both are erased. Both entries become (empty, Berlin), and one replaces the other. A third row without a name in Berlin is then refused. cases.md 104 and storage-core-plan.md 146 promise that two empty values don't clash, and design.md 127 says unique rules skip an erased value. It happens without any erasure too: two rows with an empty value in a unique column.

**Test:** `more.py <ref>`, part 1, with the reference program's own keys.

**Fix:** no entry in `unique` if one of its values is empty or erased. Step 2 deletes such an entry and never writes it again.

### 5. Medium. `Expect::Any` lets a prepared change bring back what an erasure has just rewritten
*New text. Claim 9.*

storage-core-plan.md 196: `index`, `past` and the others are written "straight into memory once the row's LSN holds". An erasure now changes entries **without** changing the row, so the row's LSN no longer guards them.

**Steps:** somebody changes a city from Berlin to Hamburg. The change is prepared on the caller's thread, with "rewrite the entry without the name, then apply". Before it commits, step 2 does the same row and writes (empty, Berlin). The row's LSN still fits. The prepared change takes away (Ann, Berlin), which is gone already, and adds (empty, Hamburg). The row now stands under both cities. The same happens with a write in the tenant and one in a branch, since each also rewrites the other's entries.

**Test:** `blind.py`: accepted with `Any`, and Berlin and Hamburg both found. With LSNs compared it's refused and tried again. A lane that also counts the entries it looked up as reads would notice, but no page says that it does. Rule 14 ("The caller's old value and LSN are compared") now holds for two trees only.

**Fix:** any transaction that rewrites entries for an erasure, and any prepared before step 2 did its row, compares LSNs in every tree. Or the store treats an erasure step as a change to that row. `Any` stays right for ordinary writes, where the row's LSN does the guarding.

### 6. Medium. Restoring a tenant twice leaves a second copy of an erased person's key
*New text. Claims 2 and 8.*

IDs stay as they are, brought keys go into `<number>.<part>`, and a lookup goes by ID and "checks beside `<number>`".

**Steps:** a customer is restored into another installation as a trial (tenant 31, file 7.1), then for real (tenant 32, file 7.2). Or the first try stops halfway, and the second makes a new part. Ann is erased in 32, and her entry in 7.2 goes. A lookup of the same ID now finds it in 7.1, so her values in 32 can still be opened. For tenant 31 the opposite is wrong: her ID is on the list under the same lasting ID, so she reads as erased there although nobody asked.

**Test:** `more.py`, part 3.

**Fix:** look a key up by ID **and** tenant number, which each entry now has, and refuse one of another tenant. Say what clears the files of a try that stopped, and what an erasure does if the installation has two copies of one customer. Two rules are missing as well: what `<part>` is and that it stands in the sealed head (two parts of file 7 have the same head and can be swapped unnoticed), and that a brought file number raises the next free one.

### 7. Medium. Taking a person's row out of `seen` and `relied` hides later changes
*New text. Claim 4.*

storage-pages.md 254 removes the keys at once for branches with `track_reads` and waiting layers, and marks only **a range** whose neighbour went. A single row in `seen` or `relied` leaves no mark.

**Steps:** a branch with `track_reads` reads Ann's row, whose status is active. Ann is erased and the key goes from `seen`. Then her status is set to blocked. The branch merges without a word. design.md 93 says the merge stops "when anything the branch looked at has changed", and 133 says an erasure counts as a change to every row it touches. A waiting import whose hook read that row has the same gap.

**Test:** `more.py`, part 2 (a few lines, it only spells out the steps).

**Fix:** if a single row is removed, mark the branch or layer as "something it read has changed", without the key.

### 8. Medium. "All in one transaction for a row" can go over the limit, and then the row can't be written any more
*New text. Claim 7.*

Steps 1 and 2 rewrite all entries of a row, over all branches, layers and the whole of `past`, in one transaction. A transaction over 64 MB is refused (storage-core-plan.md 183, cases.md 62).

**Example:** an index over person and "last seen", one update a minute, history on. Each old entry costs about 305 bytes (two lines away, two new, for `past` and `past_order`). 64 MB are full after about 220,000 updates, or 153 days. From step 1 on, every ordinary write to that row has to do the rewriting first and is refused. Step 2 can't finish either, so the key never goes.

**Test:** `more.py`, part 4, with key lengths from the reference program.

**Fix:** let the rewriting go in stages, oldest moments first, each one whole for its moment, and let ordinary writes wait for it or go ahead without it. At the least, say what happens over the limit.

### 9. Low. Step 4 destroys the key before the ID is on the list
*New text. Claim 6.*

"The key goes, its ID is added to the list." If the program stops in between, or the backup storage can't be reached, the values aren't erased yet by design.md 127 ("only if its key's ID is on the erased list"). They're errors, and every list with one of them fails. If the database is restored in that time, the key comes back with the key backup and nothing says she was being erased. The same is true for a restore during steps 1 to 3, which can take days while a second store is behind. The receipt isn't out yet, so no promise to her is broken, but the request is lost without a word.

**Fix:** write the ID to the list first, as "being erased", then destroy the key. A restore then carries on with the erasure.

### 10. Low. The reader takes keys that are too long
*Remainder of finding 6. Claim 5.*

format.md 68: a plugin's bytes have "the same limit", 1,024. The reader has no limit for `plugin` apart from 4,096 for the whole key, so it takes 3,000 bytes, in `past` too. For an entry of a row the limit in `tree_key` is 1,051 and should be 1,050 (4 + 1,024 + 1 + 2 + 1 + 18), so a row key of 1,025 bytes gets through.

**Test:** `strict6.py <ref>`, the lines with `ACCEPTED`. An index entry with 1,500 bytes of values is taken as well, but there the reader can't know where the values end.

## Wording only

- `tenant` has a "lasting name", while Keys, step 4 and design.md 131 speak of a "lasting ID". If it's the name, it may stand in the open on a list that promises none. Line 139 of "What may be readable" also leaves the ID out.
- The line for `meta` in that list says "LSNs and timelines". It has key IDs now.
- The list has no word for `<number>.<part>.a` and `.b`. "Key files and their backup" can be read to cover them.
- format.md 228: a line is sealed "with all keys of the row's list". It should be the keys of the values that go into this line. Otherwise a row about Ann and Bob can't be written once Bob is erased.
- `once`: "with the keys of the people it's about" (storage-pages.md 76, format.md) and core plan 161 leave out the tenant's key for a column that's nobody's. Line 57 has it right. "Personal" is also left over in storage-pages.md 276.
- The fingerprint "of what was found" in `seen_range` and `relied` has no tag in the list of tags. The values of the 1-byte key kind aren't listed.
- format.md 338 says the erasure model leaves out "reads at older moments". It has them now.
- "The key files were tested": that was with entries of 56 bytes (337 MB for 3 million keys, twice), and without companion files. An entry now has 65.
- Rules a reader could have, though no page asks for them: record 28 with a last LSN above its own, record 10 that makes a branch of itself, a transaction in `brought` that names another tenant.

## The claims

| Claim | Verdict |
|---|---|
| 1 | **No:** 1 and 2. Holds inside the tenant's own lane and its second stores |
| 2 | **No:** 6, and a lane that never opens again keeps its files (1). The merge pass after a move closes the rest of round 5's finding 2 |
| 3 | **Yes** for reaching every place and for the same rules on all pages, by reading. The new sentence about the tenant's key is finding 2 |
| 4 | **Partly.** Arrays hold. Removing keys hides changes to single rows (7) |
| 5 | **Nearly:** 10. Everything else that's new held in both directions |
| 6 | **No:** 1 and 9. Two erasures at once held by reading. Resuming from `erasing` after a crash too, in the tenant's own lane |
| 7 | **No:** 3, 4 and 8. Carrying the LSN is right, and so are the engine sequence and restored marks, by reading |
| 8 | **No:** 6. The 65 bytes agree everywhere |
| 9 | **No:** 5. `once` keys, HMAC and tags, and the distinct rows in `used` held, apart from the empty value in 4 |
| 10 | **Partly,** see below |
| 11 | **No:** 4, 7 and the wording above |

**Round 5's six:** 3, 4 and 5 are closed. 1 and 2 are closed for the tenant's own lane, and the rest is finding 1. 6 is closed apart from finding 10.

**What the two new models leave out.** `erasure_model.py`: notes, names that change, arrays, two people in a row, unique values, plugin entries, waiting layers, `past_order`, moves and lanes a tenant left, `home` and confirming, a crash inside a step (it only ends between steps, so destroying the key before step 3 isn't noticed), two writers at once, the size of a transaction, and the merge pass (step 5 is a flag). Findings 1 to 5, 8 and 9 all lie there. `neighbours_model.py`: erasures and their marks, single rows, branches, hidden rows, and plugin searches. Finding 7 lies there. What they do model, they check well: of 11 mistakes I put in, 10 were noticed, and the eleventh is the crash inside a step.

## What I ran, and what I only read

- **Ran, all without a mistake:** `check_readable.py`, `neighbours_model.py` (20,000), `erasure_model.py` (4,000), `restore_model.py` (1,500), `recovery_model.py` (40), and the cases from `format_reference.py`, which are the same as the files in `spec/cases/format`. In round 5's `strict5.py` one expectation is out of date: the page now asks for ascending IDs in record 21, and the reader does too.
- **Ran, my own:** `lanes.py`, `names.py`, `blind.py`, `more.py`, `strict6.py`, `mutants6.py`. `lanes.py`, `blind.py` and `more.py` are small models of the sentences on the pages, not of real code.
- **Only read:** claim 3, two erasures at once, marks of a restored tenant, `used`, the monthly keys, and the new lane in finding 1.

**Not done:** an erasure during a restore or an import beyond reading, many branches with real bytes, the key files as a program, and the briefs apart from 1.2. The restore and recovery models haven't changed since round 5, so I didn't put mistakes into them again.

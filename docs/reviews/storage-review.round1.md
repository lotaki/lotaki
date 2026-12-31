# Review of Lotaki's phase 0 storage work, round 1

30 December 2026, level Deep. The frozen copy of the documents is called D here. Tests are in `storage-review-tests/` beside this file. No document in D was changed. My format script left a Python cache folder in `D/spec` for a while (`__pycache__`, made at 12:38). I removed it and the script no longer makes one.

**In short:** the prototype's code held up well. In my own tests no properly flushed save was lost after a power cut, and no read gave a wrong value. The trouble is in three places: what happens when the end of the log disappears, how old versions are thrown away, and texts that a builder can't follow safely yet. There are 14 findings. The first seven should be answered before phase 1 starts.

## Findings

### 1. High. Erasing a person no longer works for sorted columns, because index entries are now in the log
- **Who:** anyone who is erased, if one of their columns can be sorted by. Their name or email stays readable in the log and in every backup that holds that log.
- **Texts:** `design.md`, lines 112 to 123: "Erasing the person destroys the key, so every copy becomes unreadable at once, old backups included", "Sorting by one needs a readable index", and "Backups never contain indexes, so there's nothing to clean there". Against that, `format.md` record 26 and `storage-core-plan.md` ("What the change writes to the other tables: index entries, unique values, links and plugin entries") now put those entries in the log. `scale.md` line 46: "`lotaki backup` streams the log to object storage all the time".
- **The same for fingerprints and plugin entries.** Fingerprints of erased people stay in the log and backups. The key that makes them belongs to the tenant and isn't destroyed, so somebody with that key can still test whether an address was there. Entries that a plugin makes from readable text have the same problem.
- **Way out:** seal the entries of personal columns in record 26 with the person's key, or leave them out and work them out from the row at open for the built-in index kinds. Correct the sentence about backups, and add a case and a test that searches the log and a backup for the bytes.
- Only read. No code exists for it.

### 2. High. Ordinary short reads can make the tables grow without end
- **Who:** every busy server. If there's always some read that began before the newest table file was written, nothing old is ever dropped. No single read has to be long. A new one only has to start before the last one ends.
- **Text:** `storage-core-plan.md`: "so a read that never ends would fill the disk. That's why there's a time limit." The limit doesn't help, because it's about one read.
- **Test (run):** `short_reads_that_overlap`. The same 500 rows are written again and again, with a checkpoint after each round.

| Each read lives for | Row table after 20, 40, 60, 80, 100, 120 rounds |
|---|---|
| no read, or 1 checkpoint | 0.4 MB, always |
| 3 checkpoints | 4.4, 8.8, 13.1, 17.5, 21.9, 26.3 MB |

- At most four versions of each row were needed at any time. As soon as everybody had left, a merge cleared it.
- The report says "Nothing limits how long a moment is held, or how much that keeps", but doesn't mention overlapping reads. V6 had one held moment and otherwise only very short reads.
- **Way out:** measure how long the tables go without a chance to drop anything, and make a gap on purpose (hold back new table files until the older reads have ended, or end those reads). Or let short reads pin the engine's files as fjall does, and use the numbers only for long ones. Either has to be measured in 1.6.

### 3. High. One stored value can stop a whole lane from opening
- **Who:** every tenant in the lane, because of one of them. It takes a value with crafted bytes and an ordinary power cut.
- **Why:** after an unreadable end, the code looks at every byte for something that looks like a group and believes its "flushed up to". The checksum has no secret, and the lane's number is usually easy to guess. So a user can store a complete, valid group that says "flushed up to 18446744073709551615".
- **Test (run):** `a_stored_value_looks_like_a_proof`. A `soon` write with such a value is torn by a power cut: its first 4 KB are missing, the rest is there. Nothing that was flushed is missing. With harmless bytes the lane opens. With the crafted ones: `lane: the log is damaged after 1, but 18446744073709551615 was flushed`.
- `format.md` has the same weakness, and doesn't say where a proof may be looked for. Bytes copied from a log file by accident would do it too.
- **Way out:** put a random number into the head of each log file and use it as the seed of every group's checksum. It has to stay out of anything a tenant can read. Also refuse a "flushed up to" that isn't below the group's own first LSN.

### 4. High. If the end of the newest log file is missing, any number of flushed saves goes without a word
- **Who:** anyone whose log was cut short by a repair of the file system, a copy that stopped halfway, or a disk that returns zeros from some place on.
- **Test (run):** `the_end_of_the_newest_file_is_gone`. 1,000 saves with `disk`, then the second half of the file is cut off or zeroed. It opens at 500 without a message. A quiet mark doesn't help, since it's cut off too.
- **The author's own program says so as well.** With final rules and three scripts that have no checkpoint near the end, `ss damage L - 1:3/small DDDDDDDDDDDDDDDDDDDD crash 2 4096 .log` reports `file cut in half: SILENT loss, reads as LSN 10, 20 was saved`. With a mark it's 11 of 20, and with a checkpoint and a new file in the middle 15 of 22. S1 cut files in half too, but in its scripts a table's point or the next file's entry gave it away.
- **Texts:** "0 of 482,260" and "The one exception is what was written since the last recorded flush" (`storage-core-plan.md`), "Never quietly skipped" (`cases.md`). This isn't the accepted exception: the flushes were recorded, and the records went with the rest.
- **Way out:** note the flushed LSN somewhere outside the log's end: in `lane.a` and `lane.b` at a clean close and with every quiet mark, and in the tables' points. That leaves only the stretch since then. Say plainly how long that can be, and add these scripts to S1.

### 5. High. Recovery rule 2 loses saves if it's built as written
- **Text:** "If a readable group says so about a part that can't be read, the lane refuses [...] Without such a proof, an unreadable end is an unfinished write and is dropped."
- The code knows two more proofs, and both are missing from the 14 rules: the first LSN and hash that the list of files has for the next file, and the points of the tables.
- **Test (run):** `rule_two_as_written`. 10 saves, a new empty log file, then the last 4 KB of the old one go bad. By the text, group 9 is the last readable one and proves 8, so save 10 is dropped as unfinished. The real code refuses: `segment 1 is damaged after 9, the next one starts at 11`.
- With the tables it's worse. If the row table is durable up to 10, the index up to 5 and the log is readable to 7, a builder following the text opens with rows and indexes that don't fit each other. `format.md` only covers a hash that doesn't fit, not a point past the end of the log. (Read, not run.)
- **Way out:** write that the end of the log has to reach the next file's start and every table's point, or the lane refuses.

### 6. High. The rules for moving a tenant contradict each other, and one reading hides its rows
- `scale.md`: "LSNs in the new lane start above the tenant's old ones", so the old ones stay. `storage-pages.md`: the LSN of an insert "changes when a tenant moves to another lane". If they change, saved positions, `past`, branch starts and `seen` have to be translated. If they stay, the next point applies.
- `format.md`: "An entry's sequence number is its LSN, shifted". A returning tenant's row written at LSN 4,000 would then go behind the delete that emptied the lane at 9,000.
- **Test (run on the engine):** `a_tenant_comes_back_under_its_own_numbers`: `None` under the row's own LSN. Under the LSN of the move it's found. So the data is there and can't be seen.
- **Raising the lane's counter** has no form in the log. Each group has to start right after the last one, and no record says that numbers were skipped.
- `brought`, and the tenant's own list of timelines, aren't in `storage-pages.md`. `lane.a` has one timeline for the lane.
- **Way out:** decide that LSNs stay. Give entries the number of the commit that writes them into this lane, which may differ from the LSN in the value. Folding an import needs the same. Add a record for a jump in the numbers.

### 7. High for the format. Two people can't write the same bytes from `format.md`
What's checked by the reference program is right: 200,000 pairs of keys in order, 50,000 rows there and back, and its case files come out the same. It covers only the values in keys, the simple column types and the list of columns. Run `format_review.py` for the first four.
- **Order of a key.** `format.md`: "a fixed list of numbers, then the values". `storage-pages.md` and the plan: `tenant, table, row key, part`. The first gives `...07 00 01 61 00 00`, the second `...07 01 61 00 00 00`.
- **"No key is the start of another one"** isn't true for entries: `row: tenant, table, row key, part` is the start of `..., part, column, entry`, unless entries have parts of their own, which nothing says. The branches prototype showed what follows (its mistake KeysNotPrefixFree): two things get mixed up in `past`.
- **The limit on keys.** The plan refuses a key over 1 KB, `format.md` an encoded value over 1,024 bytes. Three columns of 1,003 bytes pass one and not the other. The reference program checks neither.
- **Decimals.** "As few bytes as it takes" doesn't say how a negative number is written. The program writes 200 as `00c8`, and reads `c8` as -56.
- **No numbers for the tables.** Every checksum covers "the table's number", and `past` holds an "area", but neither has a list of numbers or a size.
- **No layout** for the contents of the 26 kinds of log records, for the length in front of them, for item types in an array, for the inside of JSON, for "absent here", "inherited until now" and "added", for the shift of the sequence numbers, and for which nonce belongs to which seal in a key file.
- **The tables' point** can be read as a key that holds the LSN, which makes a new key at every checkpoint, or as a value under `FF`.
- **NFC** without a Unicode version: text with a character that's assigned later may count as "not NFC" after an update, and then a healthy row is refused.
- **Way out:** a table of every key and value with its fields in order, and reference code plus cases for values with their head, log groups and `lane.a`.

### 8. Medium. The three pages don't list the same things
- **A row's version has no place.** The plan has "LSN, version, checksum, columns" and needs the version, because `add` changes the LSN and not the version. `format.md` and `storage-pages.md` have a format byte, LSN and checksum, then the columns. Without it, `tx.put` refuses every form after a view counter moved, or lets a clash through.
- **The 8 bytes** that say where the old value went are in the plan and `storage-pages.md`, and not in `format.md`.
- **Missing tables.** `storage-pages.md` says "Everything Lotaki stores is on this page", but has no page for `meta`, `unique`, `index`, `link`, `at` and `brought`. The plan's list lacks `branch`, `moment`, `layer`, `clash`, `relied`, `key_list`, `seen`, `file` and `device`.
- **Sizes.** A lane is 2 bytes in `storage-pages.md` and 4 in `format.md`. `past_order` holds an LSN in the plan and nothing in `storage-pages.md`.
- **No place for the space held back** for a full disk.
- **A branch of a branch, with an edit and an undo:** "Undo in a branch is the same as in a tenant". The first edit of an inherited row adds a row in the branch. If the log has that as an insert, undoing it writes "absent here", and the row vanishes from the branch. It has to become inherited again, or get the parent's old value. Neither is written down.
- **An import revealed while a branch is open** worked when I followed it on paper, apart from the sequence number in finding 6.

### 9. Medium. The memory comparison with fjall isn't fair, and nobody is told
- `v6f.sh` and `v6m.sh` give our lane `--memtable 16` and give fjall nothing. `speed/main.rs` then uses 64 MB. `own-log.md` doesn't mention it. Its older part says our own lane with 64 MB reached 1,011 MB and was killed too.
- So "0 of 18" against "9 of 18", and "memory stays in bounds" as one of three reasons for the choice, rest on settings that differ by four.
- **Run:** fjall with 64 MB and with 16 MB, in turns, 1 GB, a moment held for 90 of 130 seconds, three runs each. Most memory of its own: 645, 811 and 564 MB against 546, 504 and 434. **None of my 12 runs was killed**, shorter ones included. My machine managed only 1,200 to 4,200 moves a second (one run 480), far fewer than the author's, so this shows that the setting matters and not that fjall with 16 MB would survive the author's load
- V1 to V5 have the same difference (`vf.sh`).
- **Way out:** run V6 again with the same memory for both, or drop the row and the reason. Recovery and opening still carry the choice.
- Smaller, in the same table: "0.4 s calm" comes from the first round's older code. And 0 of 482,260 stands without the 935 cases in which an answered `disk` save was gone without a message. They're the accepted kind, but belong beside the number.

### 10. Medium. Three more rules a builder needs are only in the code or the reports
- **When old versions may go:** only while nobody reads at a moment older than the newest entry in the tables, and no new table may arrive between that look and the engine's choice of files. The plan only hints at it under "What we depend on". It's not among the 14 rules, and the report says random tests didn't notice when it was missing.
- **The last LSN of a tenant** has to be raised before a write is visible. The plan has the shortcut without that condition. In the prototype, 17 of 24 runs with threads in memory went wrong without it (`branches.md`, RaiseLate).
- **The note about where an old value went,** and the hint from an index entry, have to be checked before they're believed (PrevUnchecked, HintUnchecked).

### 11. Medium. After a crash, the last save stays unprotected as long as the lane is quiet
- At open, the unproven end is copied into a new file and flushed. Nothing records that flush. If the lane then stays idle and that block goes bad, the save is dropped without a word, although it was answered and flushed twice.
- **Test (run):** `quiet_after_opening`: opens at 4 of 5. With a mark written after opening, it's refused as it should be.
- The plan says it takes "a crash and a damaged block in the same small stretch". That's right, but the damage may come months later.
- **Way out:** rule 4 should say that a mark is also written right after opening.

### 12. Medium. "Failed" can mean "saved"
- If starting a new log file or a checkpoint fails after the flush, the caller gets an error, and the change is there at once and after opening again.
- **Test (run):** `a_failed_answer_can_still_be_saved`. A folder with the next file's name stands in for the full disk. Somebody who tries again without a write key does it twice, which is likely on a full disk.
- **Way out:** answer as soon as the group is flushed and visible, and stop the lane afterwards. For a failed flush, the error has to say that the write may be there after opening. `dx.md` has `may_be_saved`, but only for a broken connection.

### 13. Medium. Piece 1.6 can be finished without the tests it needs
- 1.6 builds old versions for running reads and the shared memory budget, and needs only 0.4 and 1.4. The model that keeps every version is 1.9, and the benchmark rig is 1.5. The prototype's first try at old versions gave wrong boards, and "only the model test showed it".
- `building.md` also says core work is proven by benchmarks.
- **Way out:** 1.6 needs 1.5 and 1.9 too. Both can come earlier, since 1.9 only needs 1.2. The snapshot limit in 1.22 is level C, although finding 2 makes it a question of a full disk.
- I found no piece that needs something only a later one makes.

### 14. Low. Dropping a range takes rows from running reads
- Record 22 is "one range in the table". The engine's `drop_range` deletes whole files and doesn't look at sequence numbers. It also leaves files that lie only partly in the range.
- **Test (run):** `a_dropped_range_under_a_running_read`: 10 readings at the old moment before, 0 after.
- **Way out:** wait until no read is older, and say so in `format.md` or for phase 8.

## Verdicts

| Claim | Verdict |
|---|---|
| 1 Numbers | **Partly.** All counts I compared follow from the raw files (S1, S2, S3, controls, kills, full disk, V1 to V6). The memory comparison isn't fair (9) |
| 2 Safety tests | **Refuted.** They don't see a missing end of the newest file (4). They also never hold an old moment, never go on writing after damage, and never combine damage with a power cut |
| 3 The prototype | **Refuted** for a missing end (4), a quiet lane after opening (11) and a crafted value (3, refuses and loses nothing). Otherwise it held |
| 4 The 14 rules | **Refuted** (5, 10, 11) |
| 5 Differences | **Partly.** The known ones are named. Not named: erasing with index entries in the log (1), LSNs that differ from the engine's number (6), a transaction of up to 64 MB beside 16 MB memtables, and 7 days of log |
| 6 Old versions | **Reads are right,** in every test and in the crate's source. **Refuted** for the disk space (2) |
| 7 Format | **Refuted** (7). The reference program agrees with the text where it covers it |
| 8 Pages fit | **Refuted** (1, 6, 8) |
| 9 Branches and keys | **Held** for the numbers and tests. The plan leaves out conditions (10) |
| 10 Order | **Held,** apart from what 1.6 needs (13) |

## What I ran
- **Power cuts with held moments,** which the author's tests didn't have: 24 random histories with other limits, sizes and orders, 311 cuts, 92 lost blocks, going on in what was left each time. 2,880 looks at the newest state and 2,848 at held moments, all right. Leaving out rule G or W was caught.
- **1, 2 or 4 bad blocks side by side** in a marked log: never silent.
- **The author's model test** with new seeds (901 to 903, 6,000 steps): right. One failure on the way was mine, two tests sharing a folder.
- The reference program, its cases, and the author's `ss damage` with scripts of my own.
- fjall in a 1 GB container, as above.

## Only read
Findings 1, 8, 10 and 13, the second half of 5, most of 6 and 7, `lsm-tree`'s merge code, the raw results of the branches and the keys, and phase 1.

## Not tried
Linux for my own Rust tests (they ran on macOS), real power cuts, a full disk with my own scripts, and speed. Opening one folder twice isn't stopped by the prototype and loses a save. That's planned as piece 1.23, so it isn't a finding.

## How to run the tests
Copy `review.rs` into `own-log-code/tests/`. Then `WORK=<empty folder> cargo test --offline --release --test review -- --nocapture --test-threads 1`. The tests print what happens and don't fail on a finding, apart from the one for power cuts. `format_review.py <D>/spec` is for the format. `v6r.sh` is the author's script with a second fjall.

# The own-log prototype after the review, round 2

30 December 2026. This answers findings 2, 3, 4, 5, 9, 11, 12 and 14 of `storage-review.round1.md`, and the two extra questions. **Nobody has reviewed the fix of `lsm-tree` at the end yet.** What the second storage review found in the prototype is listed under "Not proven". I didn't fix or check those points.

- **Code:** `own-log-round2/` in the scratchpad's `proto/`, beside `own-log/`. `before/` in it is the round 1 code with the reviewer's tests. `own-log/`, the documents and the repositories weren't touched.
- **Machine:** Apple M5 Max, 18 cores, macOS, and Linux containers in Docker Desktop. Other people's work ran the whole time, with a load between about 40 and 650. Everything was measured in turns, and the load stands beside the numbers.
- "F2" is what round 1 recommended: whole rows in the log, 16 MB memtables, old versions inside `lsm-tree` 3.1.10. All changes are on F2.
- "a (b to c)" is the median, the lowest and the highest.

**In short**

| | Result | Mark |
|---|---|---|
| 1. Tables that grow (2) | Reads pin their files. Size stays level | Met with 1 and 3 overlapping reads. **Not met with 10 as worded** (91 MB, limit 69). Moves per second: met in the median with overlapping reads, **not proven without any** |
| 2. Crafted value (3) | Opens, saved rows are there | done |
| 3. End of the log missing (4) | `reached`, 0 silent in 156,242 damaged cases. The last second after a power cut plus damage stays uncovered | done |
| 4. Where the log has to reach (5) | The code refuses in all three cases, rule below | done |
| 5. Mark after opening (11) | done | done |
| 6. "Failed" but saved (12) | Answers after flush and visibility. A failed flush says the write may be there | done |
| 7. Dropped range (14) | Pinned reads keep their rows without waiting. Reads by number wait | done |
| 8. V6 with the same memory (9) | Too busy for round 1's rate. **No claim about kills.** F2 used less memory in each round | not decided |
| 9. The tables' point | Works, old ones go | done |
| 10. Number and LSN | Shifted by adding 2^48. They may differ, tested | done |

**For the documents, most important first:**

1. After a failed flush, `lsm-tree` 3.1.10 can leave a table that doesn't open. Fixed by a small patch, `own-log-lsm-tree.patch`. The last section says what was tested and what wasn't.
2. The list of log files needs one more number for each file, because of record 27 (number 10).
3. `reached`: never write into the block that was flushed last (number 3).
4. Word the size mark with "what all running reads need" instead of "the oldest" (number 1).
5. A failed opening has to wait for its background threads ("Found on the way").

## 1. Finding 2: tables that grow without end

**Chosen: (a), every read pins its files and memtables.** There's no switch to "held by number" for long reads, because it isn't needed: once the memtables a read has pinned are flushed, the read swaps them for the new table files. So a long read costs disk and no memory. A flush keeps, for each key, the newest version and what each running read sees. A merge keeps only the newest, because the reads have the old files.

**(b), holding new files back, is out.** With 10 overlapping reads one write or checkpoint waited up to 9.8 s, 100 s were spent holding back in one run, and over 300,000 reads were ended with an error.

**Size.** 20,000 rows of about 440 bytes (8.8 MB), rewritten at random, a checkpoint every 20,000 moves, 25 checkpoints. Each read lives for 1, 3 or 10 checkpoints and a new one starts at each, so there's never a gap. 5 rounds, load 105 to 444. "Before" is the same code with rule `v` left out, which is how round 1 read.

| Reads that overlap | Before, MB | Pins, MB | Pins, largest moment | Needed by all running reads | By the oldest alone | Limit of your mark | Mark |
|---|---|---|---|---|---|---|---|
| 0 | 26.5 | 20.0 | 45.5 | 0 | 0 | | |
| 1 | 26.5 | 25.6 | 40.1 | 5.6 | 5.6 | 65.6 | met |
| 3 | 176 (max 422, grows on) | 40.0 | 51.3 | 16.8 | 8.4 | 68.4 | met |
| 10 | 193 (max 422, grows on) | **91.2 (88.0 to 93.6)** | 108.1 | 55.9 | 8.8 | 68.8 | **not met** |

(MB in the middle of the later half of a run. The limit is 3 times 20.0 plus the oldest read's need.)

- **With 10 the mark isn't met as worded, and no method could be far below it:** ten moments of a table that's completely rewritten between them need 56 MB by themselves, plus 20 for the table. Against "3 times plus what *all* running reads need" (115.9) it's met. I suggest wording it that way.
- With only 2,000 of the 20,000 rows being rewritten (3 rounds): without reads 10.6, 3 reads 22.1, 10 reads 37.1 MB. The limit there is 32.7, so 10 reads miss it again, by 13%. Before: 202 and 202.
- It stays level: the reviewer's test gives 1.5 MB from round 20 to round 120, where it was 4.4 to 26.3. After the last read ended, 9 files became 1 without anybody writing. After a power cut in the meantime, opening removes them.

**What it costs.**

| Reads that overlap | Rounds | Moves/s, pins against before in the same round | CPU for a move | Tables written in a run | Flushes of table files |
|---|---|---|---|---|---|
| 0 | 8 | 0.68 (0.50 to 4.90) | 0.95 (0.90 to 1.02) | 264 MB, before 345 | 953, before 953 |
| 3 | 8 | 1.11 (0.96 to 1.32) | 0.74 (0.71 to 0.78) | 264 MB, before 977 | 953, before 965 |
| 10 | 10 | 1.06 (0.89 to 1.62) | 0.75 (0.68 to 0.83) | 264 MB, before 976 | 953, before 965 |

(Load 59 to 178. A run writes 500,000 moves in 7 to 33 s. What it writes and flushes was counted in 3 runs each and doesn't depend on the load.)

- **With overlapping reads the 10% mark is met in the median.** Single rounds went down to 0.89. Five earlier rounds at a load of up to 444 gave 0.84 and 0.81, so on a machine that busy the clock proves nothing. The work itself went down: 25% less CPU for a move and 73% less written.
- **Without any reads the clock doesn't settle it.** The runs above say 0.68, five others 0.89. With flushes turned into no-ops, so that other people's disk use drops out: 0.89 (0.58 to 2.63) at a load up to 651, and 1.06 (0.59 to 1.64) at 78 to 112. CPU is the same, there are exactly as many flushes, and 23% less is written. So I see no reason for a slowdown, but call this part of the mark **not proven**.
- **Writers never waited** for flushes or merges in any of these runs (0 ms). With (b) they waited up to 9.8 s.
- **Reads** got faster, 2.8 to 3.5 microseconds for one row instead of 4.8 to 6.1, because nothing has to be skipped.
- **Memory:** a pin holds at most the memtables of its moment until they're flushed, 12 MB more in every run. The process used 84 to 88 MB, before 74 to 85.

**The model that keeps every version passes** with held moments, overlapping reads, tenants that leave and return, skipped numbers, dropped ranges, merges, reopening and power cuts (test `everything`, counts at the end). Controls: rule `G` (a flush ignores who reads), `w` (reads don't use their pins). Both fail in the first history.

**Two bugs of mine that these tests found, both fixed:** after a merge that was asked for, an idle lane kept old files until the next write. And `drop_range` could stop forever, because it waited for the background threads while holding a lock they need.

## 2. Finding 3: a stored value that stops a lane

Done as you and `format.md` describe: a random number in the head of each log file, the head filled with zeros to 4 KB, the group checksum seeded with it, and a "flushed up to" that isn't below the group's own first LSN refused (rule `7`). A group whose LSNs don't fit its number of commits is refused as well (rule `c`).

| Bytes stored by a user, then an ordinary power cut | Now | Control |
|---|---|---|
| Reviewer's group, "flushed up to 18446744073709551615" | opens, the saved row is there | rules `0` and `7` out: refuses to open |
| The same idea with LSNs at the very end | opens | rule `0` out: refuses |
| Copied from another log file that's further | opens | rule `0` out: refuses, "49 was flushed" |
| Copied from the same log file | opens at 20 of 20 | none needed: these are real groups and what they say is true |
| Built with the file's right number, impossible claim | opens | rule `7` out: refuses |

The random number is readable for anyone who can read the log file itself, so it must not get into a backup listing, an error message or a debug page.

## 3. Finding 4: the end of the newest file is gone

**`reached` exists, with your bytes, and I changed how it's written.** Your version writes and flushes a block once a second. Mine also *writes* the newest value after every flushed group, without flushing it, always into the block that isn't the last flushed one. A thread flushes it at most once a second, then the blocks swap. Both blocks are flushed at a clean close and at a quiet mark. (I had written "and at opening" as well. The second storage review found that this isn't so after a kill.) A checkpoint and a new log file don't flush it separately, because the tables' point and the next file's start already prove the same.

Why: a damaged log without a power cut (a repair, a copy that stopped, a disk that returns zeros) is then noticed up to the last flushed save, not up to a second ago. And the lane doesn't wait for the flush.

**What it costs** (macOS, real flushes, 300,000 cards, against "no such file" in the same run):

| Writers, system | Runs, load | Moves/s, "once a second, by the writer" | Moves/s, mine | p99, by the writer | p99, mine |
|---|---|---|---|---|---|
| 1, macOS | 5, 52 to 91 | 1.02 [0.97 to 1.07] | 0.99 [0.93 to 1.04] | 0.93 [0.85 to 1.05] | 1.08 [0.92 to 1.23] |
| 64, macOS | 13, 78 to 531 | 0.96 [0.90 to 1.03] | 0.94 [0.90 to 1.01] | 0.92 [0.89 to 1.02] | 0.99 [0.92 to 1.04] |
| 64, Linux container | 6, 18 to 28 inside | 1.03 [0.88 to 1.23] | 1.06 [0.97 to 1.22] | 1.00 [0.88 to 1.21] | 0.96 [0.83 to 1.05] |

(1.00 is "without `reached`". Windows of 3 s in turns, compared with the window next to them. In brackets the range in which the median lies with 95%.)

- **No cost can be shown. At most it's about 10% of the moves with 64 writers on macOS**, since that range reaches down to 0.90. Single windows differ far more: 930 to 7,140 moves/s.
- In absolute numbers: 183 moves/s with p99 15.5 ms for one writer (without: 189 and 16.3), 2,983 with 110 ms for 64 (without: 3,198 and 103).
- One writer on Linux ran only a few windows with an even wider spread. I don't use it.
- There's one more thread for each lane. Many lanes in one process weren't measured.
- **Nothing here says mine is faster than yours.** I take it because it covers more.

**What stays uncovered:**

- Without a power cut: only the saves of the few milliseconds in which `reached` itself is being flushed, if the process is killed in just that moment and the log's end is damaged on top.
- With a power cut *and* a damaged log end: `disk` saves of the last second, plus one flush. The limit is `reach_ms`, 1,000 by default.
- `soon` saves that no flush has covered yet. Nobody was promised those.
- If the newer block is damaged as well, the older one counts. After a clean close or a quiet mark both say the same, so nothing is lost then. In the middle of writing it's up to a second older.

**Both blocks damaged, the file missing, or from another database or lane:** the lane refuses to open and says which. One bad block: it opens, and the block is written again. NOTE and log both gone while `reached` names a flushed LSN: refused too.

**The tests:**

| Test | Cases | Silent |
|---|---|---|
| 1,000 saves, end cut off or zeroed at 14 places, in 3 situations | 42 | 0, all refused. Without `reached`: 42 of 42 silent |
| Reviewer's script 1, 20 saves and nothing else | 35,230 | 0 |
| Script 2, with a quiet mark | 36,891 | 0 |
| Script 3, checkpoint and new file in the middle | 40,233 | 0 |
| Scripts that hold and release old moments, after a crash | 24,891 | 0 |
| The same after a clean close | 8,275 | 0 |
| Damage on top of a power cut, `reached` flushed every time | 4,778 | 0 |
| Damage on top of a power cut, once a second | 5,944 | 0. 51 lost saves of the last second, as described above |
| Control, `reached` not read (rule `8`): scripts 1 and 2, damage plus power cut | 2,933, 3,072, 240 | caught: silent losses in each |

- After each damaged case that still opened, the test wrote more, closed and opened again, and compared everything.
- **An earlier run of the first "on top" row had 2 silent cases in 4,789.** Both were two pieces of damage at once: the end of the log *and* the newer block of `reached`. The run on the final code has none, but its damage is drawn at random, so take it as possible. No file of this kind can rule out both.

## 4. Finding 5: the rule

> The readable log has to contain, as the exact end of a group with the same checksum, the start of the next log file, every table's point and the higher readable half of `reached`, and it has to go at least as far as any "flushed up to" that can still be read behind the damage. If one of them lies further, the lane refuses and names it; only what lies behind all of them is dropped as an unfinished write.

The code does this. Last block of file 1 gone: "log file 1 is damaged after 9, the next one starts at 11". Last group gone that the tables hold: "the log is damaged after 9, but table row says 10 was flushed". Controls `8n` and `rp` each open at 9 of 10 without a word.

## 5. Finding 11: a mark right after opening

Done (rule `9`), if anything was carried over. Test with `reached` left out, so that only the mark can notice: a block goes bad after opening, refused. Without the rule it opens at 4 of 5.

## 6. Finding 12: "failed" can mean "saved"

Done (rule `a`). The answer comes when the group is flushed and visible. The next file, the checkpoint and trimming come after it, and if they fail the lane stops with the next call.

- A new file can't be made: the write gets its LSN, the next one gets "lane: stopped after: File exists". With rule `a` left out: "File exists" for a saved write, as the review found.
- A failed flush: "lane: stopped, this write may be there after opening: Input/output error".
- In the speed program the lane still does this work before it answers, so the 99th percentiles here don't profit from it. The gain isn't measured.

## 7. Finding 14: dropping a range

- **Pinned reads don't need the wait.** They keep their files. A read that started before the range went still saw 11 of 11 rows.
- Reads by number do need it. The code waits there: 118 ms behind a read of 100 ms. Without waiting (control `vb`) that read saw 1 of 11.
- So with (a) from number 1 the sentence in `format.md` can say: "takes effect at once for new reads, and running reads keep their files".
- **Found on the way:** every freshly flushed table file also holds the tree's point under eight `FF` bytes, so it never lies in a range as a whole. Only files made by a merge can go as a whole. The rest needs ordinary deletes, or a merge.

## 8. Finding 9: V6 with the same memory

6 million cards (3.2 GB) in 1 GB of memory, 3 cores, 64 writers, 3 readers, 60 s for each run, in turns. My other tests stood still meanwhile. Load in the virtual machine 13 to 24.

| | F2, 16 MB | fjall, 16 MB | F2, 64 MB | fjall, 64 MB |
|---|---|---|---|---|
| Runs | 6 | 6 | 3 | 3 |
| Moves a second | 4,834 (2,983 to 8,527) | 3,060 (2,019 to 4,512) | 2,476 (2,358 to 3,309) | 2,175 (2,083 to 2,871) |
| p99, ms | 77 (66 to 99) | 99 (84 to 116) | 109 (103 to 110) | 113 (105 to 115) |
| Most memory of its own, MB | 270, 436, 320, 290, 335, 289 | 624, 528, 760, 456, 690, 778 | 417, 486, 400 | 491, 616, 665 |
| Longest write, ms | 568 | 1,027 (the disk's own flush took 944 then) | 498 | 582 |
| Killed for memory | 0 | 0 | 0 | 0 |

- **The machine was too busy for round 1's rate** (12,468 for F2, 8,633 for fjall). So this says **nothing about kills**, in either direction. The kills in round 1 were fjall at 64 MB against F2 at 16 MB, and the review is right that this wasn't a fair comparison.
- **What does hold with the same memtables:** at 16 MB, F2 needed less memory than fjall in each of the 6 rounds, 37% to 83% of it, while doing more moves. At 64 MB the 3 rounds point the same way, but that's a small sample, and at this rate a 64 MB memtable hardly fills in 60 s.

## 9. The tables' point

- Key of eight `FF`; database ID, lane, LSN and the group's hash in the value. It works, with the values as `format.md` has them.
- **Old ones go away:** after 400 checkpoints there's at most one point in each file, and one in each tree after a merge.
- **A tree never says it's further than its files, and no file holds more than its point says:** 13,549 table files read in full, each compared with the points at that moment.
- A tree copied from another database: "table row belongs to another lane or another database". With rule `d` left out it opens, so the test notices.
- **One rule no test needs:** with rule `D` left out, all trees replay from the lowest point instead of their own, and 3,275 power cuts still come out right. That was so in round 1 as well: with whole rows in the log, writing one again changes nothing. It saves work at opening and isn't a safety rule. That the log *reaches* each point is one (rule `p`, number 4).

## 10. An entry's number and its LSN

- **How far:** the engine's number is LSN + 2^48. It's added, not bit-shifted (round 1's F used LSN times 2^20).
- **Why:** the engine counts its own changes to the list of files with small numbers in the same counter. 2^48 keeps every entry above those.
- **Room above:** a merge drops old versions below 2^49, so in this code LSNs may go up to 2^48, about 2.8 * 10^14. That's 89 years at 100,000 commits a second. A tenant that brings LSNs above that would have to be refused, and the prototype doesn't check it (read, not run).
- **Can the number differ from the LSN in the value? Yes, and it's proven.** The value's checksum covers the LSN *in the value*, and no read compares it with the engine's number. An arriving row keeps its old LSN and gets the number of the commit that wrote it.
- **The test you asked for:** tenants leave (their rows are deleted) and come back under their old LSNs, 1,838 times in 300 random histories, together with held moments, overlapping reads, skipped numbers, dropped ranges, merges and power cuts. All reads right. With the row's own LSN as the number (rule `e`), the first history fails: 23 rows where 27 belong.
- The log has to raise its counter above the arriving LSNs first, with record 27.

**Two things a builder needs for record 27, found by the test:**

1. After record 27, the group before a new log file ends at 8 and the next one starts at 5000. "Its first LSN" in the list of files is then ambiguous. My first version stored 9, forgot the skipped numbers at the next opening, and went on at 9. The list needs both: the last LSN before the file, and the LSN its first group starts at. In `lane.a` that's 8 more bytes for each log file (32 instead of 24), or a rule that a new file always starts with a repeated record 27 after a jump.
2. A valid group whose first LSN doesn't follow, without such a record in front of it, is refused as damage. It isn't dropped as an unfinished write.

## The bytes

All test values from `groups.json` and `files.json` match my code: log head, group, filling, record 27, one block of `reached`, and the five damaged groups. Every single changed bit in the group and one in each byte of the 4 KB head are noticed. Where the prototype differs, and which is right:

| | Prototype | `format.md` | Right |
|---|---|---|---|
| Padding of the head to 4 KB | the same | the same | The page. It costs 4 KB for each file. Head, carried-over end and first mark are written and flushed together, before the list of files names the file |
| `reached` | also written, unflushed, after every flushed group, always into the block that isn't the last flushed one | written and flushed, in turns | Mine, because it notices more and costs the same within the spread. The page should say "never into the block that was flushed last" |
| Seed and carried-over end | groups copied into a new file at opening get new checksums, since the seed is new | not mentioned | Worth a sentence: a group's checksum is only final once it's been flushed. Places handed to followers must be flushed ones |
| List of files | one file `NOTE`, with 32 bytes for each log file | `lane.a` and `lane.b`, 24 bytes | Two copies are right, not built here. The 8 extra bytes are needed, see above |
| Transactions in a group | my own encoding in a frame of kind 1 | Lotaki's records | The page. It changes nothing that's tested here |

## Found on the way, in my own code

1. **A failed opening kept the folder locked until the process ended.** If the opening failed after the tables were open (a full disk, damaged `reached`), the background threads kept each other alive. The new folder lock made it visible: 126 of 420 runs of the full-disk test couldn't open again. Without the lock, round 1's code would have let those threads run beside the next opening (read, not run). Fixed, with a test: 20 of 20 openings right after a failed one work. With the fix left out (rule `y`) 0 of 20 on macOS and 8 of 20 on Linux.
2. The two under number 1 and the skipped numbers under number 10.
3. **One lane at a time in a folder** is now checked with a file lock (rule `l`), since the review showed two lanes writing side by side. A view that's still in use counts too.

## All safety tests on the final code

Linux container, F2 with every switchable rule on, `lsm-tree` **without** the patch, tiny limits so that flushes, new files and merges happen all the time. "Silent" means it opened without a word and something was missing or wrong.

| Test | Size | Outcome |
|---|---|---|
| Model that keeps every version, 10 variants, 2 seeds each | 358,707 transactions | all right |
| `everything`: 300 random histories with everything from this round | 3,622 power cuts, 36,000 looks at the newest state, 23,632 at held moments, 48,436 short reads, 1,852 dropped ranges | all right |
| The reviewer's own tests, adapted to the new calls | 11 tests, 1,385 power cuts among them | all pass |
| Damaged files, one at a time | 534,522 cases | **0 silent** |
| The new scripts of number 3 | 156,242 | **0 silent**, 51 in the known last second |
| Damage while the lane is open | 51,978 | 0 silent |
| Power cuts, by hand and with threads | 87,608 states | all right |
| A second power cut during recovery | 32,265 states | all right |
| Every flush fails once, three reactions, with and without the lost pages | 2,358 runs, with 109,236 power-cut states after them | 0 silent. **59 states from one run refused to open, see below** |
| Killed processes | 1,200 kills, 1.8 million reported saves | nothing lost |
| Full disk, from every call on | 2,357 runs, and a small disk really filled 1,800 times | nothing lost, nothing stuck |
| Two lanes, one in trouble, 9 kinds | 10 rounds | the other lane went on each time |
| macOS, a sample | 8,579 damaged files, 4,228 power-cut states, 216 failed flushes, 180 kills, 859 full disks | 0 silent, nothing lost |

**One new problem, fixed afterwards: after a failed flush a lane could refuse to open.** It happened in 1 of these 1,308 runs with background threads: "version file of row is damaged". It's loud, never silent, but the lane would need its backup or a repair. Cause, patch and tests are in the last section.

## Rules left out, and what notices

| Rule left out | Noticed by |
|---|---|
| `0`, `7` | crafted values, number 2 |
| `c` | the damaged groups of `groups.json` |
| `8`, `r` | damage at the end of the log, number 3 |
| `k`, `d` | newer block of `reached` damaged, files of another database |
| `n`, `p` | number 4 |
| `9` | number 5 |
| `a` | number 6 |
| `b` | number 7. Only for reads by number |
| `v`, `w`, `G` | tables grow without end; wrong reads in the random test |
| `e` | a returning tenant's rows are hidden |
| `l`, `y` | two lanes at once; opening after a failed opening |
| `H`, `F`, `B`, `N`, `W`, `T`, `P`, `C`, `I`, `R`, `O`, `E`, `U`, `L`, `K`, `3`, `4`, `5` | round 1's tests. `reached` now also catches what `F` and `B` are for, so those two only fail with `8` left out as well |
| `D`, `V` | **nothing**, as in round 1. `D` saves work. `V`, the checksum on each value, finds nothing that the engine's block checksums don't find first |
| `A` | **nothing here.** In round 1 it only showed with redb |

## Not proven, and what to know

- **Real power loss.** The power cuts are simulated from a recording of every write and flush.
- **The 10% mark without any reads** (number 1), and the exact cost of `reached` with 64 writers (at most about 10%).
- **Anything about kills for memory** (number 8).
- **Reads that live longer than 10 checkpoints**, and one that never ends. Its files stay, and nothing limits how much that is. The 5-minute limit in the plan is still needed for that. With pins, a table can grow by one full copy for each running read's moment.
- **Many lanes in one process**, each with its thread for `reached`.
- **LSNs above 2^48** aren't refused.
- **Two copies of the list of files** (`lane.a`, `lane.b`) aren't built here.
- **Test coverage is below 100%.** The four test files alone reach 90.5% of the lines (650 of 718), 85.6% of the functions and 87.6% of the regions of the library, redb's part included. Measured once with `cargo llvm-cov` on macOS with 10 histories, flushes turned into no-ops, before the patch. Branches weren't measured. The safety programs (damage, power cuts, kills) run as separate processes and aren't counted.
- **Not every rule of the plan is in the prototype.** The second storage review found four gaps. They're planned for piece 1.3, and I neither fixed nor checked them: the reader hands out groups that aren't flushed yet; a lane that lost its small files deletes its tables; `reached` isn't flushed at opening after a kill; and a skipped number may go backwards. So what this report says about `reached`, missing files and record 27 holds only for the cases that were tested.
- **Read, not run:** that the engine's own numbers stay below 2^48, and what happens above it.

**One mistake outside my folder.** At 13:22 a stray redirect in one of my commands emptied the file `/tmp/x`. It had existed since 04:41 the same day. I don't know whose it was or what was in it, and it can't be brought back. I left the empty file where it is.

## The fix in `lsm-tree`

**What went wrong.** To change its list of files, `lsm-tree` writes a new file `v5`, renames `current` so that it names `v5`, and flushes the folder. If one of the last two flushes fails, the tree goes on as if `v5` didn't exist. A merge that's already running then writes its own `v5`, and first cuts the file that `current` names to nothing. If the process or the power goes in that moment, the table doesn't open.

**The patch.** `own-log-lsm-tree.patch`, one file (`src/version/super_version.rs`), 57 lines added and 1 removed. 14 of the added lines are code and comments in the engine, the other 43 are tests. After a failed change the tree refuses every further change of its list of files until it's opened again. It then goes on behind the number that `current` names. The tree in the prototype is `lsm-tree-patched/`, used through a local path. The registry copy is untouched.

**What ran:**

| Test | Without the patch | With the patch |
|---|---|---|
| Forced order, 10 rounds: a merge has done its work and waits, a flush of the same table fails, the merge ends, the process goes, the power goes at every moment after the failure | 80 runs, **2,490 of 23,278 states refuse to open**, with the same message as before | 80 runs, 12,250 states, all right |
| The same, seen by place: each of the 7 flushes of such a change fails once in each round, plus the last one picked by its place behind the rename | bad in 30 of 30 runs when the flush of `current` or of the folder after it fails, in 0 of 50 at the other flushes | 0 of 80 |
| "Every flush fails once" with background threads, both engines in turns, 4 blocks each | the file that `current` names was cut to nothing in **29 of 102,460 runs** (9, 7, 7, 6), 1 in 3,533 | **0 of 102,669** |
| `tests/engine.rs`: a change fails, then a flush, a merge and a clear are tried | fails, "flush went through" | passes |
| `everything`, 100 histories instead of 300 | | 1,236 power cuts, 12,000 looks at the newest state, 8,240 at held moments, 17,078 short reads, 626 dropped ranges, all right. The three controls still fail |
| The other tests of this round and the reviewer's 11 | | all pass |
| Power cuts by hand, two of the three kinds | | 20,587 states, all right |

- **The crate's own tests:** 237 pass with the patch, 2 are ignored by the crate itself. One of the 237 is new and comes with the patch. It fails if either half of the patch is taken out. The published crate brings only its unit tests. One crate they need (`nanoid`) isn't on this machine, so a stand-in of a few lines took its place, and `test-log` and `strum` were slightly older versions.
- **The repeated runs** only looked for the cause, a named version file that's cut to nothing, because checking every power cut each time would have taken too long. The forced order shows that this cause leads to the refusal.

**What didn't finish or didn't run with the patch,** because the machine was at a load above 300:

- **The damaged files: not started.** Asked for, and still open.
- **The power cuts:** the third kind (journaled folders), the runs with background threads and the second power cut during recovery. The first of these was stopped, the others not started.
- "Every flush fails once" with all power cuts, the full disk, killed processes, two lanes, the older model test, and the damage scripts of number 3.
- Speed. The patch adds one comparison to each change of the list of files, so I expect no cost, but that's **not measured**. Its coverage isn't measured either.

All results are in `results/patch/`. The order is forced by `ss order`, the repeated runs by `ff.sh`, and `engine.sh` builds with the engine as published.

# Storage speed: fjall 3.1.13 and redb 5.0.1 (V1 to V6)

Measured 29 and 30 December 2026 on an Apple M5 Max (18 cores, 128 GB, macOS), and in a Linux container (kernel 7.0.14, Docker Desktop's virtual machine). **Nobody has reviewed this work yet.** The numbers compare the two engines with each other on a busy laptop. They don't promise anything about a server.

"redb" below means two-phase commit plus the integrity check on every open, unless a line says "default commit". "fjall" means the flushed LSN in every batch, an idle marker, and the journal check before opening.

## Verdict

| Mark | fjall | redb, two-phase | redb, default commit (for comparison) |
|---|---|---|---|
| **V1** checksum and LSN at most 10% | **Pass** with xxh3, unseeded: writes +2.6%, point read +2.9%, 200 rows +4.8%. **Fail** with crc32c: 200 rows +23.9% | Write cost not measured with two-phase, see next column | **Pass, only just**, with xxh3, unseeded: writes no difference, point read no slower, 200 rows +8.7% (95% range 5.8 to 10.7). **Fail** with crc32c (+63.4%) and seeded xxh3 (+14.2%) |
| **V2** one writer, p99 under 2 flushes | **Not met reliably**: 9 of 31 rounds taking turns with redb, 17 of 24 with only fjall running. A bare 1 KB flush only managed 22 of 31 and 21 of 24 | **Fail**: 0 of 31. It flushes twice, so its *median* is already over the mark | Fail: 6 of 31 |
| **V3** 64 writers, p99 under 25 ms | **Not met reliably**: 12 of 39 rounds taking turns with redb (median p99 36.4 ms), but 23 of 24 with only fjall running (10.4 ms) | **Fail**: 0 of 40, median p99 90.4 ms. Not run alone | Fail: 0 of 40, 107 ms |
| **V4** load 200 rows, p99 under 5 ms | **Pass** when nearly idle (3.0 ms). **Not reliably** beside 64 writers: 7 of 10 rounds, median p99 3.2 ms, worst round 30. **Fail** with nothing in memory (3 of 5 rounds over, median 6.1 ms) | **Pass** idle (0.6 ms). Beside 64 writers 9 of 10 rounds, median p99 2.0 ms, worst round 5.7. **Fail** with nothing in memory (5 of 5 rounds over, median 10.0 ms) | Pass idle (0.6 ms). Beside writers 9 of 10 rounds |
| **V5** open 1 million rows after a kill, under 5 s | **Not reliably** with the default journal limit: 7 of 11 rounds, medians 4.89 and 7.91 s in two sessions. **Pass** with the limit at 128 MB: 6 of 6 rounds, median 3.0 s. 10 million rows with the default: 4.1 s, one round took 32 s | **Fail** cold: 0 of 5 rounds, median 6.0 s, and **66 s** for 10 million. 1.1 s and 13.8 s if the file is already in memory | not measured |
| **V6** data 3 times memory, no stall over 1 s, not killed | **Fail**: killed for memory in 8 of 13 runs that held a snapshot, 0 of 7 without one. Stalls over 1 s in 6 of 14 runs | **Fail** on stalls: 9 of 13 runs (worst 3.0 s). Never killed, at most 236 MB | not measured |

**Neither engine passes everything, and each has a serious problem with a snapshot held for long:**

- **fjall keeps everything written since the snapshot in memory** until it's released, about 1.4 KB for each move here. At 10,000 moves a second a 1 GB container was dead within 30 seconds of taking the snapshot. I found no setting that limits it.
- **redb keeps every old page in the file**, about 28 KB for each move. A million moves turned 0.7 GB into 28 GB.

**Recommendation: fjall, on two conditions, with 8-byte unseeded xxh3 as the checksum and the journal limit set to 128 MB.**

1. It passes the damage tests (S1 to S4), which the other prototype decides.
2. Nothing in Lotaki holds an engine snapshot for long: no backup, index build, move or branch. The plan's own LSNs and `past` could serve a fixed moment through many short snapshots instead. **That isn't built or measured**, and it should be tried before this choice is final.

What the choice rests on, all from alternated runs:

- Grouped writes: two-phase redb does 0.23 times as many commands a second as fjall with 64 writers (middle half of 39 rounds 0.18 to 0.28, lower in 39 of 39). Its p99 was higher in 38 of 39.
- Opening after a kill: redb's time grows with the database (6 s for 1 million rows, 66 s for 10 million), fjall's with the journal.
- `soon` works on fjall and can't on stock redb.
- The 128 MB journal limit: opening after a kill took 3.0 s instead of 7.9 s, with no measurable cost in speed (see V5).

What fjall costs in return, also measured: board loads take 2.4 to 3.1 times as long from memory, it needs far more memory (up to 953 MB against 236 MB in a 1 GB container without a snapshot, both with a 128 MB cache), its file is bigger after many updates with no snapshot held (2.05 against 1.34 times the data), and it doesn't give all the space back.

If fjall fails the damage tests, redb is not a drop-in fallback at these marks. The opening time and the growth under a snapshot would both need a different plan.

## Did the runs do their work?

- `cargo test --release`: 4 of 4 pass, rerun at the end with the final source. All 9 value formats round trip. The checksum formats catch every single-bit flip and a value moved to another key, while the formats without a checksum miss them, which is the control. Both engines (3 configurations, 9 formats) match a model after clashing writers, through an old snapshot and after reopening. The journal check refuses a damaged or zeroed batch at every one of 19 positions, and accepts a torn last batch.
- After each lane run the number of acknowledged moves was compared with the number of log records. They were equal every time the check ran. It **didn't run** in the sessions that hit my two-minute limit: `lane-w64-b`, `lane-w64-e`, `lane-w64-read-b`, `linux-lane-w64-full`, and for one or two variants in `lane-paced`, `lane-w64-f`, `sj-lane-w1-3` and `linux-lane-w1-data`.
- After a kill, no acknowledged write was missing. fjall had up to 64 more than were acknowledged, which were in flight. redb had exactly the acknowledged ones.
- After V6: 6,000,000 rows and 12,000,000 index entries in both stores, log and commit counts equal.
- **The harness notices a 20% difference.** A variant that does every fifth operation twice measured +17 to +20% on reads and +16 to +26% on writes. A twin of the baseline measured within 2.4%. In lanes the same control gave 0.83 times the commands per second.
- **The memory limit is real.** redb with its default 1 GB cache in a 1 GB container was killed within 13 seconds both times I ran it, and the harness reported it (`results/v6-control.jsonl`).

## Which flush each engine really uses

Counted by intercepting the calls, for 100 commits:

| | macOS | Linux |
|---|---|---|
| fjall, `SyncAll` | 100 `F_FULLFSYNC` | 100 `fsync` |
| fjall, `SyncData` | same as above (read, not run) | 100 `fdatasync` |
| redb, default commit | 100 `F_FULLFSYNC` | 100 `fdatasync` |
| redb, two-phase | 200 `F_FULLFSYNC` | 200 `fdatasync` |

On macOS everything uses the full flush to the disk, and nobody uses plain `fsync`, which returned in 0.03 ms against 3.9 ms here and so can't be the same promise. On Linux fjall's `SyncAll` and redb use **different** calls. That's why fjall was run both ways there.

## V1: checksum and LSN on every value

LSN 8 bytes, crc32c 4 bytes, xxh3 8 bytes, on every value in every keyspace. That includes `log` and `commit`, whose key already holds the LSN, so it's the expensive way to do it. Everything was in memory, which is the worst case for a checksum. CPU time of the measuring thread, because wall time was too noisy at this load; the wall-time runs agree (`*-hot`, `*-hot2`). Each cell: median change against neither, and the 95% range of that median.

| | fjall write | fjall point read | fjall 200 rows | redb write | redb point read | redb 200 rows |
|---|---|---|---|---|---|---|
| neither | 27.7 µs | 3.68 µs | 47.6 µs | 31.4 µs | 1.66 µs | 18.9 µs |
| neither, twin (noise) | -0.8% | +1.2% | -0.7% | -2.4% | -0.6% | -1.8% |
| 20% extra (control) | +19.1% | +20.3% | +19.3% | +26.2% | +17.7% | +18.0% |
| LSN only | -0.3%* | +0.2% | -0.4% | not measured | -0.1% | -6.4% |
| crc32c only | +1.3%* | +2.4% | **+23.2%** | -2.1% | +0.4% | **+61.2%** |
| xxh3 only, seeded | +1.7%* | +2.1% | +5.4% | not measured | -3.2% | **+13.5%** |
| LSN + crc32c | -2.2% (-6.1..-1.0) | +3.5% | **+23.9%** (22.3..25.4) | +2.6% (-1.5..5.0) | +1.7% | **+63.4%** (59.2..67.0) |
| LSN + xxh3, seeded | +2.8%* | +3.6% | +6.7% (5.7..7.6) | not measured | -1.6% | **+14.2%** (11.5..17.1) |
| **LSN + xxh3, unseeded** | **+2.6%** (0.8..5.8) | **+2.9%** (1.6..3.8) | **+4.8%** (3.6..6.4) | **-0.7%** (-3.0..3.1) | **-2.9%** (-3.7..-2.2) | **+8.7%** (5.8..10.7) |

Rounds and load: fjall reads 339 at load 37 to 45, redb reads 549 at 46 to 59, fjall writes 97 at 21 to 30, redb writes 84 at 20 to 35. Cells marked * are from an earlier fjall write run (85 rounds, load 38 to 53) in which the engine buffered batches itself instead of handing them to the system. "Neither" was 24.6 µs there and LSN + unseeded xxh3 +1.6%.

- Writes are groups of 100 moves without a flush, where a checksum weighs most. The redb write figures use its default commit. Fjall write wall time for the chosen format: +5.2% (1.7 to 10.1).
- redb changes under about 6% are no difference: an LSN alone made its range read "6% faster", which only shows that shifting where rows fall on a page moves the result that much.
- Loading a whole board (index, then 200 point reads) costs +3.1% on fjall and nothing on redb with the chosen format.
- "Unseeded" means xxh3 over the value, combined with a small seeded xxh3 over the key and LSN. The ordinary seeded call builds a new 192-byte secret for every value over 240 bytes.
- crc32c did use the hardware (30.9 GB/s on large blocks). The `crc32c` crate has a fixed cost of about 24 ns per call:

| Checksum alone, median ns | 0 bytes | 80 | 400 | 4,000 |
|---|---|---|---|---|
| crc32c crate, hardware | 24.0 | 27.9 | 60.0 | 220.6 |
| crc32c, direct instructions | 1.8 | 5.8 | 39.2 | 476.1 |
| xxh3, seeded | 8.5 | 16.0 | 30.6 | 152.4 |
| xxh3, unseeded | 7.9 | 13.7 | 23.5 | 147.6 |

A row here is about 420 bytes. The direct crc32c wasn't tried inside the engines.

**Size on disk**, 1 million cards, MB:

| | raw | fjall | redb |
|---|---|---|---|
| neither | 549.5 | 514.2 | 616.4 |
| LSN | 573.5 | 551.3 (+7%) | 642.3 (+4%) |
| crc32c | 561.5 | 562.7 (+9%) | 629.5 (+2%) |
| xxh3 | 573.5 | 575.6 (+12%) | 642.3 (+4%) |
| LSN + crc32c | 585.5 | 576.2 (+12%) | 654.6 (+6%) |
| LSN + xxh3 | 597.5 | 589.5 (+15%) | 667.0 (+8%) |

fjall compresses, and checksums don't compress. One build each. The LSNs were all 0 after the import, so they compress unusually well here.

## V2: moving a card, one writer

31 rounds of 2.3 to 2.4 s in 5 sessions, load 15 to 73, order rotated each round. Median of the rounds and the range, in ms.

| macOS | p50 | p99 | commands a second | rounds under 2 flushes |
|---|---|---|---|---|
| 1 KB write and full flush, no engine | 3.94 (3.05..5.37) | 6.93 (4.04..21.79) | 247 | 22 of 31 |
| 12 scattered pages and full flush | 4.18 (3.89..5.77) | 7.37 (4.42..34.02) | 226 | 19 of 31 |
| fjall, plain | 4.04 (3.12..8.82) | 9.15 (4.18..29.00) | 229 | 10 of 31 |
| **fjall, flushed LSN in each batch** | 4.07 (3.16..8.30) | 9.58 (4.48..30.91) | 224 | 9 of 31 |
| redb, default commit | 5.27 (4.12..11.39) | 11.72 (5.23..44.20) | 175 | 6 of 31 |
| **redb, two-phase** | 9.81 (8.08..18.65) | 18.00 (10.07..53.45) | 97 | 0 of 31 |
| fjall with 20% extra (control, 24 rounds) | 4.68 (4.00..6.71) | 9.86 (4.93..32.21) | 198 | 7 of 24 |

- The mark is read as twice the *median* bare flush of the same round. Read as twice its p99, fjall meets it in 23 of 31 rounds, default redb in 20, two-phase redb in 5.
- 24 more rounds of fjall alone (`sj-lane-w1-*`, load 10 to 34): p50 3.12, p99 5.12 ms, 319 a second, 17 of 24 under two flushes, while the bare flush managed 21 of 24.
- **The flushed LSN costs fjall nothing measurable**: 1.01 times the commands a second (middle half 0.94 to 1.10), p99 1.09 times (0.81 to 1.26).
- **Two-phase commit costs redb almost half its speed**: 0.58 times the default (0.55 to 0.69), lower in 31 of 31 rounds.
- The earlier 247 to 272 commands a second for fjall and 220 to 228 for redb with its default commit sit between what fjall did here in the shared (224) and fjall-only (319) sessions. redb with its default commit came out lower (175) with this workload.
- The idle marker (50 ms after the last write) doubles the flushes for someone who writes slowly: 209 markers for 214 writes. No write got visibly slower (p99 9.9 ms with it, 18.8 without, in one session, too noisy to call a gain).

**Linux container**, 1 writer, 5 rounds, load 17 to 19, median p50 / p99 / per second:

| | session A | session B |
|---|---|---|
| 1 KB and `fdatasync` | 0.35 / 2.09 / 1,976 | 0.12 / 0.99 / 5,813 |
| fjall safe | `fsync`: 0.85 / 6.43 / 682 | `fdatasync`: 0.78 / 7.60 / 870 |
| redb, default | 1.22 / 5.25 / 680 | 0.79 / 4.20 / 928 |
| redb, two-phase | 1.20 / 8.04 / 560 | 1.03 / 7.73 / 712 |

No engine met V2 there (fjall plain once in 5 rounds). The virtual disk answers a flush in 0.1 to 0.4 ms, so I don't trust it to reach real storage. With one writer, no difference between fjall and redb there is larger than the spread.

## V3: 64 writers

39 or 40 rounds for each engine in 6 sessions, load 29 to 98, groups of about 35 to 40. Median and range, ms.

| macOS | p50 | p99 | commands a second | rounds under 25 ms |
|---|---|---|---|---|
| fjall, plain | 9.7 (5.1..21.3) | 29.0 (9.9..145.4) | 5,998 (1,895..10,597) | 17 of 39 |
| **fjall, flushed LSN** | 10.2 (4.9..20.6) | 36.4 (10.6..1,043) | 5,398 (1,367..11,036) | 12 of 39 |
| redb, default | 45.5 (22.1..189.9) | 107.0 (42.8..811.0) | 1,416 (250..2,676) | 0 of 40 |
| **redb, two-phase** | 51.1 (25.9..128.4) | 90.4 (48.9..1,223) | 1,219 (296..2,188) | 0 of 40 |

fjall with the flushed LSN met the mark this often, by load average:

| Load | under 30 | 30 to 45 | 45 to 60 | over 60 |
|---|---|---|---|---|
| taking turns with redb in one process | 0 of 1 | 5 of 9 | 6 of 15 | 1 of 14 |
| only fjall running (`sj-lane-w64-*`) | 8 of 8 | 6 of 6 | 6 of 6 | 3 of 4 |

- **Load isn't the whole reason.** At the same load fjall did much better in its own sessions: 10,875 commands a second, p99 10.4 ms. Those also had a faster bare flush (3.1 against 4.0 ms) and fresh stores, and no redb files open beside them. I didn't separate those causes. Lotaki would run one engine, so the second row is closer to real use, but **redb never got a session of its own**. Compare the engines only through the first table. redb's best round there was 48.9 ms.
- The flushed LSN makes no difference larger than the spread here either: commands 0.96 times (0.83 to 1.11), p99 1.09 times (0.75 to 1.50).
- Two-phase commit costs redb less with 64 writers (0.85 times the default, 0.75 to 0.94) than with one. So most of its time isn't spent on the second flush. I didn't measure where it goes.

Commands a second at each number of writers, median of the rounds:

| macOS | 1 | 8 | 64 | 256 |
|---|---|---|---|---|
| fjall, flushed LSN | 224 | 746 | 5,398 | 9,207 |
| fjall, plain | 229 | 783 | 5,998 | 11,868 |
| redb, default | 175 | 359 | 1,416 | 1,757 |
| redb, two-phase | 97 | 292 | 1,219 | 1,946 |
| p99 ms, fjall safe / redb two-phase | 9.6 / 18.0 | 32 / 65 | 36 / 90 | 164 / 357 |

8 and 256 writers: one session of 7 rounds each, load 13 to 80 and 40 to 52, p99 pooled over the session.

**Linux container**, 64 writers and 2 board readers, load 15 to 20: with fjall on `fsync` (4 rounds) fjall safe did 7,348 a second with p99 46 ms (1 of 4 rounds under 25), redb two-phase 3,920 and 57 ms (0 of 4). With fjall on `fdatasync` (5 rounds) the virtual disk itself had a bad spell (a bare flush took up to 293 ms): 4,393 and 35 ms against 76 and 982 ms. Those two sessions can't be compared with each other, so **whether `fdatasync` helps fjall is not measured**.

## V4: loading a board of 200 cards

Index scan, then 200 point reads, checksums checked. p50 / p99 in ms.

| macOS | nearly idle, pooled (load 21..35) | beside 64 writers, median of 10 rounds (load 37..71) | nothing in memory, median of 5 rounds (load 20..28) | same boards again |
|---|---|---|---|---|
| fjall, flushed LSN | 0.48 / 3.04 | 0.71 / 3.21 (p99 0.97..30.3) | 2.57 / **6.13** (4.4..18.5) | 0.54 / 0.83 |
| fjall, plain | 0.58 / 1.63 | 0.70 / 3.33 (1.00..23.7) | not measured | not measured |
| redb, two-phase | 0.18 / 0.62 | 0.24 / 1.96 (0.97..5.73) | 1.19 / **9.96** (7.8..16.5) | 0.19 / 0.31 |
| redb, default | 0.17 / 0.56 | 0.23 / 2.31 (0.49..5.10) | not measured | not measured |

Pooled over the first five rounds beside writers, fjall's p99 was 8.3 ms and redb's 1.4: a few bad rounds decide it.

From memory, redb loads a board in about a third of fjall's time. From disk the medians favour redb and the 99th percentiles overlap. A redb board from disk that takes under 5 ms at p99 didn't happen in any round.

In the Linux container beside 64 writers the median round p50 was 0.5 to 0.6 ms for fjall and 0.2 ms for redb, with single rounds past 100 ms for both.

## V5: opening after the process was killed

SIGKILL in the middle of writes with 64 clients. 5 rounds each, engines alternating. Seconds until the store answers, checks included, median and range.

| 1 million rows, load 44 to 62 | cold | warm |
|---|---|---|
| fjall, 60 MB journal | 0.30 (0.25..0.86) | |
| fjall, 268 MB journal | 2.96 (2.42..3.46) | |
| **fjall, 524 MB journal** | **4.89 (3.82..5.01)**, the check is 0.61 of it | 3.58 (3.22..5.39), check 0.07 |
| fjall, 524 MB, no journal check | 4.29 (3.23..9.20) | |
| fjall, clean close | 0.34 (0.31..0.96) | |
| **redb, killed, integrity check** | **6.03 (5.07..8.05)** | 1.08 (1.06..1.46) |
| redb, killed, no integrity check | 5.64 (5.22..7.44) | 1.07 (0.98..2.28) |
| redb, killed, check, 1 GB cache | 4.98 (4.81..7.97), 1,003 MB of memory | |
| **redb, clean close, integrity check** | **5.31 (5.09..7.15)** | 1.06 (1.02..2.03) |
| redb, clean close, no check | 0.41 (0.37..0.56) | |

| 10 million rows (5.7 and 7.1 GB), load 33 to 64 | cold | warm |
|---|---|---|
| **fjall, 524 MB journal** | **4.06 (3.57..32.49)** | |
| fjall, 524 MB, no journal check | 3.57 (3.09..28.07) | |
| fjall, clean close (4 rounds) | 0.48 (0.44..2.80) | |
| **redb, killed, integrity check** | **66.1 (47.0..103.1)** | 13.8 (10.6..25.9) |
| redb, killed, no integrity check | 53.0 (44.0..62.0) | |
| **redb, clean close, integrity check** | **56.6 (41.9..66.8)** | |
| redb, clean close, no check | 5.34 (3.97..9.01) | |

- **fjall's time follows its journal**, not the rows. The journal may grow to 512 MB by default. A lower limit shortens it:

| Same 450,000 moves, then killed, 1 million rows | limit 512 MB (default) | limit 128 MB |
|---|---|---|
| journal left behind | 489 MB | 188 MB |
| open, cold, check included, 6 rounds, load around 60 | 7.91 s (4.04..12.63) | **3.03 s (1.72..4.87)** |
| of which the journal check | 1.23 s | 0.63 s |
| memory while opening | 180 MB | 117 MB |
| 64 writers, 24 rounds | 10,875 a second, p99 10.4 ms | 1.03 times (0.97 to 1.07), p99 0.98 times (0.90 to 1.12): no difference |
| 1 writer, 24 rounds | 319 a second, p99 5.1 ms | 1.02 times (0.97 to 1.08), p99 1.00 times: no difference |

  All 6 rounds at 128 MB were under 5 s, against 3 of 6 at 512 MB. This session was noisier than the one above, where 512 MB gave 4.89 s. What the lower limit does to file size and to reads over hours wasn't measured.
- **redb reads the whole file after a kill even without the integrity check.** So turning the check off only helps after a clean close.
- The journal check and the integrity check after a kill are both smaller than the spread of the whole open. The check's own time was measured separately: 0.61 s cold.
- One 32 s round and one 28 s round for fjall fell in the same stretch of the session. I don't know why.
- **How I know the cache was cold:** every open got a fresh APFS clone, which is a new file to macOS. `mincore` showed 0% of it in memory beforehand, and the process read as many bytes from the disk as the files hold (799 of 799 MB for redb). The warm control showed 100% and 0 MB. The disk's own cache can't be controlled.
- Memory while opening: fjall up to 239 MB, redb about 352 MB with a 256 MB cache.

## V6: data 3 times larger than memory

Linux container, 1 GB, no swap, 4 CPUs, 128 MB engine cache, 6 million cards (raw 3.6 GB; 3.1 GB on disk for fjall, 4.0 GB for redb). 64 writers, point reads and board loads together for 90 s, compaction running. "Snapshot" runs hold one snapshot for the middle 30 seconds.

| Run | fjall moves/s | p99 ms | worst ms | redb moves/s | p99 ms | worst ms |
|---|---|---|---|---|---|---|
| 1 | 10,179 | 40 | 635 | 1,538 | 336 | **2,068** |
| 2 | 1,206 | 201 | **2,362** | 595 | 338 | **2,040** |
| 3 | 1,413 | 181 | 793 | 426 | 502 | **1,896** |
| 4 | 1,814 | 139 | 359 | 1,539 | 181 | **2,551** |
| 1, snapshot | 1,289 | 177 | **1,171** | 540 | 322 | **1,758** |
| 2, snapshot | 1,437 | 150 | **1,964** | not run | | |
| 3, snapshot | 1,469 | 150 | **2,389** | 688 | 306 | **2,992** |
| 4, snapshot | 4,828 | 78 | **2,498** | 867 | 389 | **2,987** |
| highest memory, of 1,024 MB | 845 MB | | | 213 MB | | |
| board load p99, median of runs (range) | 447 ms (63..591) | | | 65 ms (25..139) | | |

Load 13 to 31. Memory is the engine's own; the system's file cache filled the rest of the limit.

Runs 5 to 7 came later, on freshly built stores, and the disk was faster. fjall wrote up to ten times as much:

| Run | fjall moves/s | worst ms | most memory | redb moves/s | worst ms | most memory |
|---|---|---|---|---|---|---|
| 5 | 4,692 | 838 | 643 MB | 1,278 | **1,279** | 236 MB |
| 6 | 12,594 | 542 | 923 MB | 1,557 | 530 | 170 MB |
| 7 | 12,486 | 576 | 953 MB | 1,618 | 113 | 170 MB |
| 5, snapshot | 13,231 | **1,960** | **killed at second 53** | 1,861 | **2,340** | 198 MB |
| 6, snapshot | 15,436 | 438 | **killed at second 44** | 2,657 | 590 | 221 MB |
| 7, snapshot | 9,298 | 764 | **killed at second 47** | 2,308 | 488 | 194 MB |

### Why fjall is killed

Counting six more snapshot runs made afterwards (`sj-mem-512-*`, `arena-default-*`), fjall with its defaults was killed in 8 of 13 snapshot runs and in none of 7 without. Every run that wrote more than 9,000 moves a second under a snapshot died. The slow ones survived only because the disk was slow. I tested four explanations:

| Tried | Result |
|---|---|
| **The held snapshot** | **Yes.** Same 1 million moves, no memory limit, 5 rounds without and 5 with a snapshot, alternated, 64 MB cache. Without: 366 to 445 MB throughout. With: 367, 648, 937, 1,193 and 1,468 MB after each 200,000 moves. Released: 570 MB. Rounds agree within a few MB |
| Journal limit of 128 MB | No. Killed in 2 of 2 runs |
| glibc's allocator (`MALLOC_ARENA_MAX=2`) | Not the cause, may help a little. Killed in 1 of 3 against 3 of 3, but two of those three runs were slower, so that isn't proof |
| The test program itself | No. redb runs under the same program and stayed under 236 MB |

The source explains it (read in lsm-tree 3.1.10, `version/super_version.rs`): each version of a keyspace holds its in-memory tables, and versions newer than the oldest snapshot are never dropped, even after those tables have been written to disk.

### The stalls

- fjall had a move over 1 second in 6 of 14 runs, redb in 9 of 13.
- From run 3 on, a separate thread did a bare 1 KB write and flush every 20 ms. Of 13 seconds with a stall, 12 had that bare flush stalled for as long: all 3 of fjall's and 9 of redb's 10. The last one (2,987 ms, bare flush 41 ms) was redb's own, two seconds after its snapshot was released.
- **That doesn't clear the engines.** The bare flush shares the disk with them, so their load may have caused it. With no engine running the same probe stalled over 1 s once in about 10 minutes (1.4 s). With one running it was about once every 2 minutes.
- fjall's stalls didn't come from holding the snapshot: in 13 runs the worst move while one was held took 384 ms. So **the stall mark has to be repeated on a real server**. The memory result doesn't: it was measured on macOS as well, without a container.
- With data bigger than memory redb's reads were faster and its writes slower. Board loads at p99, median of the runs: 25 ms against 347.
- After each set of runs both stores still held 6,000,000 rows and 12,000,000 index entries.

## Space after many updates

1 million cards, moves in groups of 256 with a flush each. Multiples are of the raw data at that moment.

**250,000 moves, 3 rounds each** (`churn250-*`):

| MB | raw | fjall | fjall, snapshot held | redb | redb, snapshot held |
|---|---|---|---|---|---|
| start | 598 | 582 (0.97x) | 582 (0.97x) | 667 (1.12x) | 667 (1.12x) |
| after the moves | 646 | 883 (1.37x) | 887 (1.37x) | 827 (1.28x) | **7,185 (11.1x)** |
| snapshot dropped, 12,800 more moves | 656 | | 1,029 (1.57x) | | 7,192 (11.0x) |
| log trimmed | 598 | 916 (1.53x) | 1,073 (1.80x) | 827 (1.38x) | 7,192 (12.0x) |
| compacted by hand | 598 | 866 (1.45x) | 927 (1.55x) | 736 (1.23x) | 737 (1.23x) |

All three rounds gave the same sizes, apart from 4 MB in one redb run, so these differences aren't noise.

**1 million moves, one run each** (`churn1m-*`), MB:

| | raw | fjall | fjall, snapshot held | redb | redb, snapshot held |
|---|---|---|---|---|---|
| start | 598 | 582 (0.97x) | 582 (0.97x) | 667 (1.12x) | 667 (1.12x) |
| 250,000 moves | 646 | 883 (1.37x) | 887 (1.37x) | 827 (1.28x) | 7,189 (11.1x) |
| 1,000,000 moves | 793 | 1,625 (2.05x) | 1,950 (2.46x) | 1,066 (1.34x) | **28,144 (35.5x)** |
| snapshot dropped, 12,800 more moves | 803 | | 1,763 (2.20x) | | 28,151 (35.1x) |
| log trimmed | 598 | 1,769 (2.96x) | 1,195 (2.00x) | 1,066 (1.78x) | 28,151 (47.1x) |
| compacted by hand | 598 | 1,259 (2.11x) | 804 (1.35x) | 737 (1.23x) | 736 (1.23x) |

- **redb never gave space back by itself.** Only `compact` did, all of it, in 13 to 19 s for this size. It needs the store to itself: no other readers or writers (read in the source).
- **fjall gives it back in the background, partly.** Even a full compaction left it at 1.35 to 2.11 times the data. I didn't find out why it varies, and the run that had held a snapshot ended up smaller at 1 million moves and larger at 250,000.
- **A held snapshot is what decides this for redb.** Its memory stays flat instead (112 to 133 MB against 94, one run each). Every group copies whole pages, and the snapshot keeps all the old ones: about 7 MB per group of 256 moves.

## What's wrong or unrealistic in the plan

1. **Long snapshots don't work on either engine.** The plan allows applications 5 minutes, and backups, index builds and moves longer, and says the cost is disk space. On fjall the cost is *memory*, and it kills the process. On redb it is disk: 106 seconds of moving cards under one grew the file by 27 GB. The plan needs another way to read a fixed moment, or a limit on what a snapshot may cost.
2. **"Move a card, one user" can't be met by two-phase redb.** Two flushes can't fit reliably under twice one flush. The mark also doesn't say whether "the disk's own flush time" is a median or a 99th percentile. On this machine a bare flush misses the median reading in 9 of 31 rounds.
3. **`soon` can't work on stock redb.** Its `Durability::None` keeps the write inside the process. I killed the process and the write was gone. fjall kept it. The plan promises "a program crash loses nothing".
4. **Turning off redb's integrity check wouldn't save its opening time** after a crash, because its own repair reads the whole file too.
5. **"Under 5 seconds" depends on fjall's journal limit**, which the plan never mentions. 128 MB met it here and cost no speed.
6. **The checksum has to be computed on the commit thread**, if it covers the LSN, because that's where the LSN becomes known. The plan has callers prepare the values. In V1 it's included in the write cost.
7. **The journal check needs one more rule**: an unreadable start of the *oldest* journal must count as damage. My first version missed that case, and a test found it.
8. **The idle marker doubles the flushes** of a slow writer.
9. **redb's default cache is 1 GB.** It has to be set, or a small container gets killed.
10. **Board loads under 5 ms (p99) aren't realistic from a cold disk** with 200 separate reads, on either engine. The plan should say whether the goal is for data in memory.

## Not measured

Don't use any of these as a reason to choose something.

- A real server, a real power cut, a disk other than this laptop's. redb in a session of its own.
- fjall with more or fewer workers, or other memtable sizes (a memtable size is fixed when the store is created). Whether many short snapshots fix its memory use.
- The journal limit's effect on file size and on reads over hours.
- redb's `set_quick_repair`, which should shorten opening after a crash by saving more on each commit. This is the first thing to try if redb is still wanted.
- A custom redb storage backend that would make `soon` possible.
- crc32c with direct instructions inside an engine, and 4-byte xxh3 for writes.
- V1 writes with redb's two-phase commit.
- The cost of `past`, `past_order`, `link`, `once`, conflict windows and hooks. The prototype writes only `row`, `index`, `log`, `commit` and `meta`, so real commands will be slower.
- Whether data survives damage. That's the other prototype.

## Things that could have skewed this

- The load average was between 5 and 98, from other work. Variants alternate inside every session, so comparisons hold better than absolute numbers. p99 values are the least reliable.
- The 1-million-move growth runs and the builds ran **without the shared lock**, so they may have disturbed other prototypes' timings around 00:47 to 00:59 on 30 December, and part of my own Linux sessions were cut off at two minutes.
- The redb growth run with a snapshot reached 28 GB. Together with my other data that **went over the 30 GB limit** for about three minutes. The file is deleted.
- redb's snapshot run 2 in V6 is missing because I restarted the script to add the disk probe. My first draft said fjall was never killed: that only held while the disk was slow.
- V6 runs follow each other on the same store, so later runs start from a bigger, more scattered file.

## Repeat it

All in `/private/tmp/claude-501/s/611062688535/scratchpad/proto/storage-speed`. Scripts take the shared lock themselves unless noted. The databases are deleted; the first block makes them again.

```bash
cargo build --release && mkdir -p data/test && TMPDIR=$PWD/data/test cargo test --release
./build-v1.sh; for e in fjall redb1; do target/release/speed build --engine $e --dir data/v1-$e-lsn+mix --fmt lsn+mix --cards 1000000 --cache 512; done; ./clones.sh   # no lock
F="none none2 ctrl20 lsn crc xxh lsn+crc lsn+xxh lsn+mix"
FORMATS="$F" ./v1.sh read fjall 1024 v1read-fjall-cpu --secs 95       # and redb1
FORMATS="none none2 ctrl20 lsn+crc lsn+mix" FLAGS=",n" ./v1.sh write fjall 1024 v1write-fjall-buffer --secs 70
FORMATS="none none2 ctrl20 crc lsn+crc lsn+mix" FLAGS=",n" ./v1.sh write redb1 1024 v1write-redb1-cpu --secs 75 --groups 4
./lanes-all.sh; X20=1 ./lane.sh lane-w1-c 1 6 2400; ./lane.sh lane-w64-b 64 7 2400; ./lane.sh lane-w64-c 64 7 2400
X20=1 ./lane.sh lane-w1-d 1 6 2400; ./lane.sh lane-w64-d 64 6 2400; ./lane.sh lane-w64-read-b 64 5 2600 --readers 3
./boards.sh                                                   # run as ./lock.sh ./boards.sh
./v5-states.sh 1000000 1m;  ./v5-open.sh 1000000 1m 5 > results/v5-1m.jsonl
JOURNALS=500 ./v5-states.sh 10000000 10m; SLICES="fjall-big big1 big2 big3 big4" ./v5-open.sh 10000000 10m 5 > results/v5-10m.jsonl
   # v5-states makes 10m-fjall-clean from the 64 MB state, which 10m skips: copy 10m-fjall-j500 and open it once instead
docker build -t lotaki-proto-storage-speed:1 . && RUNS="1 2 3 4" ./v6.sh   # after building both stores in the volume, see linux.sh and results/linux-build.jsonl
./linux-lane.sh && ./disk-alone.sh
./small-journal.sh; ./arena.sh; ./hold.sh                     # journal limit, allocator, memory under a snapshot; hold.sh needs CARGO_TARGET_DIR=target3 cargo build --release
X20= ./lane.sh lane-w64-e 64 7 2300; ./lane.sh lane-w1-e 1 7 2300; ./lane.sh lane-w64-f 64 7 2300
./churn-rounds.sh; ./churn.sh redb2 1 1000000                 # the second needs 30 GB and takes no lock
```

Tables: `python3 verdicts.py` (V2, V3), `python3 ratio.py results/<file>.jsonl cpu` (V1), `python3 sums.py`, `python3 lanes.py results/<files>`, `python3 opens.py results/v5-1m.jsonl`, `python3 v6-table.py`, `python3 stalls.py` (V6), `python3 sj.py` (journal limit). Raw results are in `results/`.

## Only read, not run

- fjall's defaults (512 MB of journals, 64 MB memtables, 4 workers, when it pauses writers), redb's 1 GB default cache (the kill in the control agrees with it), and that `compact` needs the store to itself.
- Rust's standard library mapping both `sync_all` and `sync_data` to `F_FULLFSYNC` on macOS. The call counts above confirm it for the paths used here.
- [The plan](/Users/xraph/Work/xraph/lotaki/docs/storage-core-plan.md) and the rules in `PROTOCOL.md`.

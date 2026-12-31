# Can fjall 3.1.13 or redb 5.0.1 be trusted with saved data?

A throwaway prototype for piece 0.4, run on 29 and 30 December 2026. S1 to S4 are defined in [protocol.md](protocol.md). Nobody independent has reviewed it yet. The raw output is in `storage-safety-results/`, and the programs are in `storage-safety-code/`. The commands at the end are meant for the folder they were written in.

## Verdicts

"As planned" is the workaround exactly as `storage-core-plan.md` describes it. "Changed" is the version in the next section.

| | fjall, as planned | fjall, changed | redb, two-phase commit + integrity check on open |
|---|---|---|---|
| S1 damaged files | **Fail** | **Pass** | **Pass** |
| S2 power cuts | **Fail** | **Pass** | **Pass**, if Lotaki flushes the folder that holds a new file |
| S3 failed flush | **Fail** | **Pass** | **Pass** |
| S4 Linux and macOS | Same kinds of failure on both | **Pass** for what ran on macOS, which was sampled | **Pass** for what ran on macOS, partly sampled |

By the protocol's rule ("an engine fails if any of S1 to S3 fails with the workaround the plan describes") **fjall fails, and redb passes**. The plan doesn't mention the folder flush redb needs: creating its file in place, without that flush, lost acknowledged saves in 12 of 508 simulated states. The changed workaround closes every hole I found in fjall, but it's a bigger piece of work than the plan's three steps, and it depends on fjall's private file format.

Two things count against redb that the four marks don't cover. Both were run:

- `soon` on redb loses data when the *process* is killed. The plan promises it doesn't.
- redb doesn't check pages when it reads them. Damage that happens after the check on open is served as silently wrong answers. fjall reported or didn't touch every such byte.

## What the changed fjall workaround has to do

Each item answers a failure seen in a test. They were tested in groups, not one at a time, so some may turn out to be more than is needed.

1. **Check the order too, not just "was it flushed".** fjall's checksum covers a batch's contents, not its header. The header holds the sequence number. One flipped bit there makes an old batch win, or a new one get skipped, and the batch still reads as fine. So each batch also records its LSN and the engine's previous sequence number, and the check wants LSNs without gaps and sequence numbers that only go up. `db.visible_seqno()`, which I used for this, is hidden from fjall's documentation.
2. **Give the "flushed up to" note its own checksum and look for it everywhere**, also inside batches that can't be read as a whole.
3. **Refuse a damaged sealed journal**, and refuse when there's no journal at all.
4. **Allow for deleted journals.** After a power cut some deletions can be on disk and others not, so there can be a legitimate gap. Then open, and check that the tables hold every missing LSN.
5. **Pad the idle batch** past the next 4 KB boundary. A small one shares a block with the last real write, and one bad block takes both.
6. **Check each keyspace's version file** against the checksum in its `current` file. fjall stores that checksum and never looks at it.
7. **Cut off an unfinished last batch before fjall opens** (write a shortened copy, flush, rename). Otherwise fjall sometimes refuses a healthy database after a power cut. The plan says "without changing it", and that can't be kept.
8. **Create a lane in a temporary folder, copy every file with our own flushes, then point to it.** fjall never flushes the `keyspaces` folder and hides some failed flushes while it creates files.
9. **After a failed flush, don't reopen the old files.** Read everything from the handle that's still open and write it to new files. Or copy the files, flushing each one, and open the copy.
10. **On every open, flush all folders and copy the journals to new files first.** If the process dies right after a failed flush, the next one can't know it happened.

## S1: damaged files

One test damages one byte (one flipped bit, 0x00 or 0xFF) or one 4 KB block (zeroed, random, or torn at each 512 bytes), opens the database and compares every key read, range and read through the index with what was acknowledged. "Silent" means a wrong or missing answer without an error. Panics and aborts count as errors.

**Linux, every byte of every file:**

| Engine and checks | Files | Cases | Silent |
|---|---|---|---|
| fjall, no check (control) | crash: 3 journals, tables, a compaction | 78,863 | **6,089** |
| fjall, plan's check | same | 78,863 | **481** |
| fjall, changed | same | 78,863 | 0 |
| fjall, plan's check | clean close, small idle batch | 79,289 | **499** |
| fjall, changed but small idle batch | same | 79,289 | **9** |
| fjall, plan's check | crash, padded idle batch | 104,270 | **513** |
| fjall, changed | same | 104,270 | 0 |
| fjall, plan's check | clean close, everything in tables | 94,722 | **80** |
| fjall, changed | same | 94,722 | 0 |
| fjall, plan's check | crash, long `soon` runs, small idle batch | 57,893 | **440** |
| fjall, changed but small idle batch | same | 57,893 | **2** |
| fjall, plan's check | an old journal whose deletion never reached the disk | 38,394 | **7**, and it refused the undamaged files |
| fjall, changed | same | 38,394 | 0 |
| fjall, changed | four tiny lanes with a padded idle batch, journal only | 112,570 | 0 |
| redb two-phase, no integrity check (control) | clean close, idle commit | 294,235 | **2,657** |
| redb two-phase, integrity check | same | 294,235 | 0 |
| redb two-phase, integrity check | crash | 296,186 | 0 |
| redb two-phase, integrity check | crash, `soon` runs, idle commit | 581,834 | 0 |

Losing the last batch before anything recorded it as flushed is the plan's one exception, and isn't in the last column. For the first fjall row group that was 942 cases with the changed check. For redb with two-phase commit it was one case: a damaged byte 9, which picks the current header. With **one-phase** commit it was 28,919 of 296,186, with or without the integrity check. That confirms what the plan says about redb's default.

**macOS, every 7th byte and every block:** The pattern is the same as on Linux.

| Files | Cases per setup | fjall, plan's check | fjall, changed |
|---|---|---|---|
| crash | 11,445 (no check: 963 silent) | 84 | 0 |
| clean close, small idle batch | 11,509 | 87 | 9 |
| crash, padded idle batch | 15,108 | 87 | 0 |
| everything in tables | 13,678 | 10 | 0 |
| `soon` runs, small idle batch | 8,369 | 58 | 2 |

| Files | Cases per setup | redb, no integrity check | redb, integrity check |
|---|---|---|---|
| crash | 42,527 | 0 | 0 |
| clean close, idle commit | 42,252 | 379 | 0 |
| `soon` runs | 83,530 | not run | 0 |

Test files leave out the 64 MB of zeros at the end of a journal. 101 cases gave the same counts with them in.

**fjall's own 64 MB journals.** The runs above use a copy of fjall that starts a new journal at 2,500 bytes. That one constant is the only change. With the original 64 MB: 304 sampled cases on a sealed journal, 12 silent without a check, 0 with the plan's or the changed one. The samples were too far apart to hit a header.

**Damage while the database is open** (Linux, one bit in every byte of the table files or the redb file, then every read):

| | Cases | Error | Right | Silent |
|---|---|---|---|---|
| fjall | 20,104 | 6,739 | 13,365 | 0 |
| redb | 143,360 | 7,132 | 134,700 | **1,528** |

Smallest failing sequences:

- **Everything vanishes:** `D D D F D`, flush all keyspaces, close, delete the journals. fjall opens and shows an empty database, with all rows still in its tables. Seen for real after a failed flush, below.
- **Old value wins:** two batches, flip a bit in bytes 5 to 12 of a batch header.
- **Nothing left to notice:** `D D D`, then the plan's small idle batch, close, zero the first 4 KB of the journal. Everything fits in that block, so the database opens empty.
- **Gap in the middle:** two journals, damage any byte of the first. fjall cuts it there and carries on with the second.

## S2: power cuts

`rec/` records every write, truncate, rename, create, delete and flush the process makes. From that, `ss cuts` builds what a disk could hold at each point: everything flushed, plus nothing, one, all but one, or random parts of the rest, whole or torn at 512 bytes or 4 KB. Folder entries need a flush of their folder. Each state is opened, checked, written to again, closed and checked again.

**The recorder misses nothing:** replaying each recording gives byte-for-byte the files the engine left. Leaving out one write is noticed. On Linux the counts also match the kernel's own (strace) exactly: 489 writes, 296 flushes, 109 creates, 31 renames, 72 deletes and 6 truncates for fjall. For redb 502 writes, 85 flushes, 4 truncates.

| Linux | States | Failed |
|---|---|---|
| fjall, no check | 21,313 | **57** healthy databases refused |
| fjall, plan's check | 21,313 | **755** healthy databases refused |
| fjall, changed (1 to 8) | 21,313 | 0 |
| fjall, changed (1 to 10) | 21,334 | 0 |
| fjall, changed, second power cut during recovery or the saves after it | 15,241 | 0 |
| fjall, changed, original 64 MB journals | 8,255 | 0 |
| fjall, letting fjall create the lane in place, no checks | 1,980 | **153** silent after a save |
| fjall, letting it create the lane itself, changed checks | 15,639 | 0 silent, **5,297** refused because a keyspace folder is gone |
| fjall, no check / plan's check / changed, on a disk that keeps folder changes at once | 3,086 each | **17** / **21** / 0 refused |
| fjall, same three, on a disk that keeps writes in order | 10,125 each | **3** / **61** / 0 refused |
| redb, two-phase, integrity check | 11,220 | 0 |
| redb, one-phase | 11,111 | 0 |
| redb, second power cut | 4,941 | 0 |
| redb, creating its file in place | 508 | **12** silent after a save, 3 refused before |
| Control: `disk` doesn't flush, fjall / redb | 9,562 / 876 | 579 / 826 silent |
| Control: flushes ignored, fjall / redb | 17,339 / 7,034 | 705 / 623 silent |

macOS: fjall on every 5th state, redb on all of them.

| macOS | States | Failed |
|---|---|---|
| fjall, no check / plan's check / changed (1 to 8) | 2,406 each | 2 / 52 / 0 refused |
| fjall, changed (1 to 10) | 2,399 | 0 |
| fjall, changed, second power cut | 3,019 | 0 |
| fjall, creating the lane in place, no checks | 396 | 32 silent, 1 refused |
| redb, two-phase / one-phase | 6,881 / 6,779 | 0 |
| redb, second power cut | 4,941 | 0 |
| redb, creating its file in place | 508 | 12 silent, 3 refused |
| Control: `disk` doesn't flush, fjall / redb | 1,838 / 175 | 112 / 165 silent |
| Control: flushes ignored, fjall / redb | 3,414 / 1,406 | 157 / 128 silent |

- **57 refused without a check:** a torn, unfinished last batch whose structure still parses gets `JournalRecovery(ChecksumMismatch)` instead of being cut off (`batch_reader.rs:111` and `:129`). Real disks tear writes, so this can happen to anyone.
- **755 with the plan's check:** about 700 are legitimate gaps from journal deletions of which only some reached the disk. The rest are the torn last batch above.
- **Creation:** fjall makes `keyspaces/N` and never flushes `keyspaces`. redb never flushes the folder its file is in. On a simulated disk that keeps every folder change at once, nothing was lost after a save. On the two stricter ones, saved rows are gone. Which of them a real file system behaves like wasn't tested.

## S3: failed flushes

Each flush of a run fails once with an I/O error, one run per flush. Two kernels: unwritten data stays readable but never reaches the disk, or it's thrown away. Then the files are checked, and for the first kind, every power cut after the failure too.

| Linux, after the failure | fjall runs | Power cuts after it | Lost or refused | redb runs | Power cuts | Lost |
|---|---|---|---|---|---|---|
| Keep using the same handle | 238 | 60,955 | 0, all 3 further saves refused | 41 | 3,038 | 0, same |
| Process ends, files opened later | 238 | 59,195 | 0 | 41 | 3,038 | 0 |
| **Reopen and carry on** (also what a new process does) | 238 | 82,444 | **170 silent**, 729 refused | 41 | 7,322 | 0 |
| **Reopen, then write to new files (the plan)** | 238 | 359,845 | **443 silent**, 8,577 refused | 41 | 10,311 | 0 |
| Write to new files from the open handle | 238 | 300,758 | 0 | 41 | 9,270 | 0 |
| Copy the files, open the copy | 238 | 139,717 | 0 | 41 | 8,367 | 0 |
| Reopen with step 10 | 238 | 69,380 | 0 | not needed | | |

With the unwritten data thrown away, all runs opened right for both engines. Power cuts weren't simulated for that kind.

macOS: redb ran in full, with the same counts as Linux and nothing lost. For fjall all 238 flushes failed in turn, but only every 40th power-cut state was checked, and only for the kernel that keeps unwritten data readable.

| macOS, fjall | Power cuts | Lost or refused |
|---|---|---|
| Reopen and carry on | 2,093 | **4 silent**, 24 refused |
| Reopen, then write to new files (the plan) | 8,824 | **7 silent**, 188 refused |
| Write to new files from the open handle | 7,363 | 0 |
| Copy the files, open the copy | 3,421 | 0 |
| Reopen with step 10 | 1,638 | 0 |

**Why reopening loses data in fjall.** The new process sees data that never reached the disk and builds on it. A failed flush of a new journal means its folder was never flushed either. On reopening, fjall moves everything to tables and deletes the older journal. A power cut can then leave no journal, and fjall only sets its sequence number when it replays one (`db.rs`, `was_active_created`), so it hides every row in the tables. Before I made the check refuse that, the plan's recovery had about 1,100 silent cases. The rest come from a version file whose rename wasn't on disk yet when fjall deleted the journal it replaced.

**Why redb holds.** Two-phase commit flushes the data before it switches the header, so a failed flush can only lose the commit that failed. With one-phase commit, reopening and carrying on left 557 of 5,308 states refused as corrupt.

fjall doesn't carry on after a failed flush. It refuses every later write until it's reopened (`batch/mod.rs:109` to `:131`), and so does redb.

The last three fjall rows ran on the final code. The others ran on Linux before two late changes to my check, and "reopen and carry on" and the plan's recovery ran again on the final code on macOS.

Not simulated: a flush that fails during the recovery itself.

## S4: Linux and macOS, and what "flushed" means

| | Linux | macOS |
|---|---|---|
| fjall | `fsync` | `fcntl(F_FULLFSYNC)` |
| redb | `fdatasync` | `fcntl(F_FULLFSYNC)` |

All seen by the recorder. Both get there through Rust's `sync_all` and `sync_data`, which use F_FULLFSYNC on macOS.

A plain `fsync` on macOS only hands data to the drive. Apple's manual says the drive may write it much later and out of order, and that this is easily reproduced by cutting power. So `disk` would be false: a power cut could lose acknowledged saves. That's the "flushes ignored" control above. Lotaki has to use Rust's calls for its own files too, and never `libc::fsync`.

## Killed processes (60 random kills each, on Linux and again on macOS)

| | `disk` | `soon` | mixed |
|---|---|---|---|
| fjall | 0 lost | 0 lost | 0 lost |
| redb | 0 lost | **lost in 60 of 60, up to 2,614 saves (3,822 on macOS)** | **lost in 58 of 60 on both, up to 39 saves** |

redb keeps `Durability::None` commits in memory until the next flushed one. It has only `None` and `Immediate`, so nothing in between is available. A workaround (Lotaki's own file for `soon` batches, or flushing each one) wasn't built or tested.

## What's wrong in the plan

- "Reopen, write everything out to new files" loses saved data on fjall. The reopening does the damage.
- "Read the journal … without changing it" can't work alone. fjall refuses some ordinary power cuts unless Lotaki trims the tail.
- "If a later readable batch says the missing part had been flushed" misses header damage, damaged version files and missing journals, and wrongly refuses half-deleted ones.
- "A small empty batch" is too small. It has to end in a different 4 KB block.
- "fjall carries on writing to the same journal" isn't so within one process. It's true after a restart, and nothing tells the new process.
- "`soon` hands every batch to the operating system, so a program crash loses nothing" is false on redb.
- "Run its integrity check on every open" doesn't cover damage while the database is open.
- redb can panic or abort on damaged files, mostly without the integrity check, and fjall allocates whatever a damaged length says, up to 4 GB. Opening and reading damaged files needs a memory limit or a separate process.

## Costs: not measured

Nothing here says which engine or workaround is faster. The storage speed prototype has to measure each with and without:

1. Reading and checking all journals on open: 0, 1 and 8 full 64 MB journals. An active journal is preallocated, so also with 64 MB of zeros.
2. Copying the journals and flushing all folders on every open, same sizes.
3. Checking version files on open, with 5 keyspaces and 10, 1,000 and 10,000 tables.
4. The extra record in every batch: batch sizes of 1, 100 and 1,000 rows, time and bytes.
5. The padded idle batch: 8.3 KB and one flush each time a lane goes quiet, times the number of lanes.
6. redb's integrity check on open: 100 MB, 1 GB, 10 GB, cold and warm.
7. redb two-phase against one-phase: single commits and groups of 100 and 1,000.
8. Rebuilding a lane after a failed flush: 1 GB and 10 GB, by rewriting and by copying files, plus the disk space.
9. redb with every `soon` batch flushed, or with a separate file for them.

## Not tested

- A real power cut, or real ext4, xfs or APFS after one. Everything is simulated from recorded calls. Linux ran on tmpfs in Docker, on arm64.
- Two damaged places at once.
- A full disk, several writers, snapshots during damage, encryption, or databases over about 80 MB.
- macOS: every byte (only every 7th), every fjall power-cut state (every 5th and 40th), damage while open, fjall's original 64 MB journals, and fjall with unwritten data thrown away.
- The state after a flush that fails during recovery, and every random choice of unwritten data (at most 30 random states per point).
- Whether later fjall versions keep the same file format.
- A workaround for redb serving damage that happens while it's open. Lotaki's own checksum per value was in place in these runs and didn't catch all of it.

**Read, not run:** the line references above, redb's header rules, and what `fsync` does inside a drive.

## Repeat it

On macOS, in this folder: `cargo build --release`, `cc -O1 -Wall -dynamiclib -o rec/librec.dylib rec/rec.c -lpthread`, then

```
./mac.sh        # everything on macOS; 7 in it is the byte step, SAMPLE=n checks every nth power-cut state
```

On Linux:

```
docker run -d --rm --name lotaki-proto-storage-safety-1 --cpus 5 --memory 4g --tmpfs /w:size=1500m -v "$PWD":/p -w /p rust:1.95-slim-bookworm sleep 86400
docker exec lotaki-proto-storage-safety-1 sh -c 'apt-get update && apt-get install -y gcc strace && cc -O1 -Wall -shared -fPIC -o rec/librec.so rec/rec.c -ldl -lpthread'
./build.sh
./lin.sh ./s1.sh linux 1 5; ./lin.sh ./s2all.sh linux 5 10; ./lin.sh ./extra.sh linux; ./lin.sh ./big.sh linux; ./lin.sh ./count.sh
./lin.sh ./s3.sh fjall dstm DDSDfDDgDSSDFDD; for o in i i1; do ./lin.sh ./s3.sh redb $o DDSDDDSSDDID; done
./lin.sh ./tiny.sh linux 2
# a journal whose deletion didn't reach the disk
docker exec -e HALF=1 -e SHORT=1 -e WORK=/w -e FJALL_ROTATE_AT=2500 -e LIB=/p/rec/librec.so -w /p lotaki-proto-storage-safety-1 ./fast.sh ss damage fjall j,dstm 1:3/small DDDDDDfDDDDDDDfDDDDDDFDDDP crash 2 1 .jnl
# kinder disks
./lin.sh bash -c './rec.sh f fjall dstm 1:3/big DDSDSDfDDDSDgDDfDcDDSSSDFDDSDDfDD close; for m in ordered journaled; do ss cuts fjall d,dj,dstm /w/rec-f/log 1:3/big 2 2 $m 1; done'
```

A test whose `.done` file is in `results/` is skipped, so delete that first (for `mac.sh`, also `mac-s3-*.txt`). Every Linux run used tmpfs, where a flush costs nothing; checkers that only read results run without flushes (`fast.sh`).

Script letters: `D` disk batch, `S` soon batch, `I` idle batch, `P` padded idle batch, `B` 8 MB batch, `f` `g` `F` flush rows, index or all keyspaces, `c` compact. Options, as `src/engines.rs` lists them: `j` is the plan's check. `d` `s` `t` `m` `c` together are the changed workaround. `i` is redb's integrity check, `1` its one-phase commit, `n` skips the flush.

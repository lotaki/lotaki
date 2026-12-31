# Lotaki phase 0 prototypes: rules and pass marks

The source files of the prototypes end in `.rs.txt`, so that the engine's own checks don't take them for engine code. To run one, copy its folder somewhere else and take the `.txt` away.

Written 29 December 2026, before any prototype ran. Pass marks don't change afterwards. If one turns out to be badly chosen, report the result against it and say why it's wrong.

## Rules
- Throwaway code, only inside your own folder here. Nothing in /Users/xraph is edited: docs, dql, dtl, fabriq and the lotaki folder are read only. No git commits, pushes or repositories.
- Don't publish or post anything, bug reports to other projects included. Crates from crates.io and the official `rust` Docker image are fine.
- Other people's work runs on this machine and in Docker. Never stop, change or prune a process, container, image or volume you didn't start. Name your containers `lotaki-proto-<folder>-*`, use `--rm`, no `--privileged`, at most 4 GB and 6 CPUs in total for each folder, and no host mounts outside your folder.
- Keep data under 30 GB per folder and delete it when you're done. Keep code and result files.
- Timed measurements take turns: `until mkdir ../measure.lock 2>/dev/null; do sleep 2; done`, measure, then `rmdir ../measure.lock`. Hold it for two minutes at most. Building and correctness tests don't need it. Write down the load average beside every timing. Compare variants by alternating them (A B A B), at least 5 rounds, and give the median and the spread.
- Split slow work into parts that run at the same time, but use no more than 5 cores at once. A single command should finish in a minute or two.
- Every test needs a control that shows it can fail: a deliberately broken variant that gets caught.
- Numbers from this laptop compare options with each other. They aren't promises about servers.

## Pass marks

### Storage safety (piece 0.4)
S1. No silent loss: across every single-byte change and every torn or zeroed 4 KB block, in journal, data and bookkeeping files, after a clean close and after a crash, reads give the right answer or an error. The only exception is what was written since the last recorded flush.
S2. No healthy database refused: every state a power cut can leave, with unflushed writes reaching the disk in any subset and order, opens and holds every write acknowledged as `disk`.
S3. After a failed flush, no write acknowledged as `disk` is ever lost, before or after reopening.
S4. The same tests, on Linux as well as macOS.
An engine fails if any of S1 to S3 fails with the workaround the plan describes.

### Storage speed (piece 0.4)
V1. A checksum and an LSN on every value cost at most 10% on writes and 10% on point reads and on reading a 200-row range, compared with neither.
V2. Moving a card, one writer: 99th percentile under twice the disk's own flush time.
V3. 64 writers at once: 99th percentile under 25 ms.
V4. Loading 200 rows: 99th percentile under 5 ms.
V5. Opening 1 million rows after an unclean stop: under 5 seconds, every check the plan requires included. Also measure 10 times as much data.
V6. With data at least 3 times larger than memory: writes don't stall for more than 1 second, and nothing is killed for memory.
Report each for fjall with its journal check, and for redb with two-phase commit and its integrity check on every open. fjall's journal check time counts too.

### Branches (piece 0.3)
B1. 1,000 live branches slow the parent's writes and point reads by less than 10%, in the median and the 99th percentile. Also measure 10,000.
B2. Reading a row or a 200-row range inside a branch takes at most twice as long as in the parent, one level deep. Measure up to 16 levels.
B3. Creating a branch doesn't depend on how much data the parent has: under 1 ms without the flush.
B4. A thousand edits of one row with one old branch alive keep one old value.
B5. Every read, in every branch, at every moment, matches a simple model that keeps every version: rows and index entries, deletes included, over at least 100,000 random operations.
B6. Deleting a branch frees what only it needed, without stopping the parent.

### Typed queries in Rust (piece 0.2)
T1. A program with 50 tables of 12 columns and 300 typed queries: `cargo check` after changing one query takes under 3 seconds, and a clean check of the user's own crate under 20 seconds, dependencies not counted.
T2. At most twice the check time of the same program written with plain column names (`Asset::STATUS.eq(Active)`).
T3. For 15 common mistakes, the first error names the column or type that's wrong, points at the user's line and is under 15 lines long.
T4. Every Rust example in docs/dx.md compiles as written, or the exact change it needs is listed.
T5. A field that a rule can hide, or that's personal, can hold "hidden" and "erased", and ordinary fields read as plainly as before.
T6. `dql!` checked against a schema file reports a wrong column at the right place inside the text.

## Added after the start, from the owner: proof, not guesses
The pass marks above haven't changed. This applies to every recommendation in your RESULTS.md:
- A claim about speed, memory, disk use or build time needs a benchmark of the version without the change and the version with it, on the same workload, alternated, with the spread. Keep both versions so it can be repeated.
- A difference smaller than the spread counts as no difference. Say so.
- Show what the change costs elsewhere: writes, reads, open time, memory, disk.
- Anything you believe but didn't measure is marked "not measured" and can't be a reason to choose something.
- A faster version that hasn't passed the correctness tests doesn't count.

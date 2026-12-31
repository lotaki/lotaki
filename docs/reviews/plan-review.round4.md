# Lotaki plan: adversarial review, round 4

Level: deep. Copy: `review/r4`, taken 29 December 2026 and still identical to the originals when I finished. References look like `core:84` (file and line). `core` is `storage-core-plan.md`, `plan` is `project-plan.md`, `match` is `fabriq-match.md`.

## Verdict

**Yes, something serious is left: F74, F75 and F76.** Each is a missing or contradictory rule that takes a few sentences to fix. None needs a different design.

- F51 to F73: 15 closed, 8 partly closed (F51, F52, F53, F54, F55, F61, F62, F63), none open.
- New: 3 serious, 7 moderate, and small ones in F84.
- The piece list is sound: 186 pieces (115 A, 32 B, 39 C), no unknown or circular needs, and every row names a real piece (script).

## Serious

### F74. Revealing an import skips the conflict check
A reveal writes one record (`core:109`), and the clash list only notes ordinary writes to a row, unique value or link in the layer (`core:111`). Step 3 of the commit thread compares reads with recent commits (`core:165`). Nothing says a reveal counts as a change to everything in its layer. Four things go wrong (1 to 3 modelled):
1. **Readers miss it.** At most five cards may be in "todo", and there are four. Ann's block reads four. The import reveals one more. Ann commits, and there are six. Nobody wrote to a row in the layer, so the clash list was empty.
2. **The import's own reads go stale.** Its hooks run at staging time (`cases:57`). A hook that allows one owner per item passes at LSN 120. Someone adds an owner at 200 under another key. After the reveal at 300 there are two. The same goes for access rules, which must hold "when a write commits" (`design:164`), and for a schema change while the import waits (`core:164`).
3. **Two waiting imports** can stage the same unique value. Neither is an ordinary write.
4. **The order matters.** Ann edits a row at 120, and the import stages that row at 130. The text only looks when the ordinary write comes second, so "ordinary writes always win" fails.
- Large merges use the same path (`core:117`), so approval branches are affected too.
- **Fix:** a reveal counts as a change to every table in its layer, so older transactions re-read their ranges. The layer keeps what its hooks and rules read, and that is checked again before the reveal. Staging compares each row with the moment the import started. Layers are checked against each other. A schema change re-checks waiting layers.

### F75. Moving or restoring can delete the only copy of a tenant
On opening, a lane cleans up whatever `home` doesn't name as its own (`scale:22`). Three sequences (model):
1. **Power cut.** The switch is flushed in `home`, but nothing says the new lane is flushed first. It isn't among the five ordering rules (`core:80-84`). After the cut, `home` names lane 3, lane 3 has lost the rows, and lane 1 deletes its good copy as a leftover.
2. **Restore.** Restoring brings `home` "at least that far" (`core:84`), so it may be later than the lanes. Restore to 10:00 with `home` from after an 11:00 move: lane 3 owns the tenant and has nothing, and lane 1 deletes the rows.
3. **Moving back.** The old copy is only cleaned when its lane next opens. Move from lane 1 to 3, delete a row, move back without a restart: the deleted row returns. Retrying a failed move does the same.
- **Fix:** flush the new lane before the switch, and make that the sixth rule. Restore ownership to the same moment as the lanes, and take only keys and erasures from later. Never delete a copy until the owner is confirmed to have an arrival record. Empty the target before each move.

### F76. Destroyed keys survive in `home`'s log and backups
- `design:41` says keys are in the log of `home`. `core:76` gives `home` the same log and backup as every lane. `design:125` says keys have their own backup, kept for a short time. These can't all be true.
- **Effect (model):** after an erasure, the key is still in the log for up to 7 days, and in every ordinary backup of `home` for as long as those are kept, next to the data it unlocks. "Every copy becomes unreadable at once, old backups included" (`design:111`) is false, and so is the receipt. The list of erased keys only stops Lotaki's own restore from using them.
- The engine also keeps old bytes for a while, in fjall's older files or redb's free pages.
- **Fix:** keep keys in a keyspace of their own that never enters the log, `past` or the ordinary backup. The log names only the key's number. Copies get keys by a separate route. An erasure rewrites the key files before the receipt says they're gone.

## Moderate

### F77. The rules that make folding right aren't written down
I modelled layers with later edits, folds and reads at every moment, 1,000 runs each.

| Rule | One layer | Up to four layers |
|---|---|---|
| Literal text: a writer keeps the value it replaces | 218 wrong | 910 to 934 wrong |
| Edits keep both older values, folds in any order | 0 wrong | 375 wrong |
| Edits keep both older values, oldest layer folded first | 0 wrong | **0 wrong** |

An edit at 305 over an unfolded import replaces two values: the tenant's own, which ended at 300, and the import's, which ended at 305. Folding out of order gives two old values the same key in `past`. **Fix:** write both rules down. Also say that folds go through the commit thread in small batches, or a fold can overwrite a newer edit.

### F78. A position can't point inside an import
A position is a timeline and an LSN (`core:62`). The feed hands out a whole import at one LSN, in pieces (`core:112`), and a worker saves its position with its work (`plugins:83`). Saving 300 after the first piece skips the rest. Saving 299 repeats the first piece forever (model). One transaction can't hold a million rows. `changes_after(&pos, 50)` (`core:51`) has the same problem with any transaction of more than 50 changes. **Fix:** add the place inside the LSN to the position. The log key already has it (`core:99`).

### F79. A busy counter still blocks blocks that read the row
Forms are fixed. The conflict check isn't: it compares reads with recent commits, and an `add` is a commit to a row the block read. The example at `core:44-48` reads a card, sets its lane and saves it. Model, with 4 ms flushes and 10 attempts: at 250 adds a second 92% succeed, at 500 it's 44%, at 1,000 it's 4%. Range hashes include each row's LSN (`core:172`), so scanning a board has the same problem. **Fix:** a combining change clashes only with a transaction that used that column. That means recording columns read, and a second LSN or the version in the range hash.

### F80. Value checksums don't catch damaged keys in redb
Run on redb 5.0.1: 2,000 rows, closed cleanly, with a checksum over key and contents in every value (`core:105`).

| Damage | Lookup by key |
|---|---|
| One bit in the stored copy of each of 61 keys | 33 checksum errors, **28 "not found" with no error** |
| 501 single bytes across the file | 276 checksum errors, **148 "not found"**, 41 panics, 34 no effect, 2 refused to open |

Two-phase commit gives the same numbers. With the integrity check on open, every key change is refused. The plan runs that check only "after an unclean stop" (`core:215`). A missing key in `unique` also lets a duplicate in. fjall checks a checksum on every table block it loads (read in lsm-tree 3.1.10, not run). **Fix:** if redb is chosen, check on every open or in the background, and say what that costs. Otherwise `core:263` can't pass.

### F81. The `home` rules leave gaps
1. **`soon` in `home`.** It is an ordinary lane, so a shared row can be saved with `soon`. A lane then flushes a `disk` write that links to it. After a power cut the shared row is gone, the link stays, and `home` uses that LSN again for something else (model). Make `home` always flush first.
2. **Backups never stop.** Nothing shared is removed "while a backup is running" (`core:84`), but backups stream "all the time" (`scale:46`). Taken literally, nothing shared can ever be removed. Say "while a snapshot is being taken".
3. **Hidden imports.** Deleting a shared row checks the lanes and their branches (`core:83`), not waiting layers. A later reveal brings back links to a removed row.
4. **Waiting.** Lanes wait for `home` (keys) and `home` waits for lanes (deletes). If either wait happens on a commit thread, they can block each other. Say that no commit thread waits for another, and what a delete does when a lane has stopped.
5. **A free check.** Each commit records the `home` LSN it saw. On opening, refuse if a lane saw more than `home` now has. That also catches most cases of a lost last write in `home`.

### F82. Erasing misses writes under way and hidden imports
- A caller prepares index entries, in readable text, before queueing. Erase the person in between, and the entry arrives after the clean-up (model). Let every lane confirm it refuses the key before cleaning, as shared deletes do.
- A waiting layer has index entries and search files of its own (`core:109,113`). `design:121` doesn't name them.
- If the backup storage is down during an erasure, the list of erased keys is out of date, not missing. The restore goes ahead and brings the person back (model). Don't finish the receipt until the list is written, and give the list a number that a restore can check.

### F83. Pieces, needs and levels
- **`home` before its commit thread.** 1.9 builds what `home` holds and comes before 1.10. `home` is now a lane with a commit thread (`core:76`), and 1.10 needs 1.9. No piece names the ordering rules or the shared clock. Add one after 1.10. `core:289` also still leaves "more than one lane" out of the phase.
- **The SQLite comparison has no piece.** Gate 2 (`plan:76`) and `languages:140` promise it. 2.17 compares with Go and doesn't wait for 2.16.
- **2.16 is level C.** Go's SQL writer adds the tenant filter itself (`sqlgen/sql_generator.go:14`). A mistake there shows one tenant's rows to another, so it is A by `building:59`.
- **1.20 is level C** and holds the full disk behaviour (`cases:299`), which can lose data. Split that out.
- **7.8 doesn't wait for 7.6**, but it owns "undoing a change made to erased data" (`cases:337`).
- **Nothing tests imports with later features.** 2.28 is done before search, moves, backups, branches and erasure exist. 2.25 tests shared deletes with one lane, and more lanes arrive in 5.9. Name waiting imports and several lanes in 3.7, 5.9, 5.11, 7.4 and 7.8.

## Small ones

### F84.
1. The accepted limit is wider than "the last write". Run on fjall: 10 `disk` writes, 29 `soon`, then one `disk` write that flushes them all. Damage around batch 15 silently lost up to 27 batches, including the acknowledged one, in 15 of 65 positions. Say "everything since the last recorded flush" in `core:217`, `core:263` and `cases:303`. The damage can also happen later, while the database is closed.
2. The idle batch has to be flushed as well. `core:213` doesn't say so.
3. `past_order` is "Empty" (`core:98`), but every value has an LSN and a checksum (`core:103,105`).
4. A stable function can change between versions, for example with new time zone data or a new regex library. Old index entries then can't be found to remove. Store the version with the index and rebuild when it changes.
5. In `set`, say that `true`, `false`, `null`, numbers and `$parameters` aren't bare words.
6. Undo is one transaction (`design:107`), limited to 64 MB (`core:163`), so an agent's large import can't be undone. Use a layer. When someone settles a clash, the staged log record needs the new old value too.
7. A kept total over a personal column would need everybody's key (`design:113`), and one erasure would destroy it. Exempt totals and work them out again.
8. Restoring one tenant can bring back links to shared rows removed since. Say what happens.
9. `cases:48` covers a resend after a move but names 1.19. Moves are 5.9.
10. The language pieces are in another repository, and CI wants a passing test for each row that names them (`building:41`). Say how it sees them.
11. A single tenant gets at most 1 MB of the 64 MB conflict window (`core:172`), even when it is the only one. Let it use what is free.

## F51 to F73

| Finding | State | What's left |
|---|---|---|
| F51 Staged imports | Partly | Visibility is right. F74, F77, F78 |
| F52 `home` ordering | Partly | The four sequences are closed. F81 |
| F53 Moving a tenant | Partly | Commit records, positions and the backup gap are closed. F75 |
| F54 Erasure | Partly | Files, answers, worked-out values and row keys are closed. F76, F82 |
| F55 Journal check | Partly | The check works (below). F80 for redb |
| F56 Deletes in a range | Closed | |
| F57 Index on a combined column | Closed | |
| F58 Clocks in write keys | Closed | |
| F59 What `past` keeps | Closed | |
| F60 Merging level A pieces | Closed | |
| F61 Levels | Partly | The five are fixed. 2.16 and 1.20 (F83) |
| F62 Promises with no piece | Partly | The five are fixed. SQLite comparison (F83) |
| F63 Counters and forms | Partly | Forms are fixed. F79 |
| F64 Machine copied while running | Closed | Stated limit |
| F65 Early trimming and backups | Closed | Stated limit |
| F66 Small ones | Closed | All eight |
| F67 What Go offers | Closed | |
| F68 Empty parameters | Closed | |
| F69 Bare words | Closed | F84.5 is a detail |
| F70 Clock and random functions | Closed | F84.4 is a detail |
| F71 Rules for new steps | Closed | |
| F72 Independence from phase 1 | Closed | 2.1 still waits for the Go fix, as stated |
| F73 Small ones | Closed | |

## Held up when attacked

- **Flushed LSN (run on fjall 3.1.13).** With a flushed idle batch, none of 65 damaged positions in the last real write lost data silently. Without it, 10 did. Damage in the middle was never silent. A healthy file with any subset of five unflushed batches on disk opened in all 32 cases with every flushed row.
- **Reading at an older moment through layers** is right with the two rules in F77, including up to four layers and edits in between.
- **Moments before, between and after a reveal and its fold** read correctly under those rules (same model). Real branches several levels deep were not modelled.
- **Positions after a move** stay good, since timelines travel with the tenant.
- **Pieces 2.1, 2.2 and 2.4 to 2.17** need nothing from phase 1 (script).
- fjall flushes its journal before sealing it (read, `journal/writer.rs:67`), so tables can't get ahead of the journal there.

## What I ran and what I only read

- **Ran:** fjall damage and healthy-file tests (`exp/r4/fl`), redb key damage in three settings (`exp/r4/rk`), the piece and row script (`exp/pieces/check4.py`).
- **Models, so they show what the text allows and not what code does:** layers (`exp/r4/model/layers.py`), reveals, moves, `home`, counters, erasure and positions (`rest.py`), keys (`keys.py`). The counter model assumes random arrivals and one flush every 4 ms.
- **Only read:** everything else, including the state of closed findings that no experiment covers.
- **Not tested:** real power cuts, Linux, data bigger than memory, speed. No original file or repository was changed.

## Order to fix

1. F76, F75 and F74, because all three belong on the 0.5 pages for sealed values, `home` and imports.
2. F77, F78, F81 and F79, which change the format or the commit thread, before 0.8.
3. F80 as a test in 0.4.
4. F83 before phase 1 starts. F82 and F84 can go with their pages.

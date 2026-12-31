# Lotaki plan: adversarial review, round 5

Level: deep. Copy: `review/r5`, taken 29 December 2026 and identical to the originals when I finished. References look like `core:84` (file and line). `core` is `storage-core-plan.md` and `plan` is `project-plan.md`.

## Verdict

**Yes, something serious is left: F85, F86 and F87.** The three serious findings from round 4 are closed. F85 and F86 are in parts no round had attacked, and F87 comes from moving the keys out of `home`. Each needs a rule written down, not a new design.

- F74 to F84: all 11 closed. The fixes for F76, F77, F79, F81 and F82 have side effects, listed as new findings.
- New: 3 serious, 6 moderate, and small ones in F94.
- The piece list is sound: 189 pieces (119 A, 32 B, 38 C), no unknown or circular needs, and every row names a real piece (script).
- This was the last round, so nobody will have attacked the fixes for F85 to F94. The owner should be told that, because gate 0 asks for "no serious finding open" (`plan:74`).

## Serious

### F85. Saving a row wipes the columns you weren't allowed to see
- **Breaks:** a row policy can "blank out columns on every read" (`plugins:42`). The ordinary way to change a row is to load it, set a field and save it (`dx:70-76`). Nothing says what a save does with a blanked column.
- **Steps (model):** someone who may edit staff records but not see salaries loads Ann, sets her status and saves. The salary they were given is blank, which differs from the stored one, so it's written. Ann's salary is gone, and the log shows an ordinary edit.
- **It also leaks.** Nothing says filters, sorts and totals see the blank too. If they use the real value, `salary > x` finds the exact number in 20 queries (model).
- **Fix:** a blanked column arrives marked as hidden, not as an empty value. A save never writes a column the caller couldn't read, and setting one is refused unless a rule allows it. Filters, sorts, joins, totals, index choices and error messages all treat it as hidden. Put this in 3.4 and 3.5, with rows in `cases.md`.

### F86. The access rules leave out who, which row, and what happens without a rule
Rules are "checked by the core on every read and write" (`design:160`). Three things aren't said anywhere (searched all 13 documents):
1. **Which version of the row.** Take `allow update when user.site == site`. Checked only on the new row, someone at site A can set a hidden site B row to A and then read it. Checked only on the old row, they can push rows into a site they have no access to (model). It has to be both.
2. **Who is asking, in an embedded program.** `db.tenant("acme")` gives a tenant and no person (`dx:33`, `design:148`). Only the server has a login. So `user` is undefined in every embedded example, and so is the "caller" a write key belongs to (`core:193`).
3. **A table with no rule.** Nothing says whether it's open or closed. Browsers may send queries because "access rules live in the schema" (`dx:104`), so a forgotten rule opens the whole table to every user of that tenant.
- **Fix:** an update must pass on the old row and on the new one, an insert on the new one and a delete on the old one. A person is given with the tenant, for example `db.tenant("acme").as_person(ann)`. Code that acts for nobody asks for full access by name, and the log says so. On a server, a table with no rule is closed, and the schema tool says which ones are.

### F87. A restored database can lack the keys to its own data
Keys now travel by "a route of their own" (`core:79`), with a backup "kept for a short time you choose" (`design:125`). Taken literally, two things go wrong (model):
1. **Order.** The log streams to backup all the time (`scale:46`), and nothing says when keys do. With a new person every hour and keys copied once a day, losing the machine at hour 39 leaves 15 people whose restored rows can't be read. `cases:359` promises that only "the last seconds" can be lost.
2. **Age.** If the key backup job fails for longer than its keeping time, every copy expires. Losing the machine after that loses all personal data, for everybody.
- **Fix:** a key reaches the key backup before the log records that use it are sent. The newest key backup is never deleted for its age, only replaced by a newer one. `status` and the backup check fail loudly when keys are behind. `backup verify` (`cases:327`) opens sealed values as part of its test.

## Moderate

### F88. A slow transaction misses changes to a counter it used
Range hashes use row versions (`core:181`), and `add` doesn't raise the version (`core:56`). While recent changes are in memory, the check on used columns works. A transaction older than that re-reads and compares the hash. Model: it summed stock as 15, an `add` made it 7, and the re-read says nothing changed. **Fix:** when a transaction used a combining column, its value goes into the hash as well.

### F89. Deleting over a waiting layer can bring the row back
An edit over an unfolded layer "keeps both older values" (`core:121`). A delete outside a branch leaves nothing behind (`core:113`), and the layer still has the row. Model: the deleted row is visible straight away, and folding makes it permanent. Changing an indexed value has the same problem, because the layer's old index entry stays. Your model and mine had no deletes. **Fix:** the same batch that writes over a layer removes the layer's copy of that row, with its index entries, unique values and links. Add deletes and index changes to the test in 2.28.

### F90. The new opening check can refuse a healthy database
Opening is refused if a lane has seen a later `home` than the one there (`core:90`). Moved tenants bring old commit records (`core:134`), and each holds the `home` LSN it saw (`core:106`). Restore a customer from another installation (`cases:260`) whose `home` had reached 90,000 into one at 500, and it never opens again (model). Restoring one tenant to a later moment than the rest does the same. **Fix:** store the `home` timeline with that LSN, and compare only records from this `home`. For a restore to the latest moment, use the last moment that every lane, `home` and the keys all cover.

### F91. Numbers are used twice after a restore
The erased list holds key numbers (`design:127`). Restore to Monday, and the next key number goes back too. Model: Bob got key 10 on Tuesday and was erased. After the restore Carol gets 10, and the next time the list is applied it destroys Carol's key. Tenant numbers come from a range as well (`core:128`), so a tenant restored from an old backup can land on another customer's number. **Fix:** give keys random IDs, and never reuse a tenant number: raise the counter past anything in the backups, or check a random ID next to it.

### F92. Nobody says what an erased value looks like
- **Reading.** `name: String` in a table struct (`dx:51`) can't hold "erased". If one erased row makes a whole list fail, every page that shows it breaks. Checks, unique rules and exports need an answer too.
- **Editing.** Every lane refuses "anything else sealed with that key" (`design:121`). A row part is written whole, sealed values included. Changing the status of a work order that Ann requested would then be refused for ever.
- **Fix:** erased is a value of its own that every personal column can have in the generated types. Checks skip it. Lanes refuse only new values sealed with an erased key, and existing ones are replaced by the marker when the row is next written.

### F93. Time only has rules for going backwards
- **Forwards.** The clock never runs backwards (`core:87`), so one wrong jump forward sticks. Model: the clock reads a year ahead for a moment. The whole 7-day log is trimmed, every session expires, and commits keep that future time for a year. **Fix:** a jump of more than a few minutes stops clean-up and raises an alarm until someone confirms it.
- **Expired rows.** They "vanish from reads at once and are removed later" (`cases:77`). Until then they still hold their unique value, so a person can't sign in again because of a session nobody can see (model). **Fix:** unique rules, links and totals treat an expired row as gone, using the transaction's own time.

## Small ones

### F94.
1. `plan:74` wants a storage page for keys. `core:249` and piece 0.5 don't list one. 1.11 tests the order of the key store in phase 1, and no piece says it builds it before 7.7.
2. The damage tests cover "both engines" (`core:272`) and not `keys`. One damaged file there loses many people's data. Keep two copies, and replace a file by writing a new one and renaming it.
3. "200 rows per run" (`ai:59`) has to be counted on the commit thread. Two transactions of one run can otherwise each stay under it.
4. What an agent saw (`ai:63`) has no place in the format, and it is a lot of data. Add it to the 0.5 pages and say how long it's kept.
5. A cascade over a million rows runs "in stages behind a marker" (`cases:56`). Say that it's a layer of deletes, so branches, older reads and new links follow the same rules.
6. An import bigger than the log's size limit (`core:164`) loses its staged records before the reveal, and the feed needs them (`core:120`). Say which wins.
7. A refused delete tells you that a hidden row links to yours. Add it to the hints you accept (`cases:363`).

## F74 to F84

| Finding | State | Side effect of the fix |
|---|---|---|
| F74 Reveal and conflicts | Closed | |
| F75 Moves and restores | Closed | |
| F76 Keys in `home` | Closed | F87 |
| F77 Folding rules | Closed | F89 |
| F78 Positions inside an import | Closed | |
| F79 Busy counters | Closed | F88 |
| F80 Damaged keys in redb | Closed | Cost measured below |
| F81 `home` rules | Closed | F90 |
| F82 Erasing during writes | Closed | F91, F92 |
| F83 Pieces and levels | Closed | F94.1 |
| F84 Small ones | Closed | All eleven |

That also closes what was left of F51 to F55 and F61 to F63.

## Held up when attacked

- **fjall's tables and bookkeeping files (run, not tested before).** After a clean close I changed 817 single bytes across the journal, tables, version files and pointers. 474 gave an error, 343 had no effect, and **none lost a row or returned a wrong value silently**. The journal stays its only weak spot.
- **redb's integrity check on open (run).** 1.1 to 1.7 seconds for 1.1 GB that was already in memory, against 3 to 6 ms without it. That fits the 5 second goal (`core:292`) for small databases. With data bigger than memory it will be as slow as reading the disk.
- **Reveals, moves and restores** hold against the sequences from round 4.
- **Benchmarks:** eight "Must" goals and 22 in all, as stated.

## What I ran and what I only read

- **Ran:** fjall damage to every kind of file (`exp/r5/ft`), redb opening times (`exp/r5/rt`), the piece and row script (`exp/pieces/check5.py`).
- **Models** (`exp/r5/model/r5.py`): F85 to F91 and F93. They show what the text allows and not what code does.
- **Only read:** F92, F94, and whether F74 to F84 are closed.
- **Not tested:** real power cuts, Linux, data bigger than memory, speed under load. No original file or repository was changed.

## Order to fix

1. F86 and F85, in the design and in 3.4 and 3.5. F86 also changes the API examples that 0.10 tries out.
2. F87, F91 and F92, on the pages for keys and sealed values, before 0.8.
3. F88, F89 and F90, a sentence or two each in `core`.
4. F93 and F94 with their pieces.

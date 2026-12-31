# Lotaki plan: adversarial review, round 3

Level: Deep. I attacked all 13 documents and the fixes for F1 to F50. The documents changed while I was testing (draft 3: the languages section and phase 2, now 172 pieces), so I took a second copy, reread everything that changed and reran the piece checks. Line numbers below are for that newest version. Nothing in any original was edited.

Short names: `core` is storage-core-plan, `match` is fabriq-match, `plan` is project-plan. The rest are file names.

## Verdict

**Yes, serious problems are left: seven.** Gate 0 (`plan:74`) isn't met. F51 to F54 affect what is stored on disk, so they have to be settled before piece 0.8. F55 is partly my mistake: the journal check I suggested in F1 refuses to open healthy databases.

- Old findings: 33 closed, 16 partly closed, none open. F46 was replaced earlier.
- New findings: 7 serious, 14 moderate, and small ones grouped in F66 and F73. F67 to F73 were added after two follow-up messages asked about the DQL additions and claims 16 to 18.
- Claims 16 and 18 are disproved, the second only in part. Claim 17 holds, with one correction.

## Serious

### F51. A staged import can't "appear all at once"
- **Breaks:** `cases:52` "appears all at once" and `cases:53` "Nobody ever saw it". Merges over 64 MB use the same mechanism (`design:93`).
- **Why:** every value carries the LSN that wrote it (`core:93`), and that is the only thing that decides whether a reader sees it. Stages are written before the reveal, so they carry earlier LSNs.
- **Steps (model):** five rows are written at LSN 100 to 104 and revealed at 300. A branch or an `asOf` read at 250 sees all five. It should see none.
- **Also undefined:** a live insert can take a unique value after the import checked it (model: the value ends up twice). Nothing says whether staged records go to the change feed, backups and the second store before the reveal, or how a stopped import is cleaned up.
- **Fix:** put an import number in the value header, and one record that says at which LSN that import became visible. Hold unique values while staging, or check them again at the reveal. Hide staged log records from readers of the feed. Add an import page to piece 0.5, because 2.27 comes long after the format in 0.8.

### F52. `home` and the lanes are separate stores, with no rule for the order between them
`home` holds tenants, schema, shared tables, keys and timelines (`core:70,74`). Only the tenant move is described as crash-safe. Four sequences go wrong:
1. **Personal keys.** A new person's key goes to `home` and their row to a lane. If the lane is flushed first and the power fails, an acknowledged row can never be read again (model).
2. **Creating a branch.** Creating one "writes a single record" (`design:83`). If it goes to `home` with start 15, and the lane replaces a row at 16 before its own list of needed LSNs (`core:165`) knows, the old value isn't kept. The branch then finds nothing at 15 (model).
3. **Deleting a shared row.** A transaction fixes its `home` moment at the start (`design:142`) and sees country XK as open. XK is closed, every lane is checked and XK is removed. The transaction then commits an address in XK (model). `cases:231` says this can't happen.
4. **Reading a shared row and writing.** The conflict check (`core:149`) covers the tenant's recent changes in its lane. A change to a shared row isn't among them, so the promise in `design:22` fails.
- **`home` is also undescribed:** no keyspaces, log, `past` or positions, although branches read shared tables at an older moment (`core:97`) and live queries may use them. No text, case or piece says it is backed up. Losing it loses every key.
- **The copy rule fails too:** `design:41` says a copy can be built "from a snapshot and the log alone". Sealed values also need the keys.
- **Fix:** a page on `home` in phase 0 with its layout, log and backup. Add ordering rules: flush the key before the row, let the lane's commit thread create the branch, and make a shared delete wait until every older transaction in every lane has ended. Commit threads check shared rows too.

### F53. Moving a tenant loses who did what, and restarts everyone
- **Commit records collide.** `commit` is keyed by LSN alone (`core:90`). A moved tenant keeps its LSNs, since only the new ones "start above the tenant's old ones" (`scale:22`). Model: the tenant brings 300, 500 and 800, and the new lane already has its own 300, 500 and 800. One side's person, run, time and write key is overwritten, and undo and history need them.
- **Positions stop working.** A position is good only if its timeline is on the lane's list (`core:60`). The tenant's saved positions name the old lane's timelines. Clients start again, which is only slow. Workers "start again from the rows" (`plugins:85`), so anything that sends email or calls a service can do it again.
- **Backups get a gap.** The new lane's backup follows its log. The moved rows arrive by copying and not through that log. A restore from an older snapshot plus the log then lacks the tenant.
- **Fix:** key `commit` by LSN and tenant. Let the list of timelines travel with the tenant. Write a "tenant arrived" record that forces a new snapshot for the backup. Say how leftovers of a failed move are cleaned up.

### F54. Erasing a person leaves copies behind or destroys someone else's data
The receipt is only true if everything personal is sealed (`design:111`). These aren't:
1. **Files.** They are sealed with the person's key (`design:111`) and stored once per tenant (`design:133`, `cases:185`). Two people upload the same file. Sealed with Ann's key, it becomes unreadable for Bob when Ann is erased (model). With a key each, it isn't stored once.
2. **Stored answers.** A write's answer sits in `once` and in the log (`core:91,124`), and so in backups. It can contain the person's data.
3. **Worked-out values.** Embeddings, model answers and computed columns are row parts (`core:101`) and are logged (`core:128`). `design:115` cleans the vector index, and the copies in the log and backups stay.
4. **Row keys.** An email used as a key is also in `link`, `past`, the log and backups. Keys can't be sealed.
5. **A restore.** Erase someone, then restore the whole database to the day before while the key backup still exists. The person is readable again and gets into the next key backup, so the date on the receipt (`design:119`) is wrong (model). No case says erasures are repeated after a restore.
- **Fix:** worked-out values and answers take the seal of what they came from. Refuse personal columns in row keys. Encrypt a personal file with its own key and seal that key once per owner. Keep a list of erased key numbers outside the database and apply it after every restore.

### F55. The journal check refuses healthy databases, and redb isn't a safe fallback as it stands
- **Healthy database refused (run on fjall 3.1.13).** `core:188` refuses to open if there is data after the point where fjall stops. I wrote 40 acknowledged rows, then one unfinished 60 KB write whose first page never reached the disk. That is an ordinary power cut. fjall opens with all 40 rows, but 58,386 bytes follow its stopping point, so the check refuses. **The rule came from my own F1 fix, and it was wrong.**
- **The newest saved write can't be protected this way (run).** Changing each of the 61 bytes of the newest acknowledged write gave 15 silent losses, 34 errors and 12 with no effect. Nothing follows it, so damage looks the same as an unfinished write. `core:236` and `cases:286` promise it is never dropped quietly.
- **redb 5.0.1 has the same problem (run, 100 rows, one write each).**

| State of the file | Default settings | Two-phase commit | With its integrity check on open |
|---|---|---|---|
| Not closed cleanly, newest leaf damaged | Newest row silently lost | Error | Default still loses it. Two-phase gives an error |
| Closed cleanly, a value damaged | **Wrong value returned, no error** | **Wrong value returned, no error** | Error |

  The integrity check reads the whole file, so it slows the open of a large database (redb's own documentation).
- **Fix:** each batch records the LSN already known to be flushed. After fjall's stopping point, look for a later valid batch. Refuse only if it says the damaged part had been flushed. Accept and document the newest write as a limit, or store its checksum in a second place. Put a checksum in every stored value, which is a format decision for 0.8. If redb is chosen, use two-phase commit. Let gate 0 name these tests for both engines.

### F56. Re-reading a range misses deletes
- **Breaks:** `core:149` "each range it read is read again and the LSNs compared", and `cases:38`.
- **Steps (model):** a transaction reads a range with rows a, b and c at LSN 50. Someone deletes b at 60. Reading the range again finds a and c, both older than 50, so it looks unchanged. A row whose index value moved out of the range is missed the same way.
- **Effect:** a rule such as "at least one admin must remain" breaks silently, and only for slow transactions, where it's hardest to notice.
- **Fix:** remember a count and a hash of every key and LSN in the range, and compare those. Also state how much memory the per-tenant window gets.

### F57. An index on a combined column ends up wrong
- **Breaks:** `core:136` prepares index entries on the caller's thread, but the final value of an `add` is only known on the commit thread (`core:153`).
- **Steps (model):** `likes` is 5 and indexed. Two callers each add 1. Both prepare "remove 5, insert 6". The row ends at 7 and the index says 6. Sorting by a counter is a very common use.
- **Same with `tx.overwrite`:** two overwrites from the same starting row leave two index entries for one row, and the second log record holds the wrong old value, which undo relies on.
- **Fix:** treat an index, a computed column or a kept total on the column like the rules in `core:153`, so the write can clash. Or let the commit thread work out ordinary index entries for these columns. For an overwrite, take the old value on the commit thread.

## Moderate

### F58. Write keys trust the caller's clock
The key has the time inside it (`core:157`) and lasts 24 hours (`core:163`). Model, on a phone two days fast: the write applies, its record is removed after 24 hours, the key still looks young, and a resend after 25 hours applies it a second time. On a phone two days slow, the first send is refused as "too old". **Fix:** remove records by the key's own time and refuse keys from the future beyond a few minutes. For slow clocks, let the server hand out the time when the client connects.

### F59. A list of only the oldest LSN can't decide what `past` keeps
`core:165` keeps "a short list of the oldest LSN each table still needs". Model, branches from 15 and 100, and a row written at 10, 50 and 120: if only values older than 15 are kept, the branch from 100 loses its value. If everything replaced after 15 is kept, one branch and 1,000 edits of one row keep 1,000 values where one is needed. **Fix:** list every live starting point, and keep a value only if one of them falls between its LSN and the one replacing it.

### F60. No level A piece can ever be merged
`building:29` and `core:239` hold every level A piece until the power cut and damaged file tests have run. Those tests are piece 1.20, which waits for all of 1.2 to 1.19, and all but one of those are level A (script). **Fix:** make the test harness its own piece right after 1.3, and run it on each piece as it lands. Keep 1.20 for the full set.

### F61. Levels that don't follow your own rule
`building:58` makes anything that can lose or leak data level A.

| Piece | Now | Why it should be A |
|---|---|---|
| 1.19 | C | Holds "one program per folder". Two writers destroy a database |
| 2.10 | C | Holds the rule that refuses a query with no tenant (`languages:43`) |
| 4.10 | B | Preview runs hooks that read past the access rules, and cascades into rows the caller can't see |
| 10.4 | C | Comment-only access |
| 10.8 | C | Hides files that haven't been scanned, and removes trash and old versions |

Also, **hints ship before the rule for them.** 2.30 builds messages with "Values in use: active, retired" (`dx:155`). What may be shown is decided in 6.11, after previews 0.1 and 0.2. Move 6.11 to phase 3, and leave values out until then. **Fix for the table:** split out the small dangerous part of each, as you did elsewhere.

### F62. Promises that still have no piece
CI checks the rows of `cases.md` and `fabriq-match.md` (`building:41`), and those all name a real piece. Promises in the other documents aren't checked. Missing:
- An import that replaces a whole source and removes what's gone. `plugins:130` only has it designed, in 0.6, and the `kg` trial needs it.
- The page for new users and the small fabriq comparison after each phase (`plan:90`). Only 1.21 and 11.3 exist.
- The test that runs the same question through every language and builder (`dx:122`). 2.16 compares Go with Rust, which is something else.
- Backing up and restoring `home` (F52).
- Where `track_reads` keeps what a branch read (`design:93`). It has to last as long as the branch, and it needs a place in the format.

**Fix:** give each a piece, and let CI check promises marked in every document.

### F63. A counter on a row makes saving a form fail
Saving is refused if the row changed since you loaded it (`dx:81`, `core:54`). `add` changes part 0 (`core:101`), so it changes the version. Model: one view a second, and a form open for ten minutes is always refused. **Fix:** leave `add`, `max` and `min` columns out of that comparison, or compare only the columns the form changed.

### F64. Copying a running machine isn't covered
`core:62` and `cases:289` say copying a virtual machine is safe, because every open starts a new timeline. A machine copied while running, with its memory, carries on without opening anything. Both copies then use one timeline and the same LSNs for different data. **Fix:** say that only reopened copies are covered, or watch the generation ID that virtual machines provide.

### F65. Trimming the log early can break backups
The log is trimmed at a size limit (`core:132`, `cases:285`). `scale:46` says backups stream that log. If object storage is down for longer than the space lasts, the unsent part is deleted, and restoring to a chosen moment has a hole nobody is told about. **Fix:** decide what gives way. Either stop trimming at the backup's position and warn, or trim, mark the gap and take a new snapshot.

## Small ones

### F66. Contradictions and wording
1. `core:161` and `cases:41` refuse a key used by someone else. The record is stored under the caller (`core:91`), so the second person's key is simply new and their write applies. That behaviour is fine, so change the text.
2. Clients can't compare sealed tokens (`core:64`), but the library keeps "the last position it saw" (`dx:85`). Once there are copies, answers that arrive out of order can move it backwards. Let the server return the later of the two.
3. `core:231` compares the second store byte by byte apart from indexes. Packed blocks (`core:86`) can be cut differently and still be right. Compare what they contain.
4. `languages:66` says every query that works today keeps working. `languages:117` refuses leftover text that is accepted today. The refusal is right, so name the exception.
5. `cases:86` says empty equals empty everywhere, but two empties don't clash in a unique index (`core:110`). State the exception.
6. `building:21` asks for an empty version that compiles. One that panics makes a test that checks nothing "fail" as well (run). Say it returns a plain default value. The damage step in `building:23` catches most of the rest.
7. A row restricted after a branch was made is still visible in the branch through its old columns, because only people's access comes from the parent (`design:91`). Decide it and write it down.
8. 10.11 covers old file versions but doesn't wait for 10.8, which builds them.

## The languages: claims 16 to 18 and the three DQL additions

These use the same copy (draft 3, 172 pieces). I checked the documents again afterwards and they hadn't changed. The Go code was copied to scratch at `dql` 56bf31d and `dtl` f73eaa0, and run there.

| Claim | Result |
|---|---|
| 16. The table leaves out nothing | **Wrong.** See F67 |
| 17. The counts | **Right, with a correction.** 40 steps (counted by running the code; its own README says 39) and 1,084 tests. There are 224 functions, but they answer to 264 names |
| 18. Independent pieces, remapped rows | **Independence is only on paper** (F72). All 44 remapped rows are right except `cases:82` (F73) |

### F67. The table misses things the Go code offers (moderate)
`languages:30` promises that anything that works in Go works in Rust, and `plan:76` makes that a gate.
- **Postgres.** The Go SQL generator only produces PostgreSQL (`sqlgen/sql_generator.go:13`). `languages:45` gives Rust SQLite in phase 2 and Postgres in 1.2. So the one database Go can send work to is the one Rust lacks, and the gate can't be passed as written.
- **DTL syntax that isn't in `SPEC.md`.** `raise`, `in` and spread (`[...a, b]`) all run in Go (run). Piece 2.4 is "all of `SPEC.md`", so a builder would leave them out.
- **Reading data from inside an expression.** `query("orders")` is part of the language, and the host supplies the function behind it. `languages:107` says DTL "can't do anything outside its own values". Decide whether Lotaki allows it. In a check or an access rule it would need conflict checks and access rules of its own.
- **Forty extra names.** 34 `system::` names and six others, such as `to_int` for `as_int`.
- **Things a program using the libraries can do:** add its own pipeline steps and its own sheet totals, declare typed parameters with defaults, set global values, load functions on demand, ask which columns an expression uses, collect `DEBUG` and `PRINT` output, get timings per step, re-run a live query without repeating its side effects, list the steps a host can't run, and get a JSON Schema and a generated reference page. A document can also carry chart settings (`viz`).
- **Fix:** add rows for these, or list what is left out on purpose. Bring `SPEC.md` up to date before 2.4. Either move Postgres into phase 2 or change the gate.

### F68. An empty parameter can delete the wrong rows (moderate)
`languages:111` makes empty equal empty everywhere. The "missing facts" rule (`languages:112`) only protects access rules. Take `delete asset | where site == $site` with `$site` null: it matches every asset that has no site (model). The guard against a missing filter doesn't help, because there is a filter. SQL would match nothing. **Fix:** a parameter that isn't supplied is always an error. In `update` and `delete`, comparing with a null parameter is refused unless the query says `is_null`.

### F69. Bare text in `where` isn't DTL (moderate)
- `dx:135` says "Expressions in DQL are DTL", and `languages:66` says today's queries keep their meaning. Both can't hold. In Go, `where a > b` compares column `a` with the **text** "b" (run). As DTL, `b` is a column.
- For writes this matters more: does `set total = price` store a column or the word?
- `where price * 2 > 10` and `compute x = price | round(2)` are refused today unless they're in backticks, because `|` also separates steps (run). `$site` in the `dx:126-133` example is refused too, which `languages:68` does say has to be added.
- **Fix:** 0.7 decides what a bare word means. The safest choice is to keep today's meaning, warn when the word is also a column, and require backticks for DTL.

### F70. Nothing stops random or clock functions in stored expressions (moderate)
`random()`, `random_int()`, `id::uuid()`, `now()` and `today()` are ordinary DTL functions (run: `random() == random()` is false). The plan only deals with them in live queries (`design:75`). Piece 2.22 allows expressions in indexes, checks and computed columns. Indexes are "worked out again from the rows" (`core:130`), so one on `random()` or `now()` comes out different after a rebuild. Its old entries also can't be found when a row is deleted. **Fix:** mark each function as stable, clock or random. Allow only stable ones in indexes, bounds and stored columns, and give a transaction one fixed time.

### F71. The new steps need rules about order (moderate)
The three additions can work, but these questions change what a query returns, and piece 0.7 doesn't list them:
1. **Position.** Steps run in order, so `limit 10 | match …` searches ten rows. `match` after `groupBy` has no index to use. Say where each of `match`, `near` and `walk` is allowed.
2. **`asOf`** is written as a step, but the whole query has one moment (`design:12`). It should only be allowed right after `source`.
3. **`score`.** Both `match` and `near` seem to produce one, and a table can have its own `score` column. Nothing says which one `sort score desc` uses.
4. **Documents.** The JSON form of the new steps and of writes isn't described, though `languages:68` says any document can be text and back. Today's document only has a source to read from.
5. **Writes.** Say which steps may come before `set`. `update … | groupBy … | set` has no meaning. Say which unique value `upsert` matches on.
6. **Saved queries.** They were safe to hand out because DQL could only read. A saved query, report or tool now has to say whether it may write.

### F72. The language pieces depend on phase 1 after all (moderate)
Their listed needs contain nothing from phase 1 (script). Three things tie them to it anyway:
- `building:29` holds every level A piece until the power cut tests have run, and those are piece 1.20. That covers 2.1, 2.4, 2.5, 2.6, 2.13 and 2.16, and everything after 2.1 waits for one of them except 2.2. See F60.
- The CI rules that stop an agent changing tests are built in 1.1, which waits for all the storage work in phase 0 (0.8). The languages get their own repository, and no piece sets it up. `plan:132` asks for that decision "before phase 2", which is now too late.
- `languages:121` exports the Go tests after the leftover text bug is fixed in Go. No piece does that, and 2.1 doesn't wait for it.
- **Fix:** let `building:29` apply only to pieces that store data. Add a piece that sets up the language repository with the same CI rules, needing only 0.7. Make the Go fix something 2.1 waits for.

The leftover text bug is worse than the example shows. `role not in ["guest"]` is accepted, and for a guest it returns the text "guest" (run). DQL's own conversion counts any text except "", "false" and "0" as yes (`internal/qhelp/scalar.go:120-121`, read), so a rule or filter written this way lets the guest in. This affects products using the Go libraries today.

### F73. Small ones
1. `cases:82` "A result too big for memory: Streams" names 2.20, which no longer covers streaming. That moved to 2.10.
2. `languages:66` says "the Go version doesn't change", and `languages:121` waits for a fix to it.
3. The new steps exist only in Rust, so the shared test files need a mark for cases the Go version can't run.

## F1 to F50

| Finding | State | What's left |
|---|---|---|
| F1 fjall drops saved writes | Partly | The check and the fallback are both wrong as written (F55) |
| F2 LSNs reused | Partly | Machine copied while running (F64) |
| F3 History needs a trimmed log | Closed | |
| F4 Searches don't say what they read | Closed | |
| F5 `add` and checks | Partly | Indexes and computed columns (F57) |
| F6 Silent lost update | Closed | F63 is a side effect |
| F7 Write keys | Partly | Clocks (F58) |
| F8 When an entry appeared | Closed | |
| F9 Merging | Partly | Staged merges (F51), where `track_reads` is stored (F62) |
| F10 Resuming | Closed | |
| F11 Tenants learn about each other | Closed | Within the limits you accepted |
| F12 Splitting a tenant | Closed | |
| F13 The log can't rebuild a copy | Partly | Keys in `home` (F52), `commit` collisions (F53) |
| F14 Shared tables and moves | Partly | F52, F53 |
| F15 Undo | Closed | |
| F16 Erasure | Partly | F54 |
| F17 `kg` checks | Closed | |
| F18 Conflict window | Partly | Deletes, and the size of the window (F56) |
| F19 Versions repeat | Closed | |
| F20 Ranking | Closed | |
| F21 Branches and rules | Partly | Rows restricted later (F66.7) |
| F22 Index saves | Closed | On paper. Prototype 3.1 has to show it |
| F23 Index plugins on the commit thread | Closed | |
| F24 fabriq comparison | Closed | |
| F25 Missing cases | Closed | |
| F26 Wrong case answers | Closed | |
| F27 Benchmark bar | Closed | |
| F28 Documents disagree | Partly | Shared tables come in 2.24, but the operator handle in 5.12. Say who can write them before then |
| F29 Example code | Closed | |
| F30 DQL text form | Closed | The plain examples parse with your Go parser (run) |
| F31 Null, totals, decimals | Closed | On paper. `plan:127` still needs your decision |
| F32, F33, F34 Language and plugin facts | Closed | |
| F35 `db.tenant` | Partly | `core:37` uses `?` and fails at once. `dx:33` and `design:140` fail on first use |
| F36, F37 Log time, `soon` | Closed | |
| F38, F39 Five kinds of data, packed readings | Closed | If the 0.5 pages deliver it |
| F40 Files | Partly | Personal keys against one copy per tenant (F54) |
| F41 to F45 Documents, totals, thinning, phase order, copies | Closed | |
| F46 | Replaced | By F47 to F50 |
| F47 Promises with no piece | Partly | F62 |
| F48 Needs | Partly | Power cut tests (F60), 10.11 (F66.8) |
| F49 Levels | Partly | F61 |
| F50 Faulty work passing | Closed | F66.6 is a refinement |

## Held up when attacked

- All 172 pieces have needs that exist, with no loops and nothing pointing backwards. Every attack piece covers its whole phase, and the release waits for everything.
- All 222 case rows and 86 comparison rows name a real piece or a version. The renumbering of phase 2 is consistent.
- The language crates can be built beside phase 1, as claimed.
- Sum and average over no rows match the Go code.
- fjall kept every acknowledged write after an ordinary unfinished one.

**Workload:** 107 of the 172 pieces are now level A. At your 800-line limit that is up to 85,600 lines for one person to read. `plan` accepts this, so it isn't a finding.

## What I ran and what I only read

- **Ran:** fjall 3.1.13 with an unfinished write, and every byte of its newest write damaged. redb 5.0.1 damaged at every header byte and about 600 other places, in four settings, twice (with and without its integrity check). Models for F51 to F54, F56 to F59 and F63. A script over all pieces, needs, levels and rows. The DQL examples through a copy of your Go parser. A test that checks nothing, against an empty version that panics.
- **Ran for F67 to F73:** the Go registries, to count functions and steps. DTL expressions and DQL text through the real Go parsers. A comparison of every remapped row with the old and new piece names. A model for F68.
- **Only read:** F71, F60's rule text, F61, F62, F64, F65 and most of F66, plus the closed findings that had no test. Damage to fjall's data files (not its journal) wasn't tested. Nothing was tested with a real power cut.
- The models follow the documents' words. A builder may do better than the text, but the text is what the agents will be given.

## Order to fix

1. F51, F52, F53, F54 and the checksum in F55, because they change the format. Do them on paper in phase 0, before 0.8.
2. F56, F57 and F59 as rules in `core`, before 1.13 to 1.15.
3. F60, F61 and F72 before any agent starts.
4. F67 to F71 as input to piece 0.7.
5. The rest when their piece is briefed.

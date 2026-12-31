# Lotaki plan: adversarial review

Level: Deep. Checked against the documents as of 20:36 on 29 December 2026: the 12 you named, plus `building.md`, which appeared while I was writing. The documents changed twice during the review, so I re-checked every finding and reference against the new text. The change that shares files only within a tenant already closed one of my points. 14 of the 15 claims are broken as written. Claim 14 is partly broken: the API can be built with changes, and "simpler than fabriq" can't be judged yet.

There are 22 serious findings, 21 moderate and 6 minor. F46 has been replaced by F47 to F50, so the numbers run to F50. Most have a known fix. Three groups belong in phase 1 because they decide the file format (last section).

**After the scope change:** F1 to F38 stand. F39 to F45 are new and answer the extra question: yes, phases 8 to 10 need things from the format, the log and the transaction path that phase 1 doesn't provide. The table in F44 lists them.

**Claim 15, the building plan:** broken. F47 lists promises with no piece, F48 the order, F49 the levels and F50 the process. The documents hadn't changed since my last copy. Claims 1, 3, 9, 10, 11 and 12 were judged again and are still broken.

Short names: `design:43` means `design.md` line 43, `core` is `storage-core-plan.md`, `match` is `fabriq-match.md`, `plan` is `project-plan.md`, `building` is `building.md`.

## What was run and what was only read

**Run, in scratch:**
- fjall 3.1.13 with every commit fsynced, then its journal damaged (F1).
- 15 Rust examples of the `dx.md` write API on rustc 1.99.1, with stub types (F29).
- The `dx.md` TypeScript example against TypeScript 5.9.3, with stub types (F29).
- A Python model that follows the written algorithms literally (`exp/model/model.py`). It shows what the text says would happen. There's no Lotaki code to test.
- A second model for phases 8 to 10 (`exp/model/model2.py`), used in F39 to F45.
- A script over the piece tables: counts, levels, wording and which pieces wait for which (`exp/pieces/check.py`), used in F47 to F50.
- A throwaway crate showing that a test which checks nothing passes the "fail first" rule (`exp/vacuous`), used in F50.
- Four expressions through DTL's parser, in a scratch copy (F31).
- By a helper: the DQL and DTL test suites and DTL benchmarks, and the documents' examples through the two language servers.

**Read only:** all fabriq and kgkit evidence, and all DQL/DTL evidence not marked "run". Helpers did those sweeps. I reopened the source for the citations marked ✓ and rely on the helpers for the rest.

I edited none of the originals. The four repositories I read (fabriq, kgkit, DQL, DTL) are clean. fabriq-admin was only checked by a helper. I did not open Forge or Octopus, so the statements about them in `crates.md` are unchecked.

## Verdicts

| # | Claim | Verdict | Findings | What did hold |
|---|---|---|---|---|
| 1 | Commit algorithm | Broken | F1, F4, F5, F6, F7, F18, F19, F39, F41 | Group commit, flush before publish, and row and range checks are sound for `disk` writes that read their rows inside the transaction |
| 2 | Nothing lags | Broken | F2, F3, F4, F20 | Newer snapshots with an untrimmed log, apart from ranking |
| 3 | Branches | Broken | F3, F8, F9, F21, F39, F40, F45 | Row reads at the fork, including delete then re-insert, and O(1) creation. Index, unique and link reads work only if each entry is checked against its row |
| 4 | Any query live | Broken | F2, F4, F10, F20 | Filter queries with unchanged rules and no clock |
| 5 | Tenant isolation | Broken | F11, F22 | Key prefix, per-tenant search indexes |
| 6 | Lanes, moves, replicas | Broken | F2, F12, F13, F14 | A branch staying in its parent's lane |
| 7 | Undo and erasure | Broken | F15, F16, F38, F40, F45 | |
| 8 | Plugin interface | Broken | F4, F17, F23, F41 | 7 of the 18 table rows |
| 9 | fabriq-match | Broken | F24, F40 | Most rows are accurate |
| 10 | Cases complete and consistent | Broken | F25, F26, F38, F42, F43 | Two folder moves that would form a loop are caught by the conflict check |
| 11 | Benchmarks fair | Broken | F27, F42 | Rules 1, 2, 5, 6, 7 and 9 |
| 12 | Documents agree | Broken | F28, F38, F39 to F44, F48 | Locations fit phase 1's format |
| 13 | DQL and DTL | Broken | F30, F31 | 40 steps, Apache 2.0, tree-walking, the published benchmark figures |
| 14 | API achievable and simpler | Partly broken | F6, F29 | Tenant at compile time, typed IDs, retried async blocks |
| 15 | The pieces cover 1.0, in order, at the right level | Broken | F47, F48, F49, F50 | 115 pieces, no circular needs, most case rows have a piece, and commit, encryption, erasure and backup are level A |

---

## Serious findings

### F1. fjall silently drops acknowledged writes when the middle of its journal is damaged (claims 1, 10)
- **Breaks:** `cases:214` "Damaged file: Reported with what's affected. Never quietly skipped". `core:147` asks for proof of this. The proof fails.
- **Run:** 100 commits, each with `PersistMode::SyncAll`, then damage at commit 40.

| Damage | Result on open |
|---|---|
| One byte in a value | Error, correct |
| One byte in a start tag | Opens normally, 40 of 100 rows left |
| One byte in the end trailer | Opens normally, 40 of 100 rows left |
| Batch 40 zeroed | Opens normally, 40 of 100 rows left |

  Flipping one bit in each of the 61 bytes of a batch in turn: 15 lost data silently, 34 gave an error, 12 had no effect.
- **Cause:** `journal/reader.rs:71-73` treats any undecodable entry as the end of the file and truncates it. The first open therefore destroys the evidence.
- **Worse with a failed flush.** `design:27` and `cases:212` say writes stop "until the database is reopened". fjall reopens the same journal in append mode (`journal/recovery.rs:75`, `writer.rs:185-187`). On Linux a failed fsync can leave pages marked clean that never reached the disk. Later commits then flush successfully after a hole, and the next power cut truncates at the hole, losing them. I ran the hole (last table row) but not a real fsync failure.
- **Fix:** scan the journal before fjall opens it, and refuse if non-zero data follows the cut point. After a failed flush, recover into a new journal and never append to the old one. Report it upstream.

### F2. LSNs get reused after a crash or a restore (claims 2, 4, 6)
- **Breaks:** `design:63` "the client sends the last LSN it saw and carries on"; `scale:39` "the order is never mixed up".
- **Steps with `soon`:** LSN 1 is flushed. LSNs 2 and 3 are written with `soon`, and readers can see them (`scale:41`). A client saves position 3, and an indexer saves its files at 3. The power fails and the store recovers to 1. New writes take 2 and 3.
- **Result (model):** the client keeps two rows that no longer exist and never gets the two new ones. The index never indexes the new rows either, and checking hits can't find a row that was never a hit.
- **`disk` has it too:** restoring a backup to an earlier moment (`scale:43`) moves the counter back while clients, workers and exports hold later positions.
- **Fix:** add an incarnation number that changes on unclean recovery and on restore. Put it in every saved position, in log records and in index checkpoints. Indexers and workers must only consume flushed LSNs.

### F3. Search in a branch or in history needs a log that has been trimmed (claims 2, 3)
- **Breaks:** `design:45` "the log says which rows changed in between... That's also how search works inside a branch"; `match:58` history and branches cover "Everything, including search".
- **Steps:** create a branch and keep it. On day 8 the parent's log back to the fork is gone (`design:37`, 7 days). The parent's index is at today. Nothing lists which rows changed since the fork. The old rows are in `past`, but its key is ordered by row, so finding them means scanning all of `past`. History kept for a year has the same gap.
- **Before day 8** it works, but each search re-checks every row the parent changed since the fork.
- **Fix:** hold the log while a branch or history needs it, or keep an LSN-ordered list of changed keys next to `past`. Otherwise say search in old branches is a scan. Measure it in the phase 1 prototype.

### F4. Search-style indexes never say what a query read (claims 1, 2, 4, 8)
- **Breaks:** `design:21` "Lotaki records every key and index range it reads"; `design:59` rerun "when something it read has changed"; `plugins:71`, the five things an index kind provides.
- **Steps:** two transactions each search "leaking pump", find nothing and insert one. Neither read a key or range the other wrote, so both commit. That is write skew. A live search with zero hits has the same problem: a new matching row touches nothing it read, so it never reruns.
- **Fix:** add a sixth duty, "describe what this query depended on", with "the whole table" as the safe default. Decide it before search is built in phase 3.

### F5. Combining `add` breaks checks, or checks break combining (claim 1)
- **Breaks:** `core:112` "combine without clashing"; `core:126` hooks run on the caller's thread, and "Reads made by a hook count".
- **Steps:** stock is 1, with a rule that it can't go below 0. Two callers send `add(-1)`. Each check runs against its own snapshot and passes, and the commit thread combines them to -1 (model). If the check's read counts instead, every `add` on a table with a check, hook or row-based write rule clashes, and the hot counter is hot again.
- **Also:** each log record holds the whole row before and after (`design:35`), so one `add` on a row with a 1 MB body writes about 2 MB of log.
- **Fix:** evaluate checks for combined fields on the commit thread against the final value, or allow only declared bounds (`min`, `max`). Log combined operations as operations.

### F6. The natural way to save causes a silent lost update (claims 1, 14)
- **Breaks:** `dx:79` "so you don't carry version numbers around".
- **Steps:** `let mut a = acme.get(id).await?; a.status = Retired; acme.write(async |tx| tx.save(&a).await).await?;`. It compiles (run). The block read nothing, so there is nothing to conflict with. The whole old row overwrites whatever a colleague changed (model: their title edit is gone).
- **Fix:** loaded rows carry their version, and `save` checks it unless the row was read in this transaction. Blind overwrite gets its own name.

### F7. Write keys can return a false success, a false refusal or a second application (claim 1)
- **Breaks:** `core:114` "sending the write again returns the first answer"; `cases:36` "same key with different content: Refused".
- **Four sequences:**
  1. A write is acknowledged under `soon`, then resent with `disk`. It returns the stored answer with nothing to flush. A power cut loses a write that `disk` acknowledged.
  2. Two sends of one key land in the same group. The second must not be answered before the flush. The text doesn't say so.
  3. A block is resent. `Note::new` makes a new ID, so the content differs and it is refused. Or the block re-reads its own first effect, reports "not enough balance", and never reaches the commit thread where the key would match.
  4. A phone resends an offline write after 25 hours. The key is gone and the write applies twice.
- **Also:** none of the eight keyspaces (`core:60-69`) holds these keys, and nothing ties a key to the person who sent it.
- **Fix:** look the key up before running the block and again at commit. Bind it to the caller and to the request, not the resulting rows. Flush before answering a stronger request. Reject expired keys explicitly by putting a timestamp in the key.

### F8. `past` can't tell when an index entry first appeared (claim 3)
- **Breaks:** `core:71` "branches can be added in phase 7 without changing any key"; `core:116` "the one part of branching that touches the format".
- **Evidence:** only `row` values carry the LSN they were written at (`core:94`). `index` and `link` values are empty, `unique` holds a row ID, and `plugin` holds opaque bytes.
- **Steps:** fork at 15. At 21 a plugin index creates the key `count:late`. Reading at 15 finds no old version, so it returns the value from 21 (model). For ordinary indexes the row can be fetched and checked, so every index entry costs a row read plus a `past` lookup. For plugin bytes the core has nothing to check against.
- **Also:** no way to record "this row was deleted in the branch" is described. That needs a tombstone in the row format.
- **Fix:** stamp every value with its LSN, or write an "absent before" record to `past`. Define the row tombstone now. The keys can stay, the values can't.

### F9. Merging a branch allows write skew and has a size ceiling (claim 3)
- **Breaks:** `design:73` "If both sides changed the same row, you're shown both".
- **Steps:** one slot is left. The branch books it with row B, and the parent books it with row P. The rows differ, so nothing is shown and both are kept. The core prevents exactly this inside one tenant (`core:118`), but a branch's reads aren't recorded.
- **Also:** the merge is one transaction, so it is refused over 64 MB (`core:104`).
- **Fix:** rerun checks and hooks on the merged state, document that range conflicts aren't detected, and define staged merges.

### F10. Resuming is wrong when access or time changed during the gap (claim 4)
- **Breaks:** `design:63` "then every change after it"; `cases:92` "Access removed while watching: The rows disappear"; the phase 4 gate (`plan:78`).
- **Steps, access:** a user's site changes from s1 to s2 while offline. No asset row changed. The resumed client keeps the s1 rows and never gets the s2 rows (model). The old rows stay on screen, so this is also a leak.
- **Steps, clock:** `due < now()` with an hour offline. A row became due with no write, so the log has nothing to send.
- **Also:** for joins, walks and search, the difference needs the result as it was at the client's LSN, which isn't kept. "Carries on" can only mean a fresh result.
- **Fix:** put a fingerprint of the caller's rights and the rule version in the resume token, and send a fresh result when it differs. Do the same for clock queries and all rerun queries.

### F11. Tenants can learn about each other (claim 5)
- **Breaks:** `design:14` "One tenant can't see or slow down another".
- **Three paths:**
  1. **LSN gaps.** One counter per lane (`core:79`), and clients hold LSNs. A tenant that writes at 5000 and then 5901 knows its neighbours made 900 transactions.
  2. **Custom fields.** "Tables are defined once for all tenants", and customers can add their own (`design:97`, `match:31` "visible everywhere at once"). Customer A's field names then appear in customer B's schema tool, error hints and generated agent tools. fabriq has the same limit (✓ `migrations/0033_dynamic_entity.go`: "instance-global schema, not tenant data").
  3. **Native plugins** have "Full" trust (`plugins:89`) and share a process. `plugins:31` says everything a plugin touches is "already limited to one tenant". That is an API convention, not a boundary.
- **Fix:** opaque resume tokens, per-tenant schema overlays (which need a place in `meta`), and wording that native plugins are trusted code.

### F12. Splitting one tenant contradicts the promise that makes it possible (claim 6)
- **Breaks:** `scale:18` "Going up a step doesn't change your code or your files... changes are ordered within a tenant".
- **Steps:** step 6 (`scale:16`) splits a tenant across lanes, and each lane has its own LSN counter (`core:79`). The tenant now has two orders. The key `tenant, LSN, position` can hold two records with the same LSN. A fork point, a snapshot and a resume position can no longer be one number, and unique and link checks span two commit threads.
- **Fix:** reserve a lane or shard part in positions now, or remove step 6 from the "no file change" promise.

### F13. The log can't rebuild a copy of the database (claims 1, 6)
- **Breaks:** `design:37` "undo and replicas all read this one log"; `scale:20` a tenant moves by "following the log"; `cases:224` "Another takes over".
- **Steps:** a client writes with key K. The log record (`design:35`) doesn't include K. The tenant moves, or its machine dies. The client resends K, the new home has never seen it, and the write applies twice. Schema, tenant records, worker positions and plugin private data are also outside the record as described.
- **Also:** the log is keyed by tenant first (`core:67`), so a replica that follows a lane in order has to merge every tenant's range. With 10,000 tenants that is 10,000 ranges.
- **Fix:** decide what a complete log record contains, and add a lane-ordered index or stream. Prove it in phase 1 by rebuilding a second store from the log alone and comparing the two.

### F14. Shared tables diverge between lanes, and moves lose their history (claims 3, 6)
- **Breaks:** `scale:22` "Shared tables are copied into every lane and updated through each lane's own log".
- **Steps, divergence:** an operator deletes country XK. Lane 1 applies it. In lane 3 a tenant has just added an address in XK, so the link check refuses. The lanes now disagree for good, and no rule says which is right.
- **Steps, move:** a branch forked in lane 1 at LSN 500 reads the shared table as of 500. After a move to lane 3, that lane's shared copy has other LSNs and never kept that moment.
- **Also unstated:** the moved tenant's new lane counter must start above its old one, and the tenant-to-lane map needs one home. Today `meta` sits inside a lane, so a crash during the switch can leave two owners or none.
- **Fix:** two-step shared changes (check in every lane, then apply), a versioned shared history that travels with the tenant, and a catalogue outside the lanes.

### F15. Undo fails on the case it was designed for (claim 7)
- **Breaks:** `ai:45` "If someone has edited a row since, that row is left alone"; `cases:201` "Makes 300 wrong changes: Undo the run"; the phase 7 gate.
- **Steps, embeddings:** an agent changes 300 assets that have a `#[meaning]` column. The embedding worker then updates the vector column on all 300 (`design:83`, `dx:57`). Every row has been edited since, so undo restores nothing. Stored model answers (`ai:85`) do the same.
- **Steps, dependants:** a run creates customer C, and a person adds an order for C. C itself is unedited, so undo deletes it. Either the link check refuses, or a schema cascade deletes the person's order.
- **Steps, unique:** a run renames A from "x" to "y", and a person creates B as "x". Undo clashes.
- **Same cause elsewhere:** `save_if_unchanged` reports a conflict when only the embedding changed.
- **Fix:** track versions per column, or keep derived columns outside the row version. Compute undo as a plan that includes dependants and show it first. Reword the gate, since a run can't always be undone whole.

### F16. "Can't be found anywhere" contradicts the backup design (claim 7)
- **Breaks:** `plan:81` "an erased person can't be found anywhere Lotaki keeps data" against `cases:233` "Kept on a list and removed again after any restore".
- **Steps:** the person's data stays readable in old backups, and the list itself names them. If the list lives in the database and the database is lost, restoring an older backup brings the person back with no list to remove them.
- **Also missing:**
  - fjall deletes are tombstones, so the bytes stay until compaction. Unique emails are in unencrypted keys (`cases:234`).
  - The log names who made each change (`design:35`), so erasing a person means rewriting other rows' history. "Regulated records" (`cases:19`) wants the opposite.
  - Replicas and backup streams read the log forwards, so they never see an old record being rewritten.
  - The hook for assertions "that can never be changed" (`plugins:117`) would refuse the erasure. Nothing says which wins.
- **Fix:** a key per person for their fields, destroyed on erasure, which covers old backups. Store the actor as an ID that can be unlinked. Add an erase record to the log format. State precisely what the receipt covers.

### F17. `kg` can't validate its own graph (claim 8)
- **Breaks:** `plugins:115` "Ontology checks on every write... Yes", with `plugins:60` "Row policies are applied by the core wherever rows are read".
- **Evidence:** kgkit deliberately validates outside the caller's view (✓ `ontology_write.go:28-46`, "never returns raw validation rows to the caller").
- **Steps:** an edge type allows one outgoing edge. A caller who can't see project B's edge adds a second. The hook reads through the policy, sees none and commits.
- **Other gaps in the interface:**
  - Edge visibility depends on both end nodes (✓ `access.go:122-131`), but policies aren't said to read other tables or know the caller.
  - Publishing a source is a guarded replace of up to 50,000 items in one transaction (✓ `source_stage.go:13-15, 115-117`), with version checks and retractions. `import` is never said to run hooks, delete or check conflicts, and it isn't in the plugin-point table.
  - Workers have no stated identity, so one could send a hidden field to an outside embedder. kgkit refuses that (✓ `access.go:144-161`).
- **Fix:** a privileged read for hooks that still counts for conflicts and can't reach the caller. Policies that receive the caller and may read other tables. `import` specified as a plugin point. Workers that run with a named identity.

### F39. Packed time series don't fit phase 1's keys, values or log (claims 1, 3, 12)
- **Breaks:** `plan:98` "None of these should force you to rewrite your data".
- **Keys:** `cases:106` wants readings "sorted by source and time". Row IDs are "text or 16-byte UUIDs" (`core:75`), so (source, time) can't be a row's key. Neither can an integer.
- **Values:** readings are "packed by column in time order" (`design:82`), but no keyspace holds packed blocks. A block mixes readings from many LSNs, and a value carries one LSN. Model: fork at 15, then pack readings from LSNs 10 to 20 into a block stamped 30. The branch sees none of them or all 11. The right answer is 6.
- **Log:** a batch record "points at" its rows (`core:98`), where every other record contains them (`design:35`). Late readings, corrections and thinning change those rows afterwards. Model: a resuming client sees a reading the live client didn't, and after delete-by-age a replica, backup or undo finds nothing.
- **Fix:** ordered multi-column row keys. Per-reading LSNs in a block until nothing older needs them. Batch records that contain the packed readings, or point at blocks that never change and outlive the log.

### F40. Files fall outside undo, history, branches and backup (claims 3, 7, 9, 12)
- **Breaks:** `design:89` "Each can be used in one query and changed in one transaction"; `plan:83` "no file is lost"; `scale:43` restore "to a chosen moment".
- **Steps, undo:** a run deletes a row that has a file. The count reaches zero and the file is "removed later" (`cases:145`). On day 3 someone undoes the run. The row returns and the file is gone (model). A branch or history read has the same problem.
- **Steps, backup:** the backup streams the log. File bytes aren't in the log, so a lost machine loses every locally stored file, and a restore to last week points at files since removed.
- **Steps, clean-up race:** clean-up drops the record for an unused file and starts deleting it. The same content is uploaded again and its row commits. The slow delete lands last, and an acknowledged file is lost (model).
- **Contradiction:** `match:79` says "no repair job", while `cases:145` describes one. fabriq protects new files with a grace window (✓ `adapters/trove/reconcile.go:26-45`), which Lotaki's text doesn't mention.
- **Fix:** count references from `past`, branches, the log and the backup period. Give each stored object a unique generation, so a late delete can't hit a new upload. Say how files are backed up. Erasure must override all of it.

### F41. Merging edits needs the commit thread, and plugins can't reach it (claims 1, 8, 12)
- **Breaks:** `design:86` "A column that merges edits"; `match:75` "in ordinary transactions".
- **Steps:** 50 people type in one document. Each edit changes the same row, so overlapping edits clash and rerun, and an unlucky one gives up after 10 attempts (`core:110`). The only operations that combine are `add`, `max` and list append (`core:112`). `lotaki-docs` is a plugin (`crates:73`), and a plugin can't touch the commit thread or the row and log formats (`plugins:25-26`). No plug-in point defines a new merge.
- **Volume:** the log keeps the whole row before and after. For a 100 KB document with 50 people making 5 saved edits a second each, that is 50 MB/s, or 180 GB an hour, kept for 7 days. fabriq appends edits separately and writes the row once per quiet period (✓ `adapters/postgres/document.go:766-771`).
- **Also:** a row over 4 MB is refused (`cases:45`), so a document whose merge data grows past that can't be edited until it's compacted.
- **Fix:** store edits as rows of their own and build the readable version from them, or add a "merge operation" plug-in point that logs operations. Decide in phase 1, since it shapes the log.

### F49. Twenty pieces that can lose or leak data get a light review (claim 15)
- **Breaks:** `building:45`, your own rule that isolation, access rules, erasure and backup are level A. At level C you read one page. At B you skim the code.

| Piece | Now | What a mistake does |
|---|---|---|
| 1.1 Checks on every change | C | Every other rule in the process depends on them |
| 1.4 Fake disk, 1.7 Simple model | C | They prove the commit thread. If they're wrong, a level A piece passes while faulty |
| 1.16 Hook list | C | Skipped hooks, or hook reads left out of the conflict check |
| 2.3 DTL reading, 2.4 DTL running | B, C | Access rules run on them. The Go parser's ignored trailing text (F31) is this kind of bug |
| 2.9 Planner | C | A wrong filter shows hidden rows, and a filtered `delete` removes the wrong ones |
| 4.5 Shared copies | C | One result goes to many people "by access level". A wrong key leaks. Shared results (6.8) are A for the same reason |
| 4.7 Reactors and workflows | C | Lost or repeated events after a restart |
| 5.4 HTTP and gRPC | C | The tenant comes from the login here (`design:93`) |
| 5.9 TypeScript client | B | Loses or repeats offline writes, and keeps rows after access ends |
| 5.11 Admin API | C | Tenants, keys and backups across all customers |
| 6.4 Embeddings | C | Sends row text to an outside company |
| 6.9 Hints and content guard | C | Hints can name hidden values (`ai:69`) |
| 8.2 Late readings, 8.3 Thinning | C | Changes or deletes stored data for good (F39, F43) |
| 9.3 Syncing | C | Loses offline edits, or accepts them after access ends |
| 9.6 Sharing | C | Access rules |
| 10.3 Kept totals | C | Reveals hidden rows (F42) |
| 0.6 Plugins on paper | B | Decides what the format must hold (F8, F41) |

- **Cost:** 53 of the 115 pieces are already level A. These make 73, or up to 58,400 lines at 800 each.
- **Fix:** split out the dangerous part as its own small A piece, such as admin permissions or the key for shared copies, and leave the rest at C. For 0.3 and 0.4, read the results and not the throwaway code.

### F50. The process doesn't stop faulty work from passing (claim 15)
- **Breaks:** `building:17` "The builder never marks its own work" and `building:244`. The split of roles is a real help, and stops the simplest cheating. These routes stay open:

| Route | Evidence | Fix |
|---|---|---|
| A test that checks nothing passes "fail first" | Before any code exists, every test fails because it doesn't compile. Run: a test comparing a value with itself failed first, then passed on code that creates money | Run the tests against a stub that compiles and against broken versions |
| The brief is wrong | Test writer, builder and breaker work from the planner's brief. Nobody checks the brief against the documents, and the planner also edits those documents (`building:12`) | You approve changes to promises. The breaker works from `cases.md` and the design, not only the brief |
| Tests change without you | `building:245` asks for approval but doesn't say whose. `building:17` brings it to you only if the planner thinks a promise changes | You approve every changed or removed test |
| "The builder can't edit them" is only an instruction | No mechanism is named. A builder can also skip tests, or change build settings and CI | CI runs the test writer's own commit, and rejects builder changes to tests, CI and build files |
| Weak tests meet weak review | Only critical pieces are damaged on purpose (`building:24`). Level C gets neither that nor your reading | Do it automatically for every piece |
| Findings get waved away | "Real findings are fixed" (`building:25`) doesn't say who decides | The breaker decides, and you see each rejected finding |
| The summary flatters the work | Nobody is named as its author (`building:26`) | The breaker writes its own part, unedited |
| A light piece edits critical code | The level belongs to the piece. 1.16 is C and sits in the write path | Set the level by the files touched |
| Two good pieces are wrong together | Breakers attack one piece. F5, F13, F15 and F40 all sit between pieces. Nothing reruns the tests after a merge | Rerun everything on the merged result, and end each phase with an attack piece |
| Slow tests come too late | Power cut and damage tests run nightly (`core:162`), after a merge | Level A waits for them |
| Pressure lowers the level | When you become the queue, the answer includes "more level C" (`building:246`), which can be read as permission to downgrade | Fewer agents only. Never lower a level to save time |

- **Shared blind spots:** agents built on the same model tend to misread a brief the same way. Use a different model for the breaker where you can, and keep the outside reviewer from phase 5 on, not only phase 11.

---

## Moderate findings

**F18. The conflict window is shared and short (claims 1, 5).** `core:118` keeps "the last 100,000 changes". At your measured 19,611 commands a second with five keys each, that is about one second if a change means a key. Any slower transaction is retried and gives up after 10 tries, with no real conflict. If a reading counts as a change, 100 sensor batches of 1,000 empty the window. One tenant's import empties the window for the whole lane, which breaks `design:14`. Fix: check older transactions against the stored log, and size the window per tenant.

**F19. Row versions can repeat (claim 1).** Delete a card at version 4, recreate it with the same ID and edit it three times. `put_if_version(card, 4)` from an old form then succeeds (model). Fix: compare the row's LSN, which is already stored.

**F20. Ranking differences aren't "tiny" and change the results (claims 2, 4).** `design:43`. With 10 saved documents and 20 unsaved ones, the order of two hits flips (model: 1.99 against 0.26 becomes 0.37 against 1.29). With a limit, that changes which rows you get. A save then alters results with no write, so a live search invents a change and paging by score can repeat or skip. This contradicts the test at `design:130`. Fix: merge word statistics from both parts at the snapshot, or define results as approximate and freeze scores for a paging session.

**F21. Branches and rules don't fit together (claim 3).** `dx:160` shows a branch named `try-new-rules`, but rules live in a schema shared by all tenants (`design:97,103`), so a branch can't try any. In the other direction, someone removed from a team after the fork is still a member inside the branch, so they keep access there. What happens to a child when its parent branch expires (`cases:205`) isn't stated. Fix: evaluate access against the parent's current state, and say whether branches can carry their own schema.

**F22. Per-tenant index saves can't keep the schedule (claims 2, 5).** One index per tenant (`design:99`), 170 ms per save (`design:41`), save every second (`scale:83`), two job threads (`scale:90`). That is about 12 saves a second, so 1,000 steadily writing tenants are each saved every 85 seconds. Then "writes are held back" (`design:52`), and one tenant slows another. Fix: save by backlog size, and benchmark many active tenants. The plan only tests idle ones.

**F23. Index plugins run on the commit thread (claim 8).** `core:107` adds index entries there, so a slow or panicking index kind stops the whole lane. `plugins:58` says slow plugins only slow their caller, and `cases:221` covers jobs and hooks only. Other kgkit gaps, from the helper: no timer point for PageRank, workers skip a failure where kgkit's durable ones stop (✓ `durable/processor.go:159-169`), and trait filters need a multi-value index (✓ `search.go:245-247`), not an expression index. Fix: compute index entries on the caller's thread, and add those points.

**F24. `match` misdescribes fabriq in at least nine places, and Lotaki in two (claim 9).**

| Line | Says | Source |
|---|---|---|
| `match:24` | Search, vectors, history, branches and files reported as unconfirmed | Vectors and locations are erased. The unconfirmed list is streams, graph, search, cache, live subscribers and backups (✓ `retention.go:62,141,159`). History, branches and files aren't on the receipt at all, which is worse |
| `match:103` | Postgres and Redis at least | Postgres alone works (✓ `config.go:236,490-500`), and `benchmarks:12` says so |
| `dx:178` | Several services on a laptop | `fabriq dev` is one command plus a Postgres (✓ `cmd/fabriq/dev.go:43,112`) |
| `dx:176`, `match:15` | Pass a bookmark to see your own write | Nothing reads the bookmark (✓ no caller of `BookmarkFromContext`). fabriq is worse than described |
| `match:30` | Hand-written migrations | `schema diff --emit-migration` generates them (✓ `cmd/fabriq/schema.go:92-106`) |
| `dx:171` | Columns are strings checked at run time | Generated typed fields exist (`core/schemagen/gen.go:99-102`), and `match:32` credits code generation |
| `benchmarks:52` | 236 ms to add a tenant | 47 s for 200 tenants, 16 at a time (✓ `loadtest_catalog_test.go:28`), so about 3.8 s each, and in the slowest mode only |
| `match:79` | Lotaki needs "no repair job" for files | `cases:145` describes one |
| `match:119-121` | What's left after 1.0 is failover and the 1.2 list | It leaves out the live query cluster (`match:68`), Warden (`match:108`) and Cypher |
| `match:17` | Actions as agent tools are new | fabriq already does this (`forgeext/agentmcp/actions.go:15,26`) |
| `benchmarks:31` | fabriq has a kill-during-writes test | It injects an error into in-memory fakes (✓ `scorecard_test.go:120-133`) |

Not covered by any row: custom event tracking, percentiles and count-distinct, hashing and field allow-lists before export, relationship rows that carry data, moving a live window for infinite scroll, `ai doctor`, checking citations against current rows, refusing a Postgres role that bypasses row security, running on the host's own connection, pinning a tenant to a shard, the read-only SQL console, and fetching or bulk-deleting vectors by metadata.

**F25. Missing cases (claim 10).** None of these is answered in the documents:
1. Rows that expire by themselves (sessions, tokens)
2. Primary keys made of several columns
3. Renaming a table or column, or changing a row's ID
4. Integer or decimal overflow, including in `add`
5. The same text in two Unicode forms in a unique index
6. A value over 1 KB in an indexed column, and adding an index to data that has one
7. A schema change committing while a transaction prepared under the old schema waits
8. Access that ends at a set time, with live queries and shared results open
9. Rights revoked between the check and the commit
10. Login keys revoked or rotated while connections are open
11. Cancelling a running query
12. Going back to the previous Lotaki version after an upgrade
13. The log filling the disk before 7 days (`log.keep` has no size limit)
14. An `import` abandoned halfway, or clashing with live writes
15. Two copies of one database running after a machine snapshot
16. Restoring a tenant into another installation where its number is taken
17. Closing a tenant that has branches
18. Exporting everything held about one person
19. A panic or out-of-memory on the commit thread

Missing from the five new sections:

20. Readings that arrive after their raw data was thinned
21. The same source and time with a different value
22. Adding a column to packed readings
23. Erasing one person's readings from a shared block
24. Someone entering or leaving an area
25. Height, and distances on a curved surface against a flat one
26. Access removed while someone edits a document offline
27. People who may comment but not edit
28. An agent's edits to a document people also edited, when its run is undone
29. A document in a branch that is then merged
30. A download or upload link that outlives the person's access
31. Older versions of a file
32. Files in history, branches and backups
33. File names that differ only by capitals or Unicode form
34. A total whose maximum is deleted
35. Totals for someone who can't see every row

**F26. Case answers that are wrong or conflict (claim 10).**
- `cases:57` "nothing repeats or is skipped" is false when the sort value changes between pages. Model: one row skipped, one repeated.
- `cases:66` limits a snapshot to 5 minutes. Backups, tenant moves, index rebuilds and big exports need longer ones.
- `cases:185` with `core:94`: missing columns read "the column's default". Change that default later and every old row changes silently. Store the default that applied when the column was added.
- `cases:83` hides blocked paths, but walking hidden rows uses budget, so "incomplete" (`plugins:75`) reveals them.

**F27. The benchmark bar can be met while losing what matters (claim 11).**
- The bar is the goal met on 16 of 22 tests (`benchmarks:81`), so six can be missed. Lotaki could miss concurrent writes, filtered lists, text search, vector search and relationships, plus one more, and still pass. A result more than 20% behind fabriq is allowed if the docs explain it.
- Rule 8 gives no speed result to a system that fails correctness, and `benchmarks:29` requires a write to be searchable straight away. fabriq with Elasticsearch is eventually consistent by design, so its full setup is disqualified before any race.
- Goals may change "never after seeing Lotaki's" (`benchmarks:35`), but Lotaki is measured from phase 1 (`benchmarks:81`).
- `plan:31` sets a different bar: beating fabriq on the published benchmarks and in all ten tasks.
- The new tests against TimescaleDB and ClickHouse fall outside the rules. Rule 4 defines fabriq's "two real forms" (`benchmarks:12`) and neither includes ClickHouse. The 20% limit is only "behind fabriq", so Lotaki can lose to those two by any amount without explaining it.
- The comparison is with a released fabriq, while `match` describes a commit 55 later.
- Whether "256 users" share one tenant isn't stated. That choice decides the result.
- Fix: name must-win tests, cap any loss, let fabriq wait for its projection in the correctness test, and freeze goals before Lotaki runs.

**F28. Documents that disagree, and hidden dependencies (claim 12).**

| Where | Problem |
|---|---|
| `design:25,27` and `scale:35,41` | Readers never see unflushed data, and flush-on-commit is the only form the storage layer has. `soon` and `memory` need both rules broken |
| `plan:44` and `plan:45` | Search needs log-following workers with saved positions. The plan puts those in phase 4, and `building:139` builds them in phase 3 |
| `cases:173` and `cases:174` | Shared tables (phase 2) are written by an operator. The operator handle is phase 5 |
| `ai:79` and `plan:48` | Agent tools in phase 6 include branches, which are phase 7 |
| `plugins:120` and `plan:85` | The `kg` gate needs a trigram index that is in no phase and no crate |
| `cases` rows marked phase 1 and `core` | Cascades, the 4 MB row limit, reserved disk space and the transaction time limit are in no phase 1 work item |
| `design:12` and `scale:22` | "Everything you read in one query comes from the same moment" can't hold for operator queries across lanes |

**F29. `dx.md` code that fails as written (claim 14).** The write block compiles in a plain async function (run). Inside `tokio::spawn`, where server handlers need it, it fails with "implementation of `AsyncFnMut` is not general enough". `async move |tx|` compiles in every case I tried, so the examples should use it. Two more: moving a captured value into `tx.insert(note)` fails because the block can run twice, and `?` on an app's own error type fails unless the signature allows it. The TypeScript example typechecks once `rows` isn't declared twice. Requiring `embedding: Vector<768>` on the struct means a new `Asset` can't be built before its embedding exists, so it should be optional.

**F30. DQL already has a text form, and it isn't this one (claim 13).** `languages:27`, `dx:120` and `plan:124` present it as new. `pipe.ParseText` exists (✓ `dql/pipe/textual.go:14-26`) with `source`, `groupBy`, `aggregate` and backticked DTL. The `languages.md` example fails in it (run). The backticks exist because `|` is also a DTL operator, so the proposed bare form is ambiguous.

"Convert into each other without losing anything" (`languages:41`) is also false for the grammar shown. It can't express stage graphs (`id`, `from`), nested pipes in `branch`, `merge` and `intersect`, classic non-pipe documents, step options, or query-level fields such as `viz`. Fix: extend the existing grammar, define a canonical form, and promise text to document to text only for that form.

**F31. The two languages don't agree with themselves on basic semantics (claims 5, 13).**
- DTL says null equals null (✓ `executor.go`, `equalValues`), while SQL and pushed-down DQL don't. Under `allow read when user.site == site`, a user with no site sees every row with no site. If the same rule becomes an index lookup (`languages:51`), it may answer differently. Severity rises to serious if access rules ship before this is settled.
- The phase 2 gate wants the Go test files to pass and SQLite to agree (`plan:76`). On nulls, empty sums and `NOT`, both can't be true. The new draft picks the SQL answer for a total over no rows ("Count is 0, the others are empty", `cases:161`), which the Go versions don't give: they return 0.
- DTL numbers are int64 and float64 only (✓ `NormalizeNumber`), so "exact decimals" (`cases:47`) need a language change nobody has listed.
- "Limits on time, memory and depth" (`languages:55`): depth is on, time is off by default (✓ `registry.go`), and there is no overall memory limit.
- DTL's `ParseExpression` ignores trailing input (`parser.go:90-110`). Run: `user.site == site AND active` and `a == b garbage here` both parse with no error. In an access rule, the dropped part widens access.
- No exported test files exist in either repository, and DTL's `SPEC.md` doesn't cover equality or precedence.

**F38. The five kinds of data moved into 1.0 bring new conflicts (claims 7, 10, 12).**
- Time series are "Append-only tables... One log record covers a batch" (`design:82`), but late readings go "in the right place" and correcting one is "an edit like any other" (`cases:103`, `cases:110`). Undo, live updates and erasure for one reading then need to reach inside a batch record. F39 covers the storage side.
- Searching a document being edited can be "at most a second or so old" (`cases:135`). That breaks "Nothing lags" (`design:39-52`) without saying so.
- Erasure and branches are proven at the end of phase 7 (`plan:81`), then phases 8 to 10 add new places that hold data. The erasure list (`cases:231`) doesn't mention shared-document edits, sensor batches or the column copies used for totals.
- Phases 6 to 10 are "three tracks that rarely meet" (`plan:57`), with 8 and 9 starting beside 6 and before 7 (`building:59-61`). But locations "with history" (`match:54`), document history (`match:77`) and the sensor benchmark all need phase 7.
- The storage sketches are due in phase 0 by `plan:74` and `building:79`, and during phase 1 by `core:90`.
- Fix: rerun the phase 7 gate after each of phases 8 to 10, and settle the batch record in the sketches, because it is part of the log format.

**F42. "Match a full scan exactly" can't hold for floats, and stored totals ignore access rules (claims 10, 11, 12).**
- The phase 10 gate (`plan:84`) needs exact totals while rows are corrected. Model: add 1e16 and 1.0, delete the 1e16, and the kept total says 0.0 where a scan says 1.0. The same 100,000 floats added in two orders also differ. Decimals and integers are fine. Fix: scope the gate to them, or use exact float summing.
- Rules apply before counting (`cases:179`), so a stored total is only right for people who can see every row. Everyone else needs the full scan, and the benchmark doesn't say which case it measures.
- The default budget stops a query at 10 million rows (`scale:86`), so the 100-million-row benchmark (`benchmarks:65`) fails on default settings.

**F43. Thinning old readings breaks other promises (claims 10, 12).**
- Duplicates are "kept once, by source and time" (`cases:104`). Once raw readings are thinned, a resend has nothing to match. Model: an hourly total of 60 becomes 61.
- Late data must correct finished totals (`cases:103`). A maximum or percentile can't be corrected without the raw readings.
- "You name the zone" (`cases:160`). Hourly buckets in UTC can't make a day in India (UTC+5:30). Model: an event at 23:40 local time lands in the next day.
- The same source and time with a different value could be a duplicate or a correction. Nothing says which wins.
- Deleting by age: rows are sorted by source, so old data isn't one range. fjall's public API has no range delete. `lsm-tree` underneath has one, but it only drops whole tables inside the range (✓ `abstract_tree.rs:162-171`) and bypasses the journal and log.
- Fix: keep a duplicate window and a "too late" rule, thin at 15 minutes or finer, and group storage by time first.

**F44. Phases 8 to 10 are in the wrong order (claim 12).** Phase 8 needs columns packed on disk (`design:82`) and totals that correct themselves (`cases:103`, "live totals" at `cases:22`). Both are phase 10's work (`crates:74`), and `building:60` keeps that order. Its goal is to match TimescaleDB on hourly averages, which depends on them. Fix: build the column storage first, then time series on top.

| Phase | Needs | Phase 1 gives |
|---|---|---|
| 8 | Keys of source and time | Text or UUID IDs |
| 8 | Many LSNs inside one block | One LSN per row |
| 8 | Self-contained batch records | Records that point at rows |
| 8 | Cheap deletes by age | One delete per key, each logged |
| 8 | Conflict tracking per batch | A window that 100 batches of 1,000 readings fill |
| 9 | A merge defined by a plugin | Three fixed operations |
| 9 | Edits logged as edits | Whole rows, before and after |
| 9 | File references from old versions | Nothing |
| 10 | Column blocks readable at an older LSN | The log, for 7 days (F3) |

Locations fit phase 1's keys and values. They need F4 fixed, because "nearest 10" has to report which area it read.

**F45. Copies of a shared document can corrupt a merge or bring back erased text (claims 3, 7).** Merging formats usually rely on every editor having a unique ID and counter. A branch or a restored backup copies those, so the parent and the copy can both issue "editor 7, edit 12" with different text. Merging them then drops or scrambles one. In the other direction, a laptop holding the old document can reconnect after an erasure and merge the erased text back in. This is read from the design, not run. Fix: a generation number per document that changes on fork, restore and erasure, with older clients made to start again.

**F47. Some 1.0 promises have no piece (claim 15).** I matched every row of `cases.md` and `fabriq-match.md`, and the features in the other documents, against the 115 pieces. A brief lists the rows it covers, but nothing checks that every row is in some brief. Phases 0 to 2 are "ready to brief" (`building:67`), so their gaps matter most.

| Phase | Promised, with no piece | Where |
|---|---|---|
| 1 | The `soon` and `memory` durability settings | `scale:32-37` |
| 1 or 2 | The async API that wraps the blocking core, with embedded and remote behind one crate | `core:33`, `crates:83` |
| 2 | Checks on rows, and `validate` for old rows | `cases:51`, `core:180` |
| 2 | Indexes on expressions, including unique without capitals | `cases:50`, `plugins:119` |
| 2 | Shared tables, and copying them into every lane | `cases:173`, `scale:22` |
| 2 | Gapless counters | `cases:49` |
| 2 | Saved functions, computed columns and triggers | `languages:51` |
| 2 | The tool that turns plans into SQL to compare with SQLite, which is a phase 2 gate | `languages:65`, `plan:76` |
| 2 to 9 | The `match`, `near`, `walk` and `as of` steps in DQL and both builders | `languages:43` |
| 4 | Cascades that run in stages | `cases:41` |
| 4 | Old events converted when read | `cases:192`, `match:20` |
| 4 to 6 | Preview of any write | `match:17`, `ai:40` |
| 5 | The operator handle, and moving something between two tenants | `cases:174-175` |
| 5 | Accepting only the queries that were in your code | `dx:107` |
| 5 | `servekit-jobs`, `servekit-cli`, `lotaki tune`, `config explain`, `build --with` | `crates:42-43`, `scale:71`, `plugins:93` |
| 6 | Listing what an agent saw, model calls in saved functions, `docs --for-agents`, the badly behaved agent test | `ai:59,81,85,92` |
| 7 | Propose: work in a branch and wait for approval. BranchBench | `ai:42,91` |
| 7 to 10 | Branches, history, undo and erasure for sensor data, locations, documents, files and column copies | `design:89`, `match:58` |
| 9 | File locks and mounts, and encrypted external sources | `match:80,82` |
| 11 | The trigram index `kg` needs | `plugins:120` |
| 12 | The code that upgrades old files. 12.2 only tests it | `cases:217` |

  Named nowhere, though an existing piece could take them: transaction time limit, pinned reads, held-back disk space, one memory limit, network drive warning, secrets kept out of logs, object storage outages, file scanning, lost-file check, idle tenants, generated types and drift check.

  Gates with no piece: someone else trying the API (phase 0), the tenant security review (phase 5, and 11.5 is six phases later), and the per-phase guide, fabriq comparison and separate reviewer (`plan:88`). `plan:111` says search merging and live queries each have "a prototype before anything depends on it". Only branches do.

  Fix: keep a table from every promise to a piece, and have CI fail if a row has none.

**F48. Needs are missing or backwards (claim 15).** Phases 3 to 12 have no "needs" at all, so their order can only be guessed from the numbers.

| Piece | Problem |
|---|---|
| 1.4 and 1.7 | The fake disk and the simple model are how `core:137-139` tests the commit thread and conflicts. Only 1.18 waits for them, so 1.9 and 1.13 can be approved without them |
| 1.10 | Needs only 1.9, so crash tests can finish before indexes, links, write keys, `past` and the feed exist. Run them again after 1.17 |
| 1.8 | Its "two tenants" test needs a store, so it needs 1.2 |
| 1.18 | Goals may not change after seeing Lotaki's numbers (`benchmarks:35`), and nothing measures fabriq first |
| 2.3 | Checks DTL against real column types (`languages:53`), so it needs 2.7 |
| 2.9 | Needs DTL running (2.4) and table definitions (2.7). It lists only 2.2 |
| 2.13 | `dql!` needs the text parser in 2.6 |
| 0.8 | Doesn't wait for the plugin paper test (0.6). The pages in 0.5 don't cover encryption or erasure, which change rows, log and keys in 7.7 and 7.8 |
| 5.7, 5.8 | Deleting with a receipt, and backups, are built before the receipt (7.8), per-tenant backup keys (7.7), the removal list (7.8) and files (9.5). Backup gets rebuilt |
| 6.6, 6.7 | Approval of proposals and branch tools come before branches (7.2) |
| 8.1 to 8.3 | Come before the column storage and kept totals of 10.1 and 10.3 (F44) |
| Tracks 2 and 3 | Start beside phase 6, so phases 8 and 9 can finish before phase 7 exists |
| 12.1, 12.2 | The format is frozen before upgrades are tested |

  "Pieces on the same line of 'needs' can run together" (`building:67`) also clashes with one agent per crate (`building:55`). Phase 1 has three crates (`crates:113`), and by their descriptions 1.8, 1.9 and 1.11 to 1.17 all belong to `lotaki-core`.

  Fix: add needs for every piece, and move 12.2 before 12.1.

---

---

## Minor findings

- **F32.** `languages:11` "fastest at starting up and at working on collections": the second half didn't reproduce in the helper's three runs. DTL came last of three engines each time, on a busy laptop.
- **F33.** `languages:9` lists `join` as a pipeline step. The steps are `lookup`, `asofJoin` and `crossJoin`. The library reads JSON only, and YAML is the host's job.
- **F34.** `plugins:114` says node IDs use the tenant, but `plugins:38` shows no tenant argument. If the plugin used the internal number, a branch would give the same node a different ID.
- **F35.** `db.tenant("acme")` can fail in `core:37` and can't in `dx:33`. What a mistyped name does isn't said.
- **F36.** The log record in `design:35` has no time, though history is read "at any LSN or time" (`design:71`).
- **F37.** `soon` survives a program crash only if each batch asks fjall for `PersistMode::Buffer`. With no setting, data can sit in a buffer inside the process (`batch/mod.rs:124`, `journal/writer.rs:210`).

---

## The three that would cost most after the format is frozen

1. **What a log position is (F2, F12, F14).** A bare per-lane number is reused after a crash or restore, and can't describe a moved or split tenant. It is in every row, log key, `past` key, branch record, client token and index checkpoint. Add an incarnation, and reserve room for a shard, in phase 1.
2. **What a log record contains and how it is ordered (F13, F16, F5, F39, F41).** Replicas, moves, backups, undo and erasure all depend on it. It has no write key, no erase record, no removable actor and no lane order. Sensor batches only point at their data, and document edits log the whole row twice. Rebuild a second store from the log alone in phase 1. If the two match, the format is ready.
3. **What a row key can be, and when a stored value was born (F39, F8, F3).** Keys are text or UUID only, so sensor data can't be stored in its own order. Index, link, unique and plugin values carry no LSN, a packed block can't hold several, there's no defined tombstone, and nothing lists changes once the log is trimmed. Branches and history can't be right for plugin indexes or packed data without it, and adding it later rewrites every index and every block.

The storage pages in piece 0.5 are the right place to settle 2 and 3, and piece 0.8 already waits for them. Each page should show the key, the log record, a branch read, an undo and an erasure for its kind of data.

For the building plan, fix F50 before the first agent starts, because every later piece relies on it.

F1 is the one to act on first. It doesn't touch the format, but it breaks the plan's top rule today and could change the choice of storage engine.

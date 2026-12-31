# Building Lotaki with agents

Status: draft 14, 30 December 2026. Phase 1 has begun. You decided on 30 December that piece 1.1 starts now, although the reviews of storage and of the first briefs still found something. What's open there is the design for erasing people. It's worked out in piece 0.12 beside pieces 1.2 to 1.9 and has to be clean before 1.12. The answers in the brief of 1.1 that nobody independent has checked are attacked in that piece's own review. The rest of phase 0 is finished beside phase 1. Piece 1.1 can begin with the version of `rules` that's there then (running `RULES_BASE` checks in a fresh clone until `rules` has `outside`). It only counts as finished once the reviewed one passes on it. The four storage speed marks from 0.4 that the busy laptop couldn't settle run on the calm Linux machine in 1.6, and the benchmark goals from 0.9 are needed by 1.26 after the five medium findings of round 2 of the `bench/fabriq` review are closed. No engine code exists yet. **Which pieces may start today: 0.12 and 1.1.** It has been through six rounds of independent review, apart from parts that were added afterwards. Phase 11 and the clients (5.23 to 5.26) had reviews of their own. Tables that merge (10.16 to 10.18) were reviewed three times. The last round's nine findings and the losing-edit check are answered, and nobody independent has checked the answers. Permissions, the access log, and login and graph plugins (1.28, 3.16 to 3.23, 4.15, 5.27 to 5.29, 6.14, 6.15) were reviewed three times as well. The last 15 findings, time windows and distinct quotas are answered, and nobody independent has checked those answers either. Both reviews have reached the limit of three rounds, and each phase's contract piece checks its unchecked answers before code is built on them.

One person directs and reviews, and AI agents write the code. Agents can produce far more than you can read, so this plan is built around your attention. It has to go to the few places where a mistake is expensive, and everything else has to be proven by tests that the author didn't write and can't touch.

## Who does what

| Role | Does | Can't |
|---|---|---|
| You | Decide, approve every change to a promise or a test, read the critical code, accept each phase | |
| Planner | Writes each piece's brief | Change what the documents promise without you |
| Test writer | Turns the brief into tests before any code exists | See the builder's code |
| Builder | Writes the code until the tests pass | Change tests, CI, build settings or dependencies |
| Breaker | A fresh agent in its own session that tries to prove the work wrong | Fix anything |

The breaker works from [cases.md](cases.md) and the design as well as the brief. If the brief is wrong, somebody has to notice, and the others were all told the same wrong thing. Use a different model for the breaker where you can, because agents built on the same one tend to misread a sentence the same way.

## The life of a piece

1. The planner writes a one-page brief. You approve it if it changes or adds a promise.
2. The test writer writes the tests, plus an empty version of the code that compiles and returns plain default values. The tests have to fail against that. Failing because nothing compiles, or because the empty version crashes, doesn't count, since a test that checks nothing would do the same.
3. The builder works on its own branch until they pass.
4. The code is damaged on purpose in many small ways, by a tool, for every piece. If the tests don't notice, they aren't finished.
5. The breaker attacks it. It decides which of its findings are real, and you see any that somebody wants to reject. Fixes each get a test, and it goes round until nothing real is left. Three rounds on the same problem and it comes to you.
6. You get one page. The breaker writes its own half, word for word.
7. You approve, and only then does it go in. The branch is rebased onto main first and all tests run again there, since two good pieces can be wrong together. There are no merge commits. `Approve:` lines are written only after you've agreed, so until then the checks refuse a branch that touches a guarded file, and name it.

Nothing is pushed or published without you. A piece that stores data also has to pass the kill, power cut and damaged file tests before it's merged. The rig for them is piece 1.4, so everything from 1.6 on can use it, and pieces 1.2 and 1.3 are run through it as soon as it exists. Pieces that store nothing, such as the languages, don't wait for it.

A piece is small enough to read in one sitting. If it goes over about 800 lines without counting tests, or touches a second crate, it gets split. `lotaki-test` holds only code for tests and doesn't count as a second one.

## Proof before speed

You set this rule on 29 December 2026: core engine work is proven by benchmarks and never guessed. It covers every change made for speed, memory, disk use or start-up time, and every choice between two designs in the core.

1. The brief names the workload, the number it should move and by how much, before any code is written.
2. The version without the change and the version with it run on the same machine and the same data, taking turns, at least five times. We report the middle result and the spread, at the 50th and 99th percentile. A difference smaller than the spread counts as none.
3. A profile or a count shows why it got faster. If nobody can say why, it isn't finished.
4. The cost elsewhere is measured too: writes, reads, memory, disk and opening the database.
5. It passes every correctness and damage test first. A fast version that fails one has no result.
6. No proven gain means it isn't merged, and the simpler version stays. Failed attempts are written down with their numbers, so nobody tries the same thing twice.
7. Until something is measured, the documents call it a goal or an assumption.

The numbers are saved with the code. CI compares every core change with them on one fixed machine and refuses one that's clearly slower, unless you accept it by name. The rig is piece 1.5, so everything after it can use it.

## What CI enforces

These are rules an agent could forget or talk itself out of, so a machine checks them.

- Tests live only in files of their own: `tests/` folders, or `tests.rs` beside the code. Each is guarded as a whole. In an ordinary source file, a line around a test could switch it off unseen.
- The tests that run are the test writer's own commit, and every one of them has a result in the run.
- A builder's change that touches tests, CI, build files or the dependency list is refused.
- Every changed or removed test file needs your approval, by name. It stands in the message of the very commit that changes the file, is added once you've agreed, and covers nothing later. New tests go into new files where they can.
- The review level comes from the files touched. A light piece that edits a file on the critical list becomes level A by itself.
- Every row in [cases.md](cases.md) and [fabriq-match.md](fabriq-match.md) names a piece, that piece exists, and a finished piece has a passing test for each of its rows. The language repository publishes a list of its passing tests with each version, and Lotaki's CI reads that from piece 2.35 on.
- Promises in the other documents carry a mark with a piece number, and CI checks those the same way, from piece 1.29 on.
- A core change that claims to be faster or smaller has its before and after results attached, and one that's clearly slower is refused unless you accept it by name.
- A new dependency needs your approval, and its licence is checked.
- All code is covered by tests at 100%, and the linter finds nothing. See the next section.

From phase 5 on there are four clients: Rust, TypeScript, Python and Go. Piece 5.23 is one set of tests they all run against a real server. A piece that adds something people can call also adds its cases there, and CI fails if a client whose piece is finished should have it and doesn't pass. From preview 0.3 on, the clients of the last preview are run against the new server too. [dx.md](dx.md) lists which client has what.

## Coverage and lints

**All code has 100% test coverage.** That holds for every language and every folder: the engine, the languages, the clients, Studio, the site, the benchmarks and the tools.

- `check.sh` measures it and stops below 100%, and also if the measuring tool is missing.
- In Rust that's lines, functions and regions, a region being a piece of code between two branches. Branches count as well as soon as the compiler that can measure them is approved. Until then the last line of the output says that they weren't measured.
- No file is left out, no line is marked to be skipped, and a test that checks nothing doesn't count. Damage on purpose finds those.
- Code that's only built on another system isn't in the number at all. It's measured on that system before its piece is finished.
- If a line can't be tested, the piece says which one and why. It stays in the count, so the check stays red until you've decided.

**The linter runs with every check, and a warning is an error.** In Rust that's clippy with one list for all crates, in the `Cargo.toml` at the top. [Brief 1.1](briefs/1.1.md#lints) has the list. An exception stands in the code, at the smallest place it fits, with its reason. The engine's library code has a second, stricter list that allows no exceptions for the things that could end a program.

The other languages get the same two rules with their own tools, for formatting, types, lints and coverage. The first piece in each language picks them, and you approve them, since they're dependencies.

## What a brief says

- The goal in two sentences, and the document section it comes from.
- What it can use, and the exact functions it has to provide.
- The rows of `cases.md` it covers.
- What's out of scope.
- For core work, the benchmark it has to move, or the ones it mustn't slow down.
- How we know it's done, as commands to run.

An agent shouldn't have to guess. If a brief needs a decision nobody has made, that's a question for you before the piece starts.

## How closely you look

| Level | Which pieces | What you do |
|---|---|---|
| A. Critical | Anything that can lose data, show it to the wrong person, fix a format, or that other checks rely on | Read the code, and approve the design first |
| B. Contract | Anything people outside will call | Read the interface and try the examples. Skim the code |
| C. Contained | Everything behind an approved contract with strong tests | Read the one-page summary |

Where a large piece has a small dangerous part, the plan splits that part out as its own level A piece. Permissions for the admin API are one, for example, and the pages that use them are another. For prototypes you read the results, since the code gets thrown away.

A level never drops to save time. At most three finished pieces may wait in your review queue at once; when three are waiting, no new builder starts until you clear them. When phases 3 to 11 split to the 800-line limit, pure adapters, standard-library functions, CLI commands and Studio wiring behind an already-approved Level-A contract stay Level C (still with 100% coverage, `cargo-mutants` and the breaker), so Level A stays reserved for contracts, formats and `critical` files.

Each phase starts with its contracts, so you spend your time early, when changing your mind is cheap.

## Working in parallel

"Needs" says what has to be finished first. Two pieces can run together when neither needs the other and they're in different crates. Two agents never work in the same crate at the same moment.

Most of phase 1 is in one crate, so it runs mostly one piece at a time. That suits it, because it's nearly all level A.

The language crates need nothing from phase 1. They have a repository and CI rules of their own from piece 0.11, and they store no data, so the power cut tests don't hold them up. Pieces 2.1, 2.2 and 2.4 to 2.17 can be built beside phase 1 if you have room to review both. Phase 1 comes first when you don't.

After phase 7 there are three tracks: phases 8 and 9, phase 10, and phase 11 up to piece 11.15. They still share you, so running them together only helps if you have room.

Every phase ends with an attack piece. A breaker goes for the whole phase and everything before it. From phase 8 on, that includes the full set of branch, undo and erasure tests on the new kinds of data.

## The pieces

Phases 0 to 2 are ready to brief. Later ones are an outline, and each gets split again when it starts, using what we learned.

### Phase 0: agree the design

These include small throwaway programs, so even this phase waits for your go-ahead to write code. None of that code is kept.

| Piece | Needs | Level |
|---|---|---|
| 0.1 Fix what the design review found | | A |
| 0.2 Prototype: typed queries in Rust, build times, error messages, and fields that can be hidden or erased. Run, not reviewed yet | 0.1 | B |
| 0.3 Prototype: thousands of branches, with an LSN on every entry. Run, not reviewed yet | 0.1 | A |
| 0.4 Prototype: fjall, redb and a log of our own with damaged files and keys, failed flush, power cut and data bigger than memory. Run, not reviewed yet | 0.1 | A |
| 0.5 Storage pages: `home`, keys, imports, branches, sealed and erased values, what an agent saw, agent runs, the five later kinds of data, tables that merge with the identities and answers, roles and shares with what rests on what, what's left to decide after a restore, a copy of them next to the backups, a year of history for what decides access, walls, quotas, temporary limits, approvals that wait, and the access log. A test of the key files with 3 million keys: opening, starting 100 runs at once, changing the root key | 0.3 | A |
| 0.6 Try the audit, geometry, `kg`, agent runtime, login, unusual behaviour and graph rule plugins on paper, access rules and roles included. Settle what the one gate for reads and writes takes and gives back | 0.1 | A |
| 0.7 Specify DQL's additions, DTL's open rules and the words for permissions with their third answer, unknown, and bring `SPEC.md` up to date with the Go code | 0.1 | A |
| 0.8 File format, version 0 | 0.3, 0.4, 0.5, 0.6 | A |
| 0.9 Measure fabriq after closing the five medium findings of round 2 of the `bench/fabriq` review, and fix the benchmark goals | 0.1 | B |
| 0.10 Someone else tries the API examples | 0.2, 0.7 | B |
| 0.11 Repository for the languages, with the CI rules above and `outside` folders for uncommitted sibling work | 0.7 | A |
| 0.12 Design for erasing people and tenants, with a model that also covers moves, tenants that are deleted, restores (twice as well), renamed people, write rules and a crash at any point, and a deep review of its own | 0.5, 0.8 | A |

### Phase 1: storage core

| Piece | Needs | Level |
|---|---|---|
| 1.1 Project setup and the same CI rules | 0.8, 0.11 | A |
| 1.2 Storage trait (`Expect::Any`, `Absent`, `At` so derived trees write without cold reads) and in-memory version | 1.1 | A |
| 1.3 The log: its files, the chain, the list of files, `reached` and what it costs, what it finds and refuses at open, and an opening that's given a `Reader` for the records. The store writes no transaction by itself: "Lane opened" is the caller's first one. Making a lane, and recovery rules 23 to 27, of which the prototype only has the last | 0.4, 1.2 | A |
| 1.4 Test rig: kill, power cut and damaged files, run on every later piece that stores data. The Linux machine for power cuts is chosen before it starts | 1.3 | A |
| 1.5 Benchmark rig: before and after on the same workload, spread, saved results, limits that CI checks | 1.3 | A |
| 1.6 Tables in `lsm-tree` beside the log: checkpoints, our own checks of its files, our small change to `lsm-tree` for a failed flush with every damage and power cut test run again on it, reads that hold their files and what that costs without any reads, one memory budget for all tables and lanes, and the four speed marks from 0.4 (one writer, 64 writers, 200 rows, and no write over 1 second with data three times memory) measured on the calm Linux machine | 0.4, 1.4, 1.5, 1.9 | A |
| 1.7 Key encoding | 1.1 | A |
| 1.8 Row encoding and column types | 1.1 | A |
| 1.9 Simple model that keeps every version, and random test driver | 1.2 | A |
| 1.10 Schema, tenants and timelines, which is what `home` holds | 1.2, 1.7, 1.8 | A |
| 1.11 Commit thread with rows, log and positions, and how many changes came before one | 1.3, 1.5, 1.6, 1.9, 1.10 | A |
| 1.12 The key store, order between it, `home` and the lanes, changes in `home` that wait until every lane has confirmed, the shared clock and clock jumps, tested with two lanes | 0.12, 1.11 | A |
| 1.13 The `soon` setting, and positions across a crash | 1.11, 1.12 | A |
| 1.14 Index trait, secondary and unique indexes | 1.11 | A |
| 1.15 Links, end-of-transaction checks, small cascades | 1.14, 1.28 | A |
| 1.16 Conflict checks, ranges compared by count and hash, retries, long transactions, a line for edits that combine on one busy row, with several busy rows, slow callers, refusals at the front and turns by person | 1.14 | A |
| 1.28 One blocking gate that every read and write passes, with the whole interface from 0.6 and a simple version behind it: who's asking, a filter, a mask for columns, the reason, until when the answer holds (compared with the time of the commit), `"given up"` on drop, and waiting for a log. CI refuses code that reads rows any other way, apart from a short list | 1.14 | A |
| 1.17 Combining writes on indexed columns, caller-thread pre-reads for `overwrite` and `delete_anyway`, bounds, write keys and clocks | 1.16, 1.28 | A |
| 1.18 Old versions for branches and history beside those for running reads (`F2` and `past` measured together on the calm Linux machine with data three times memory, a year of history and 1,000 branches beside 64 writers), and reading at an older moment, seeking past long chains of versions on one key in a range scan, measured with 100 and 1,000 versions per row | 1.14, 1.28 | A |
| 1.19 Hook list, with full reads and a thousand changes at once | 1.12, 1.16, 1.28 | A |
| 1.20 Change feed, lane order, log trimming and size limit | 1.11, 1.28 | A |
| 1.21 Second store built from the log | 1.15, 1.17, 1.18, 1.20 | A |
| 1.22 Limits: row size, time, snapshot age | 1.11 | A |
| 1.23 One program per folder, network drives, noticing a copied or restored database | 1.11 | A |
| 1.24 Full disk, the space held back for it, and opening and reading without any | 1.11 | A |
| 1.25 The full set of kill, power cut and damaged file tests on all of it | 1.12, 1.13, 1.19, 1.21, 1.22, 1.23, 1.24, 1.28 | A |
| 1.26 Task board workload, first fabriq comparison | 0.9, 1.25 | B |
| 1.29 Marks for the promises in the documents, and the check in `rules` that a finished piece has a passing test for each of its own | 0.11, 1.1 | A |
| 1.27 Attack on the phase | 1.26, 1.29 | A |

### Phase 2: languages and queries

The first half is DTL and DQL in Rust, as crates of their own that work without Lotaki. The second half is Lotaki's side.

| Piece | Needs | Level |
|---|---|---|
| 2.1 Export the Go test cases for DQL and DTL to plain files, once Go refuses leftover text | 0.11 | A |
| 2.2 The query plan and its types, in `xraph-dql` | 0.11 | B |
| 2.3 Schema definitions, `#[derive(Table)]`, `#[sealed]`, `app!`, decimals, days and moments, and extracting the schema file directly without compiling `dql!` calls first | 1.27 | B |
| 2.4 `xraph-dtl`: reading the language, all of [spec/dtl.md](spec/dtl.md) | 2.1 | A |
| 2.5 `xraph-dtl`: type checking against any list of columns | 2.4 | A |
| 2.6 `xraph-dtl`: compiled form and running it, with limits | 2.5 | A |
| 2.7 `xraph-dtl`: all 224 functions and their 40 other names, in five parts | 2.6 | C |
| 2.8 `xraph-dql`: JSON and YAML documents, classic and pipe, as in [spec/dql.md](spec/dql.md) | 2.1, 2.2 | B |
| 2.9 `xraph-dql`: the complete text form, converting both ways | 2.8 | B |
| 2.10 `xraph-dql-run`: the data source trait, typed parameters with defaults, and refusing a query with no tenant | 2.6, 2.8 | A |
| 2.11 `xraph-dql-run`: running a plan over any data source, streaming | 2.10 | C |
| 2.12 `xraph-dql-run`: the rest of the 40 steps, and a host's own steps, in five parts | 2.11 | C |
| 2.13 `xraph-dql-run`: sheets, with formulas in dependency order | 2.11 | C |
| 2.14 Steps that call out: functions, apps, algorithms, and who may use them | 2.11 | A |
| 2.15 Completion, hover, errors and signatures, both language servers, highlighting | 2.7, 2.9 | C |
| 2.16 `xraph-dql-sql`: plans to SQL for Postgres and SQLite, never joining steps in a way that changes the rows. A program that reads saved queries with both parsers, runs them in Go and Rust, and shows every difference in meaning and in rows | 2.11 | A |
| 2.17 Same answers as the Go versions, on the exported cases and on random queries | 2.7, 2.9, 2.12, 2.13, 2.14 | A |
| 2.18 Lotaki's planner: filters and choice of index | 2.2, 2.3, 2.6 | A |
| 2.19 Sorting, paging and pinned reads | 2.18 | C |
| 2.20 Joins, related rows, groups and totals over Lotaki's data | 2.11, 2.18 | C |
| 2.21 Budgets, moving to disk, cancelling | 2.20 | C |
| 2.22 Schema differences, renames and migrations, with the old and new access rules both counting in between, also for a limit on a column that isn't filled in yet | 2.3 | A |
| 2.23 Checks on rows, computed columns, saved functions, expression and array indexes | 2.6, 2.22 | A |
| 2.24 Tables and fields added by a tenant while running | 2.22 | A |
| 2.25 Shared tables: who may write them, conflicts with them, deleting from them | 2.22 | A |
| 2.26 Counters without gaps, rows that expire | 2.23 | A |
| 2.27 Writing with DQL, including cross-table `walk ... from`, vector-only `near` and write parameters | 2.9, 2.18, 2.23 | A |
| 2.28 `import` in stages: hidden until revealed, clashes, what its hooks read, folding with deletes, unique values and links, cleaning up | 2.23 | A |
| 2.29 An import that replaces a whole source and removes what's gone | 2.28 | A |
| 2.30 Typed Rust builder, paging, named errors and `dql!`, refreshing the schema file in a single-crate app after a column rename. The 30 mistakes that looked right in the two API trials are tests, and so are the messages for a filter after a limit and `ne` on an optional column | 0.10, 2.3, 2.9 | B |
| 2.31 Async API, awaiting `wait` access-log flushes and quota batches without blocking Tokio worker threads | 2.30 | B |
| 2.32 Error messages with no values from the data, and keeping values out of logs | 2.9, 2.18 | B |
| 2.33 The same question through DQL text, documents and the Rust builder, compared | 2.19, 2.20, 2.27, 2.30 | B |
| 2.34 Random queries compared with SQLite | 2.16, 2.19, 2.20, 2.33 | A |
| 2.35 Shell, `lotaki::test()`, every example in `dx.md` compiled in CI, preview 0.1, page for new users, small fabriq comparison | 2.15, 2.16, 2.17, 2.19, 2.21, 2.24, 2.25, 2.26, 2.27, 2.28, 2.29, 2.31, 2.32, 2.33, 2.34 | B |
| 2.36 Attack on the phase | 2.35 | A |

### Phase 3: plugins, search, access rules

| Piece | Needs | Level |
|---|---|---|
| 3.1 Prototype: search with recent changes merged in, a thousand tenants writing | 2.36 | B |
| 3.2 Plugin contract and test kit, a plugin's own block in the schema | 2.36 | B |
| 3.3 Host: dependencies, order, migrations, missing plugins, refusing writes a plugin, hook or worker didn't declare, and reads if it says what it reads | 3.2 | A |
| 3.4 Access rules on every read and write: `allow` and `require`, yes, no and unknown, for a row or single columns however they're set, who's asking, several identities at once, old and new row, writes made for others, history, hidden columns, tables without a rule | 3.3 | A |
| 3.5 Schema checks: which columns can hold outside text, computed columns and hooks included, and what can be copied where more people read it | 3.4 | A |
| 3.6 Test that tries every way to read or overwrite a hidden row or column, values made from it included, and every way to get more access than you were given, extended in each later phase | 3.4, 3.5, 3.18, 3.19 | A |
| 3.7 Which values and hints an error may show | 3.4 | A |
| 3.8 Indexes fed from the log: positions, rebuild, check, waiting imports | 3.1, 3.3 | A |
| 3.9 Text search, with each column's words kept apart | 3.8 | C |
| 3.10 Merging recent changes, ranking, what a search depended on, hidden columns left out | 3.4, 3.9 | A |
| 3.11 Languages, highlights, fuzzy and part-word matching, counts | 3.9 | C |
| 3.12 The `match` step in DQL and Rust | 3.10 | C |
| 3.13 Audit plugin, as an outsider would write it | 3.3 | C |
| 3.16 Roles: in the schema, for the whole installation and made by customers, scopes, teams, end times, two that don't go together, who may give what and what rests on it, ordinary edits that open something, a first and a last administrator, rescue actions, emergency access, and the part of the log that's always on | 3.4 | A |
| 3.17 Sharing a row, access passed along links, teams in teams, loops and long chains. Looking up against a kept list, measured before one is chosen | 3.16 | A |
| 3.18 `can`, `why`, `who_can`, `what_can` and `try`, for today and for an earlier day | 3.17 | A |
| 3.19 Access log: what's recorded for each kind of read, the questions themselves if you decide so, `soon` and `wait`, minimums, a share for each tenant, a full log, who may read what in it, chains, expiry, erasing. Measured on and off, and extended in each later phase | 3.17 | A |
| 3.23 Temporary limits: what they may touch, how they end and add up, who may lift them, and a limit for each plugin | 3.16, 3.19 | A |
| 3.21 Owners, levels and labels, purpose and consent, showing a part of a value, totals only | 3.17 | A |
| 3.22 Rules that remember: walls and distinct-row quotas with keyed fingerprints in `used` and `via` links, with two requests at once, a crash and a clock in doubt | 3.17 | A |
| 3.20 Random roles, shares, conditions, levels, walls and questions compared with a simple version that checks each row alone, with permissions changing in the middle. A search for any order of steps by which two people gain something. The cost against full access | 3.6, 3.21, 3.22, 3.23 | A |
| 3.14 Page for new users, small fabriq comparison | 3.11, 3.12 | C |
| 3.15 Attack on the phase | 3.7, 3.11, 3.12, 3.13, 3.14, 3.20 | A |

### Phase 4: live data and jobs

| Piece | Needs | Level |
|---|---|---|
| 4.1 Prototype: re-running live queries on a busy table | 3.15 | B |
| 4.2 Contracts for live queries, jobs and actions | 3.15 | B |
| 4.3 Simple live queries, updated from each change | 4.2 | A |
| 4.4 Other live queries, run again when touched | 4.1, 4.2 | A |
| 4.5 Resuming, sealed tokens, changes of access, roles that end at a set time | 4.3, 4.4 | A |
| 4.6 Who may share a copy of a result | 4.5 | A |
| 4.7 Slow clients, combining changes, spacing of runs | 4.6 | C |
| 4.8 Jobs: saved positions, retries, failed list, schedules, identity, declared writes, single alarms, work that spans tenants | 4.2 | A |
| 4.9 Reactors and workflows, with declared writes, and starting only once a row has been quiet for a while | 4.8 | A |
| 4.10 Actions, and what each may write | 4.2 | B |
| 4.15 Approval by several people, time windows with `by` and `where`, asking for access, and standing in for somebody. All three join the comparison from 3.20 | 3.20, 4.10 | A |
| 4.11 Preview of any write, showing only what the caller may see | 4.10 | A |
| 4.12 Large cascades, and old events in an old shape | 4.8 | A |
| 4.13 Preview 0.1.5, page for new users, small fabriq comparison | 4.7, 4.9, 4.11, 4.15 | C |
| 4.14 Attack on the phase | 4.7, 4.9, 4.11, 4.12, 4.13, 4.15 | A |

### Phase 5: server and clients

| Piece | Needs | Level |
|---|---|---|
| 5.1 Contracts for `servekit` and the network messages | 4.14 | B |
| 5.2 `servekit` start, stop, settings, health, metrics | 5.1 | C |
| 5.3 `servekit` jobs and command line | 5.2 | C |
| 5.4 Certificates, login, taking keys away | 5.2 | A |
| 5.5 HTTP and gRPC | 5.2 | C |
| 5.6 Which tenant and person a request belongs to, facts about the request such as its network, logins cut down to one task, keys that can be weakened by whoever holds them, a surer login for some rules, people who work in several tenants. Weaker keys and surer logins join the comparison from 3.20 | 5.4, 5.5 | A |
| 5.7 Lotaki server and Rust client: resending, your own writes, cancelling, the server's clock | 5.6 | A |
| 5.8 Fair shares, limits, one memory number, idle tenants, a lower share for agents | 5.7 | A |
| 5.9 Lanes, and moving a tenant with its commit records, timelines, waiting imports and access log | 5.8 | A |
| 5.40 Schema and rule changes across several lanes: confirming each step in `home`, a lane that's stopped, filling in a new column across lanes before a limit on it counts, and a tenant move that meets an open change | 2.22, 5.9 | A |
| 5.10 Creating a tenant with its first administrator, suspending, exporting and deleting tenants with their access log | 5.7 | A |
| 5.11 Backup and restore of lanes and `home`, asking first whose administrators count, up to which moment permissions are known, permissions of both days with a list to decide, an operator choosing one day, a missing copy, moves and waiting imports in between, gaps, one tenant, bringing only its keys and erased IDs into another installation with companion key files, checking a backup | 5.9 | A |
| 5.12 Operator handle, and moving things between tenants | 5.9 | A |
| 5.23 One set of tests that every client runs against a real server: sending again, reading your own writes, live queries, DQL as text, asking what you may do, dropped connections, cancelling, expired logins, hidden values, exact decimals, large numbers, dates, and recorded messages of an older and a newer version. The Rust client passes it first | 5.7 | A |
| 5.13 TypeScript types, query builder and client, live queries included | 5.23 | B |
| 5.24 Go types, query builder and client, live queries included | 5.23 | B |
| 5.25 Python types, query builder and client, live queries included, with and without `async` | 5.23 | B |
| 5.26 All four clients pass the shared tests, and the same questions through every query builder, DQL text and JSON give the same answers | 5.13, 5.24, 5.25, 5.38 | A |
| 5.30 Server functions (`action` and `procedure`) that run in your own program: the contract, and a prototype that gets thrown away. The contract says who may offer one, that the caller's access lasts for that one call, which columns it writes, transactional `action` (retries on conflict, safe to preview) beside outside-calling `procedure` (never retried as a whole, refused by preview), sending again, versions side by side, and nobody there to answer. The prototype measures what each trip over the network costs, with 1, 3 and 10 steps, on one machine and on two, against the same action in Rust. The goal is set before the measuring starts | 4.10, 5.23 | A |
| 5.38 The server's half of functions and procedures: a right of its own to offer one, for named functions and tenants, several copies and versions from logins with that right, what one writes as part of the schema, refusing `preview` on a `procedure`, passing calls on, choosing a version. Calling one from every client, which joins the shared tests from 5.23, and offering one in those for TypeScript and Python | 5.30 | A |
| 5.31 Server `action`s and `procedure`s in TypeScript, passing the shared cases | 5.13, 5.38 | A |
| 5.32 Server `action`s and `procedure`s in Python, with and without `async`, passing the shared cases | 5.25, 5.38 | A |
| 5.33 Tables written in TypeScript or Python, or in the schema file. The same tables give the same plan in all three | 5.13, 5.25 | B |
| 5.39 Answering this computer only: no other address, always a key, and no requests from a website that happens to be open in your browser, for the server and the agent tools alike. Pages from addresses you list are let in, and `dev` adds your own app's. Such a page gets a local `servekit-auth` session cookie for the person using it before `lotaki-auth` is installed, and never `dev`'s key | 5.7 | A |
| 5.34 `npx lotaki dev` and `pip install lotaki`, with one optional npm package or Python wheel per supported system (Linux and macOS on 64-bit ARM and x86, WSL2 included, kept under PyPI's 100 MB wheel limit, with a clear message naming WSL2 on native Windows), so nobody needs Rust or Docker. `dev` makes the types, loads your functions again when a file changes, serves the local dev sign-in session route, never gives the program that runs functions its own key, and makes a first tenant with you as its administrator | 5.3, 5.10, 5.31, 5.32, 5.33, 5.39 | B |
| 5.35 The first agent tools over MCP, and docs written for agents: reading the schema, asking, previewing a write or an `action` (refusing `preview` on a `procedure`), calling a function or procedure. For every rule and in the log they're an agent acting for you, with your access cut down by their login to reading. So the database itself refuses a write by any of these ways until you allow it, table by table and outside the project's files. A preview of a query or `action` is checked against what you may do and saves nothing, so it works before that | 4.11, 5.38, 5.39 | A |
| 5.36 Preview 0.2-local, with a page for new users in TypeScript and one in Python. It says that it isn't for data you can't lose, and that the browser page for looking at data comes with 0.2 | 5.15, 5.26, 5.34, 5.35 | C |
| 5.37 Starter kits: FastAPI, Pydantic AI and LangGraph for Python, Next.js and the Vercel AI SDK for TypeScript. CI builds and runs each one | 5.36 | C |
| 5.14 Offline cache and queue in TypeScript | 5.13 | A |
| 5.15 React hooks | 5.14 | B |
| 5.16 Accepting only the queries in your code, from every client | 5.26 | A |
| 5.17 Who may do what in the admin API, with the same roles as everything else, the data for pages about roles, shares and the access log, and permissions as a file | 5.6 | A |
| 5.27 Plugins that sign people in: proving who someone is, routes, facts that come with a login, limits on attempts, ending sessions, tables for the installation, invitations that wait, signing in as somebody else | 5.6, 5.10 | A |
| 5.28 `lotaki-auth`: accounts, passkeys, passwords, links by email, a second factor, other services, organisations, invitations, signing in as a customer, and an optional Studio half | 5.18, 5.27 | A |
| 5.29 `lotaki-watch`: noticing unusual behaviour from the access log, the four steps, only watching at first, tested on made-up staff with a busy day, a night shift and a stolen login, and an optional Studio half | 3.23, 4.8, 5.28 | A |
| 5.18 Admin API, Studio's connection to a real server, its screens for tables, queries, live data, schema, approvals, jobs, keys, backups and settings connected to it, and Studio plugins for tenants, roles, shares and the access log | 4.15, 5.10, 5.11, 5.13, 5.17 | C |
| 5.19 Settings, profiles, `dev` with types for TypeScript, Python and Go, `doctor`, `tune`, `config explain`, and `build --with`, which also builds Studio with Node on the build machine when a crate brings a Studio half | 5.3, 5.8, 5.18, 5.24, 5.34 | B |
| 5.20 Container with Studio's static files in it (Node to build, never to run), Helm chart, preview 0.2, page for new users, small fabriq comparison | 5.16, 5.19, 5.28, 5.29, 5.37 | C |
| 5.21 Outside review of tenants and login | 5.20 | A |
| 5.22 Attack on the phase | 5.12, 5.21, 5.29, 5.40 | A |

### Phase 6: vectors, graph and AI

| Piece | Needs | Level |
|---|---|---|
| 6.1 Compare vector libraries on the same data | 5.22 | B |
| 6.2 Vector search with any filter, always current, hidden columns respected | 6.1 | C |
| 6.3 Graph index and walks with budgets | 5.22 | C |
| 6.4 `near` and `walk` in DQL and in every client | 6.2, 6.3 | C |
| 6.14 Walk rules, worked-out relationships, column kinds and graph index kinds from plugins, with access checked first, links worked out from hidden ones left out, and never used for permissions | 6.4 | A |
| 6.15 Two graph plugins written from outside: cheapest route, and links that only count between two dates | 6.14 | C |
| 6.5 What may be sent to a model provider, and reading for a named provider | 5.22 | A |
| 6.6 Embeddings, switching models, stored model answers | 6.5 | C |
| 6.7 Recall, with its fixed question set, from every client | 6.4, 6.6 | B |
| 6.8 Agent identity, rights given for one run, no giving of access by any route, secrets for tools, limits, approval, list of what it saw, which columns an action read for it, and apart from those what Lotaki read for itself | 5.22 | A |
| 6.9 The rest of the agent tools over MCP, over the network too, with recall and an agent's own identity, `docs --for-agents` | 5.35, 6.7, 6.8 | B |
| 6.10 Reusing results | 6.8 | A |
| 6.11 Memory tables, content guard | 6.8 | C |
| 6.12 Page for new users, recall in the starter kits, small fabriq comparison | 5.37, 6.7, 6.9, 6.15 | C |
| 6.16 Admin routes and Studio screens for embeddings, vector indexes, graph walks and recall | 5.18, 6.4, 6.6, 6.7 | C |
| 6.13 Badly behaved agent, and attack on the phase | 6.9, 6.10, 6.11, 6.12, 6.16 | A |

### Phase 7: branches and history

| Piece | Needs | Level |
|---|---|---|
| 7.1 Contract for branches, history and undo | 6.13 | B |
| 7.2 Creating, reading and writing branches, access inside them, keeping what `track_reads` saw, saving a run's step with its changes in a branch, a full copy for a branch that's read a lot, measured before and after | 7.1 | A |
| 7.3 Search, vectors and live queries inside a branch | 7.2 | A |
| 7.4 Comparing, merging in stages, bringing a branch up to date in its own place, expiry, a limit on branches | 7.2 | A |
| 7.5 Reading the past, and `as of`: single rows and range scans over tables with many versions per row, counting skipped versions in the query budget, measured before any speed is promised | 7.2 | A |
| 7.6 Undoing an agent's run, leaving a plugin's own records alone | 7.1 | A |
| 7.7 Sealing columns, the root key, sealed and erased values, tenant numbers in key files and companion files across installations, `meta` key IDs, HMAC fingerprints with domain tags, sealed lines in the log with the IDs next to them, contents that need several people's keys, backing up keys before the log that needs them, keys made in batches, old keys kept after a restore and never given out again, the list of erased keys per tenant, `#[sealed]` columns that are nobody's sealed with the tenant's key, and temporary files | 7.1 | A |
| 7.8 Erasing a person, `erasing` in `home`, scrubbing a touched row everywhere first on concurrent writes and keeping LSNs in step 2, neighbours in `seen_range` and `relied`, writes under way, waiting imports, second stores and the access log included, exporting what's held, receipts, and erased values in every client. Rewriting the files that held their entries, also in a lane the tenant has left, and what that costs. A column that becomes personal later. The search for a marked word in everything that [What may be readable](storage-pages.md#what-may-be-readable) lists | 7.5, 7.6, 7.7 | A |
| 7.9 Backups without worked-out entries, restores after an erasure, the mark with its number that a tenant's entries have to be made again (rule 28), tenants opening one by one with those somebody waits for first, measured with 5,000 of them against a goal that's set before, and tenant deletion brought up to date | 7.8 | A |
| 7.10 Proposals, branches from every client, functions called in a branch, branch tools for agents, BranchBench | 5.38, 7.4 | A |
| 7.13 Admin routes and Studio's branches screen connected to the server, with differences, merges, undo plans, history and erasure receipts | 5.18, 7.4, 7.5, 7.6, 7.8 | C |
| 7.11 Preview 0.3, page for new users, small fabriq comparison | 7.3, 7.6, 7.9, 7.10, 7.13 | C |
| 7.12 Attack on the phase | 7.11 | A |

### Phase 8: fast totals

| Piece | Needs | Level |
|---|---|---|
| 8.1 Column blocks fed from the log | 7.12 | A |
| 8.2 Fast grouping and totals | 8.1 | C |
| 8.3 Totals kept up to date, and who may see them | 8.2 | A |
| 8.4 Named measures, unique counts, percentiles | 8.2 | C |
| 8.5 Branches, history, undo and erasure for column blocks | 8.1 | A |
| 8.6 Page for new users, small fabriq comparison | 8.4 | C |
| 8.8 Admin routes and Studio panels for column blocks and kept totals | 5.18, 8.3, 8.4 | C |
| 8.7 Attack on the phase | 8.3, 8.4, 8.5, 8.6, 8.8 | A |

### Phase 9: time series and locations

| Piece | Needs | Level |
|---|---|---|
| 9.1 Append-heavy tables, packed into blocks | 8.7 | A |
| 9.2 Late, repeated and corrected readings | 9.1 | A |
| 9.3 Thinning and deleting by age | 9.2 | A |
| 9.4 Grouping by time, gaps, time zones | 9.1 | C |
| 9.5 Locations: storing, checking and converting shapes | 8.7 | C |
| 9.6 Location index, searches, entering and leaving | 9.5 | C |
| 9.7 Branches, history, undo and erasure for both | 9.3, 9.6 | A |
| 9.8 Page for new users, small fabriq comparison | 9.4, 9.6 | C |
| 9.10 Admin routes and Studio panels and cells for time series and locations | 5.18, 9.3, 9.4, 9.6 | C |
| 9.9 Attack on the phase | 9.4, 9.7, 9.8, 9.10 | A |

### Phase 10: shared documents, tables that merge, and files

| Piece | Needs | Level |
|---|---|---|
| 10.1 Contract for documents and files | 7.12 | B |
| 10.2 Edits as rows, and merging with an existing library | 10.1 | A |
| 10.3 Syncing, and access that changes while offline | 10.2 | A |
| 10.4 Comment-only access | 10.3 | A |
| 10.5 Presence, undo for one person | 10.3 | C |
| 10.16 Tables that merge: values, counters, sets, lists, maps and text next to ordinary columns, in one transaction with other rows, with indexes, links, live queries and access rules. What an edit carries, which one is newest, ties, and items that are moved, changed and removed at once. Random edits from several devices and branches, with wrong clocks, equal times, late, twice and out of order, give the same result as a simple model. For formatted text, grove's four shared cases are used where nobody typed at the same place | 10.2 | A |
| 10.17 Edits that can't be accepted: rules that would be broken, later edits on top of them, deleted and remade rows, wrong clocks, restarted and restored phones, a server that lost an edit, two rows made offline, losing edits checked against their author's own access and link rules when they arrive, access that's gone. What each is told and gets back | 10.3, 10.16 | A |
| 10.18 Switching merging on and off in a running database, with old apps and offline edits still about, customers' own columns, fifty people on one row, and the cost against the same table without it: writes, reads and size | 10.17 | A |
| 10.6 Compaction, history, how long the memory for merging is kept, the order of lists and texts after it's gone, devices that were away for longer, copies that can't be mixed up, for documents and for merging columns | 10.2, 10.17 | A |
| 10.7 Uploads, storage, sealed files, links that expire, cleaning up | 10.1 | A |
| 10.8 Sharing and locks | 10.7 | A |
| 10.9 Folders, moving to trash and back, listing versions | 10.7 | C |
| 10.10 Holding back files until scanned, emptying trash, removing old versions | 10.9 | A |
| 10.11 Mounts and encrypted external sources | 10.8 | A |
| 10.12 Documents, merging tables and files from every client, with offline editing in TypeScript | 10.4, 10.5, 10.6, 10.9 | B |
| 10.13 Branches, history, undo, erasure and backup for documents, merging tables and files | 10.6, 10.8, 10.9, 10.10, 10.17 | A |
| 10.19 Admin routes and Studio screens for files, folders, shared documents and merging columns | 5.18, 10.5, 10.9, 10.12, 10.17 | C |
| 10.14 Page for new users, small fabriq comparison | 9.9, 10.11, 10.12, 10.13, 10.18, 10.19 | C |
| 10.15 Attack on the phase | 10.14 | A |

### Phase 11: agents that run inside Lotaki

[agents.md](agents.md) has the design. What it needs from the core is built in earlier phases, and that page lists where. Pieces 11.16 to 11.19 wait for phases 8 to 10.

| Piece | Needs | Level |
|---|---|---|
| 11.1 Contract for agents, runs, steps and the replaceable parts | 7.12 | B |
| 11.2 Runs and steps: saving, leases, waiting, crashes, and whose access a run has | 11.1 | A |
| 11.3 Inside tools, the check for changed rows, direct and propose | 11.2 | A |
| 11.4 Outside tools: keys, "this may have happened", secrets, who may use one, MCP servers, and functions in your own program, which write in the run's branch | 5.38, 11.3 | A |
| 11.5 Model calls: fallback, setting money aside, what each model may see | 11.2 | A |
| 11.6 Harnesses, context and shortening that come with it, skills | 11.3, 11.4, 11.5 | C |
| 11.7 Harness in a separate program | 11.6 | A |
| 11.8 Agents in the schema and made by customers, templates, versions, owners, stopping | 11.6 | A |
| 11.9 Starting from changes and schedules, eight in a row, floods, trimmed logs, each tenant's share of branches, after a restore | 11.8 | A |
| 11.10 Agents calling agents, shared budgets, sessions and who may write in one, the set of columns a run holds | 11.8 | A |
| 11.11 Text from outsiders, guards, approvals, for a harness program too | 11.7, 11.8 | A |
| 11.12 Sandbox for generated code, with a local container | 11.4 | A |
| 11.13 Who sees a run, keeping, sealing and erasing contents, undoing a family of runs | 11.10, 11.11 | A |
| 11.14 Testing: scripted model, trying a new version on old runs, question sets | 11.13 | A |
| 11.15 Studio's agent builder and runs screens connected to the engine, with a point for each part, commands, and starting and following runs from every client | 5.18, 11.9, 11.13 | C |
| 11.16 Time series, locations, merging tables, documents and files as tools, with the check for changed items | 9.9, 10.15, 11.3 | C |
| 11.17 Own threads, memory limit and shares, agents in a separate process, and the four goals measured | 11.7, 11.9, 11.16 | A |
| 11.18 Preview 0.4, page for new users, comparison with an agent outside and with Cortex | 11.12, 11.14, 11.15, 11.17 | C |
| 11.19 Attack on the phase, with the process killed at every point of a run | 11.18 | A |

### Phases 12 and 13: prove it and release

| Piece | Needs | Level |
|---|---|---|
| 12.1 Task board app, used daily | 11.19 | B |
| 12.2 Thin `kg` plugin in its own repository | 11.19 | B |
| 12.3 Full comparison with fabriq | 11.19 | A |
| 12.4 Everyday tasks tried by new developers and an agent | 11.19 | B |
| 12.5 Outside security review of the whole system | 11.19 | A |
| 13.1 Code that upgrades older files | 12.3, 12.5 | A |
| 13.2 Upgrade tests, and going back a version | 13.1 | A |
| 13.3 Freeze the file format and plugin interface | 12.1, 12.2, 13.2 | A |
| 13.4 Documentation, plugin guide, website | 12.4 | B |
| 13.5 Release | 13.3, 13.4 | A |

New developers, the security reviews and the month of daily use need real people. Agents can prepare them and can't replace them. Since you're on your own, plan for an outside security reviewer twice, in phase 5 and phase 12, and two or three developers willing to try it.

## What can go wrong

| Risk | What we do |
|---|---|
| Code that looks right and isn't | Tests written by someone else first, damage on purpose for every piece, a breaker |
| The brief itself is wrong | The breaker works from the design and the cases, and you approve changes to promises |
| Tests bent to fit the code | CI runs the test writer's own commit, and you approve every changed test |
| You become the queue | Fewer agents. Levels don't drop |
| You stop understanding your own database | You read every A piece. Each phase ends with you explaining how a write works without notes, and anything you can't explain gets rewritten more simply |
| The same agent mistake everywhere | Each mistake found twice becomes an automatic check or a line in the agents' instructions |
| Agents reading instructions hidden in web pages or packages | They work in separate folders with no keys, no release rights and only the network access a piece needs |
| Cost | Tracked for each piece. If one takes three attempts, its brief was wrong, so it goes back to the planner |

## How long it takes

We don't know, and a guess now would be made up. What we can do is measure. After pieces 1.1 to 1.12 we'll know how long a piece takes, how many rounds it needs and how much of your time it uses. That gives a first honest estimate for the rest, updated at the end of every phase.

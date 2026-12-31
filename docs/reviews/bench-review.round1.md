# Adversarial review of bench/fabriq, round 1

Level: Standard. Reviewed 30 December 2026: `/Users/xraph/Work/xraph/lotaki/bench/fabriq` (no git), against `docs/benchmarks.md` draft 4 and fabriq `d751673` (`v1.10.6-55`).

**Verdict: don't fix any goals with this yet.** 4 high, 9 medium, 10 low. The four high ones each change numbers that would become a goal, two of them in rows marked Must.

Everything ran on a copy. The tool's folder and the fabriq checkout are unchanged (`diff -r` clean, `git status` clean, same commit). For container runs I changed the name prefix to `bench-review-r1-` in my copy, used `-try -size small -memory 6144`, and removed those containers afterwards. The load on this machine was 75 to 320, so no speed below means anything. Part of the peak was mine: for about four minutes three copies of the tests ran at once, until I went down to one. If somebody else measured something between 12:53 and 12:58, it was disturbed.

How to run the tests: copy `bench-review-tests/<main|rows|measure|result>/review_test.go` into the tool's root, or into `internal/<name>/`, then `GOWORK=off go test -run Review -v . ./internal/...`. 13 tests fail today, one per claim they disprove. `TestReviewQuestions` only prints. `TestReviewSeen...`, `TestReviewMove...` and `TestReviewSpread...` repeat an expression from the code, so they have to follow the fix. The patches in `bench-review-tests/live/` are the wrong answers and failures I put in for the container runs.

## High

### H1. Every round reads the same keys as the warm-up (claims 2 and 3). Run

`getOp` (`rows/reads.go:63`) picks card `Mix(c.N) % cards`, and `c.N` starts at 0 in the warm-up, in every closed half and in every steady half. So a round reads the exact cards, in the exact order, that the warm-up just read. The comment there says "most aren't in a cache of recent rows at the full size". `TestReviewRoundsReadNewKeys` at the full size: a cache that keeps what it saw hits 20,000 of 20,000 reads, where new keys would hit about a tenth.

- `get/redis-cache`: rows live 10 minutes and a row takes 2, so once the warm-up is over, nearly every read is a hit. Flattered.
- `get/local-cache`: fabriq's default is 10,000 entries. A round with fewer reads hits every time. One with more goes through the least-recently-used list in the same order and hits almost never. Either way the number comes from the key order.
- `access/get-role`: Warden remembers answers for 5 minutes, so the check is answered from memory. Flattered.

This feeds "read one row by ID" (10 times, 2 times) and "roles only, at most 10% slower".

Way out: number calls through the whole row and not per round, or give each round its own offset. Then print the hit rate, or have two named rows, hot and cold.

### H2. `seen` updates no index after the warm-up (claim 2, a Must row). Run

"Update a row with 5 indexes, search and a vector" patches card `ownCard(0, 2N)` with values that depend only on `N` (`rows/writes.go:120-131`). `N` restarts, so each round writes the values that are already there. Only `title` is new, and Postgres has no index on it.

- `TestReviewSeenChangesTheIndexedColumns`, at the full size: 500 of 500 updates in round one change no indexed column.
- In real containers, second run of `seen`: 12 cards updated, **0** with a changed indexed column. All 27 updates of `bench_cards` in that run were heap-only (`n_tup_upd` 78 to 105, `n_tup_hot_upd` 49 to 76), which means Postgres touched none of the indexes.
- `move/1` has the same fault: 2,000 of 2,000 cards are "moved" to where they already are (`TestReviewMoveMoves`).

At the small size the cards wrap after 25, which hides it once a round has more calls than that. The vector is written again and does reach its index. fabriq is flattered, and the graph has no edge to change either.

Way out: a counter that never restarts, and a check after the round that the indexed columns really changed.

### H3. Wrong answers do become fast results (claims 3 and 4, a Must row). Run

The README says "One wrong or failed answer [...] and the row has no numbers at all". For these rows the timed answers aren't compared with the right ones:

| Row | What is checked while timing | What I put in, and it passed |
|---|---|---|
| `vector/tuned` | 10 things came back | 10 times the ID "nonsense" |
| `vector/as-shipped` | nothing | an empty answer |
| `board` | 200 cards, in order | always board 0 |
| `access/list-everything` | 50 cards | reversed order, always the same question |
| `hours` | 720 hours, and the first one's average | -1 for every hour after the first day |

All five gave a row with numbers and no `wrong`. The share of right cards for the vector rows is measured once, before the clock starts, so the file said "share of the right cards: 1" next to the nonsense. By reading only: `recall/*` checks that the card asked about is among the answers, and `write/*` and `move` check a version number (`write/*` counts its rows at the end).

Also, `vector/as-shipped` is reported under the name "at 95% accuracy", whatever its accuracy is.

Way out: compare each answer with what the formulas give. For vectors, count the right cards in every timed answer and refuse the row below 95%. Give `as-shipped` another row name.

### H4. The steady half drops waiting when the client had slept (claim 5). Run

`measure.go:150-158`: if a client is early it sleeps until the call is due, and then sets `late = 0`, however late it woke. The comment blames the timer. But fabriq runs in the same process, and the engines share its cores. When fabriq, its worker, the garbage collector or Postgres keeps them busy, calls start late, and that is fabriq's waiting. At 70% of the most it can do, with 64 clients, most calls come from a client that slept.

`TestReviewLatenessAgainstThePlan` has one core that's busy for 40 ms, four times. Measured from the planned start, the median was 20.2 ms and Steady said 0.027 ms. Four runs: 47.5 against 22.3, 20.2 against 0.027, 33.3 against 0.053, 47.2 against 10.2 ms.

A client that is still busy when its next call is due is counted correctly. That's the only case the tool's own test covers.

Way out: always measure from the planned start (`time.Since(at)`). If the timer's error matters, measure it on an idle program and print it next to the result.

## Medium

### M1. `report` prints runs that can't be results (claim 6). Run

Without `-try`, only the number of rounds is checked. `-size small` and `-length 1ms` are let through (`TestReviewRunsThatCannotBeResults`), and by reading `-where host` too, although `data.go` says the small numbers "aren't results". `report` never reads the head, so it prints them like any other and doesn't mention the size, the host, or a fabriq checkout with changes in it (`TestReviewReportHidesTheHead`).

Way out: refuse anything but the full size and the default lengths or longer without `-try`. Print the head's main facts above the table, and warn about a dirty checkout or one that isn't a release.

### M2. A stopped run looks complete (claim 6). Run

I sent an interrupt while the third of 8 rows was being measured. The tool stopped with code 1, and left a file with 2 rows. `report` printed both and ended with code 0, without a word about the other 6. With `try` set to false in that file they print as results. See also `TestReviewStoppedRun`. The rows that are there were finished, so their numbers aren't wrong, but nobody sees what's missing.

Way out: list the planned rows in the head, write a last line when the run ends, and let `report` name what's missing and end with an error.

### M3. Noise is averaged away, and the warm-up isn't watched (claim 6). Run

`others_cores` is an average over the whole round, with the untimed wait between the halves in it. For `move`, `live/delay` and the writes that wait can be longer than the timed part. `TestReviewNoiseWhileMeasuring`: others use 12 cores in every timed moment, a 3 second rest follows, and the round gets 1.4 cores and `noisy: false`. A short burst inside a half is hidden the same way.

Nobody looks at others during the warm-up either (`TestReviewNoiseInTheWarmUp`), and the warm-up sets the rate for all five steady halves. A disturbed warm-up gives a gentle load and good latencies.

Noisy rounds are marked in the report, but their numbers are still printed.

Way out: measure others over each half alone, keep the highest second as well as the average, and watch the warm-up. Leave the numbers out of a noisy row.

### M4. The quality of recall isn't measured, and the README doesn't say so (claim 1). Read

The goal is "5 times faster at the same quality or better", a Must. No quality number is recorded for `recall/*`. The only check is that the card itself comes back, and the question is that card's own title and its own vector, so the distance is zero. There's nothing to hold Lotaki's quality against.

Way out: define a right answer for recall from the formulas and record the share that was found, as for the vectors. Ask with a vector that's near the card and not equal to it.

### M5. A form that fails a correctness test keeps its speeds (claim 4). Run

Rule 9: "A system that fails a correctness test has no speed result." `report` prints `write/1` with all its numbers above `correct/kill NO RESULT: 3 writes are missing` (`TestReviewWrongSystemHasNoSpeed`). With `-only` the correctness tests may not have run at all, and that isn't said.

Way out: `report` looks at `correct/*` for each form first, and holds back or marks the speeds when one failed or is missing.

### M6. With `-keep`, the head can describe containers that don't exist (claim 2). Run

I loaded with `-memory 6144 -keep`, then ran with `-memory 4096 -cores 0-3`. The head said 4,096 MB, cores 0-3 and `shared_buffers=870MB`. Docker said 5,222 MB (5475663872 bytes), cores 0-7 and `shared_buffers=1305MB`. `Loaded` compares only the name of the size, and `container_settings` comes from the plan and not from Docker.

Way out: store the shape with the data and refuse a different one, or read the limits from `docker inspect`.

### M7. Trouble in the worker is lost in the write rows (claim 4). Run

`rest()` calls the row's own `Rest` first and asks `Trouble()` after it (`rows/rows.go`). In `write/*` and `correct/kill`, `Rest` is `dropBacklog`, which closes fabriq and opens a new one, so the errors go with the old one. I made a part of the worker fall over every 0.1 s: `move/1` gave no result, as it should, and `write/1` gave numbers and no `wrong`.

Way out: ask `Trouble()` before `Rest` as well.

### M8. p99.9 of a handful of calls (claim 5). Run

`report` prints p99 and p99.9 without the number of calls. `seen` has at most 500 calls in a round and `totals/postgres` a few, so p99.9 is just the slowest call. With five calls, all three of p99, p99.9 and the maximum are the same number (`TestReviewP999OfAHandful`). The README mentions this for the totals only.

Way out: print the calls, and leave out a percentile with fewer than about ten calls beyond it.

### M9. The tests don't notice most mistakes (claim 10). Run

36 deliberate mistakes, each against `go test ./...`: 12 caught, **24 survive**. The full list is in `bench-review-tests/mutations.txt`.

| Kind | Survives |
|---|---|
| Percentiles | the p99 field holds p90; the p99.9 field holds p99; closed and steady swapped |
| Checks | no check in `get`, `list` or the ClickHouse total; vector quality compared with nothing; lost rows after `write`; acknowledged writes missing after a kill; leaks between workspaces; wrong live views |
| Good or not | a round is never noisy; failures in the warm-up are ignored; worker trouble is ignored; a try-out is marked as a real run |
| Data | other vectors, coordinates, due dates, sensor readings and question numbers |
| Setup | the index for lists missing; one connection in the pool; Redis without its log; `Loaded` true for any size |

Caught: the percentile index, sorting, dropped lateness for a busy client, the middle of the rounds, p99 taken from p90 in the row, failed and unsent calls, `clean` taking every container, `synchronous_commit` and `fsync` off, another seed, and a run with one round.

The small runs behind the 100% wouldn't catch the missing checks either: they only show that right answers pass, and nothing in them gives a wrong one. The data tests pin card 7's text columns and one fact, though the README tells another program to rely on every value.

Way out: feed each row's check a wrong answer in a test, which needs the checks as functions of their own. Pin a SHA-256 of every file that `data` writes. Test `measure()` with a stand-in for Docker, which my tests show is possible.

## Low

- **L1. `write/spread/64` uses 64 tenants, not 100** (claim 1). Run: `TestReviewSpreadIsOverAHundredTenants`. The tenant is `Worker % 100`. The README and rule 11 say 100. Way out: choose it by `c.N`.
- **L2. A rate that fabriq can't keep up with gives numbers** (claim 4). Run: `TestReviewARateItCannotKeepUpWith` offers 200 a second, 91 were done, and nothing was unsent. A call only counts as unsent after three times the length plus five seconds. The README says such a row has no numbers. The waiting is counted, so it isn't a fast result. Way out: refuse the row when it does less than, say, 95% of the rate.
- **L3. `-rates` accepts names of no row, and zero, and then ignores them** (claim 7). Run: `TestReviewRunsThatCannotBeResults`. A typing mistake gives another load than the one meant for Lotaki. Way out: refuse both.
- **L4. `get/network` never leaves its container** (claim 2). Read: client and server talk over 127.0.0.1 inside the measuring container (`rows/reads.go:87`). The README doesn't say so, while it does for the live clients. Way out: a second container, or a line under "What isn't fair".
- **L5. Few different questions** (claim 3). Run: `TestReviewQuestions` counts 40 questions at the full size, 36 different lists, and only 8 different ones for `access/list-*`, because those depend on the kind alone. They repeat thousands of times, so everything they need stays in memory. None of the text questions has an empty answer. Way out: more questions, or say it in the README.
- **L6. The order of the reads isn't in the data files** (claim 7). Read: `questions.json` has no list of the cards that `get/*` reads, and the README doesn't have the formula. Lotaki can only copy it from the Go code. Way out: put the formula in the README.
- **L7. `clean` goes by name alone** (claim 8). Run: a container that I started by hand with the same start of the name, and without the tool's label, was removed. The README says that the name decides, so this is a narrow case. By reading: `clean` also removes a run that's still measuring, and two runs with `-where host` don't notice each other. Way out: filter by the label that every container already has, and ask before removing a `-client`.
- **L8. The four commands for splitting leave out `typing` in `full`** (claim 9). Run: 68 of 69 rows. The README gives them for `pg`, where all 70 come once and in the same order. Way out: a line for `full`.
- **L9. `start` and `idle/memory` include things that aren't said** (claim 2). Read: the time for `start` includes making Warden's tables and those of the example (`stack/load.go`), which a fabriq user without Warden doesn't have. `idle/memory` follows `-memory`, since Postgres keeps what it read in `shared_buffers`: at the small size 145 of its 170 MiB were that (run). Way out: leave Warden out of `start`, and say how `idle/memory` depends on the setting.
- **L10. Nothing has a time limit** (claim 4). Read: `typing` waits for every reader without one (`rows/others.go:215`), and fabriq publishes those edits without reporting a failure (`docsync.go`), so one lost message stops the whole run for good. It can't become a fast result. Way out: a limit for each call that counts as a failure.

## Claims

| # | Claim | Outcome |
|---|---|---|
| 1 | Every row is measured or listed as missing | Mostly holds. Each row of the tables has a case or a line in the README. Not said: recall quality (M4), 64 tenants (L1) |
| 2 | Each row does what it says, fabriq not handicapped | Fails: H2, M6, L4, L9. See below for what held |
| 3 | fabriq not flattered | Fails: H1, H2, H3, L5 |
| 4 | Every answer checked | Fails: H3, M5, M7. Errors and unsent calls do remove the numbers |
| 5 | Percentiles right, waiting counts | Percentiles right (nearest rank). Waiting fails: H4, M8 |
| 6 | Noise, crash or stop can't look good | Fails: M1, M2, M3. A failed row and a noisy average are marked |
| 7 | Same seed, same data and questions | Holds for the data. L3 and L6 for the load |
| 8 | Checkout and other containers untouched | Holds, except L7 |
| 9 | README commands work, splitting gives the same rows | Holds for `pg`. L8 for `full` |
| 10 | Tests catch mistakes | Fails: M9 |

What I tried to break and couldn't:

- **Data.** All 12 files are byte for byte the same from an arm64 build on the Mac and an amd64 build in an emulated container, vectors included.
- **Postgres settings.** I expected the default of 2 parallel workers to slow the totals. The image tunes itself: 4 for each query, 8 in all, `jit` off. The indexes of fabriq's own tables are there, and the vector index is rebuilt as the migration has it.
- **Build.** An ordinary optimised build, no race detector.
- **Failures.** A failed call, an unsent call, a failed warm-up and a failed check each leave the row without numbers.
- **The two findings in the README.** `recall/toolkit` in `pg` and `access/many-shares-warden` give no result, for the reasons it states.

## Coverage

`./cover.sh all` ended without a failure, with only the name prefix changed: **100.0% of statements, 2,146 of 2,146**, as the README says. It took about 40 minutes on this busy machine. Go doesn't count branches. M9 shows how little that number says here: a statement counts as covered when a small run passes through it with right answers.

## Not looked at

- Anything at the middle or full size, or on a quiet machine: query plans, memory limits, loading times, and whether 10 seconds of warm-up are enough for Elasticsearch.
- Whether another way to search vectors in Postgres would beat `vector/tuned` at the full size.
- Whether the five minutes that Warden remembers its answers is what a careful user would choose.
- `-where host` beyond the one run in `cover.sh`, and `cover.sh` with containers left from an earlier run.
- Whether fabriq itself is right where the tool says it is. I only looked at what the tool would notice.

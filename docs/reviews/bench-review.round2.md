# Review of bench/fabriq, round 2

Level: Standard. The version copied at 16:20 on 30 December 2026, which is still what's in the folder. fabriq at `d751673`.

**15 findings: 0 high, 5 medium, 10 low.** Of the four high ones of round 1, H1, H2 and H4 are fixed in the code itself, and H3 is but for `vector/tuned`. What's left is mostly in `report`, in the check of `vector/tuned`, and in what the tests don't notice.

Tests are in `bench-review-tests/round2/`. Copy each folder over the one with the same name in `internal/`, then for example:

    GOWORK=off go test -run Review2 -v ./internal/rows

All 14 fail on purpose, and each says what it found. `tests.txt` is the output of my run.

## Claims

| | Claim | Verdict |
|---|---|---|
| 1 | H1, repeated keys, hot and cold | **The hot and cold rows hold**, in the tests and in containers. The sentence about all other rows is false (13) |
| 2 | H2, `seen` and `move` change something every time | **Holds for the code**: `position` changes in every call, and in `seen` the person, due date and blocker too. But the check that should prove it for `move` can't fail (3) |
| 3 | H3, no wrong answer gets a number | **Disproved** for `vector/tuned` (1). `get`, the lists, text, graph and board hold |
| 4 | H4, waiting from the planned start | **Holds.** The timer's error is missing for p99.9 (8), and rows with few calls have very short steady halves (6) |
| 5 | M1 to M9, however files are combined | **Disproved** (2, 4, 9, 10, 11) |
| 6 | The low ones | The fixes hold where I looked. L4, L5 and L9 are stated plainly in the README. One new sentence is false (12) |
| 7 | `access/get-role` | **Holds. The author is right and I was wrong** |
| 8 | The tests notice all 36 | **Holds: 36 of 36**, and the 12 rewritten ones are the same mistakes. Of 32 new ones, **16 get through** (5) |
| 9 | Nothing new for or against fabriq | No new handicap or flattery found. The checks do cost throughput and, at high rates, latency, as the README says. Two sentences in the README don't match the code (3, 13) |
| 10 | My tests are unchanged but for three | **Holds.** Seen, Move and Spread call the real functions and still test what I meant |

## Medium

### 1. `vector/tuned` has a result with empty answers, wrong cards and the wrong order

Run: `TestReview2WrongVectorAnswersGetNumbers`, through the real `vectorWork` and `run`, with the 40 questions of the full size.

| Every answer comes from a search that | Share of the right cards | Result |
|---|---|---|
| gives the 10 cards farthest first | 100% | numbers |
| gives nothing at all for 2 of the 40 questions | 95.0% | numbers |
| puts a card of another site in every third answer | 96.5% | numbers |
| puts a card that doesn't exist in every third answer | 96.5% | numbers |

`goodEnough` wants every answer to be full, but only before the clock starts. The timed answers are held only to the average share, `share` ignores the order, and nobody looks at the site. The goal in `docs/benchmarks.md` is "always the full count". fabriq itself filters in SQL with `strict_order`, so I don't expect it to fail this way. But Lotaki will be measured with the same check, and an index that drops the filter now and then would pass.

Way out: in the timed check, every ID has to be a card of workspace 0 and of the site that was asked for, and the likeness has to go down (work it out from the vectors; they're in memory). For `tuned`, also require the share of full answers to be 1. The first two belong in `as-shipped` as well.

### 2. `report` judges several runs in one file by the last head

Run: `TestReview2TwoRunsInOneFile`. The first run is a try-out at the small size, on the host, with one round, and it was stopped. The second is a good one. After `cat a.jsonl b.jsonl > all.jsonl`, the try-out's rows are printed with their numbers, and nothing is missing.

`read` takes the last head and any `end`. Every line already has a `run`, but it isn't used. The row's own `try` isn't used either.

Way out: group the lines by `run`, or refuse a file with more than one head.

### 3. The check of `move` can't notice a card that stays where it is

Run twice:

- `TestReview2TheCheckOfMoveCannotFail`: the check says nothing about a card that was already there.
- In containers: I changed `place` so that every call gives the same lane and position (`live/move-to-one-place.diff`). `move/1` made 179 timed calls on 25 cards, so nearly all of them changed nothing. It got normal numbers and no error.

`move` stores `state{Position: from}` as the state before. That's the highest position when the row began, not where the card was. `movedPlace` then compares two numbers that `place` made itself. This is the mistake of H2 in round 1, and the guard against it doesn't work. The README says the tool looks into Postgres to see "that the indexed columns aren't what they were before". That's only true for `seen`.

Also, the comment says "another lane". By `TestReview2MoveChangesTheLane`, 12,591 of 22,000 moves at the full size leave the card in its lane. The position does change, so the index has work and the number is fair.

Way out: do what `seen` does, and read the states before the clock starts, then carry them along. For the lane, either take the one after the card's own or change the comment.

### 4. Running a row again doesn't make the results complete

Run: `TestReview2ANoisyRowThatWasRunAgain` and `TestReview2AStoppedRunThatWasFinishedLater`.

The README says "Run that row again" and "Give all the files to `report` together". Done like that, the old file still says INCOMPLETE and `report` still ends with an error, even though a good result for the row is in the other file. The only way to get a clean end is to leave out or edit the first file, and with it go the rows that were fine. Over a run of 3 to 4 hours, one noisy row is likely, so people will learn to ignore the error.

Way out: work out what's missing over all files of the same system and settings, and let a later good row replace a noisy or missing one. Say which file it came from.

### 5. The tests don't notice 16 of 32 new mistakes

Run: `mutate2.py`, only with the tests of the changed package (and of `main` for `result`), without containers. The list is in `mutations.txt`. I didn't run these against containers. But `cover.sh` wouldn't fail either, as far as I read it: a row without a result is only printed, and doesn't make `run` end with an error.

| What gets through | Mistakes |
|---|---|
| **What is timed.** The clock stops only after the check, or before search, the graph or the live change is there | 1, 2, 3, 30 |
| `seen` never looks into the table, or compares with the wrong state before | 4, 5 |
| `move` starts at place 0 in every run | 6 |
| Redis's GETs and SETs swapped; forgetting does nothing | 10, 27 |
| `vector/tuned` without a least share | 11 |
| Only the average makes a row noisy; this tool's own program counts as others | 12, 13 |
| The head without planned rows, or without the tests of correctness; a stopped run gets its row and its `end` | 15, 16, 17 |
| The person of a card in `list` isn't compared | 31 |

The first line matters most. Mistake 3 makes `seen` stop at the commit, so "until all can be read" would look many times quicker, and no test says a word. 15, 16 and 17 turn off what `report` needs to find a stopped or partial run.

Way out: for the clock, a fake with a slow check (the time must not hold it) and a slow `Seen` (the time must hold it). For the rest, one test each that goes through the row or `Run`, not just the helper.

## Low

### 6. Some steady halves of a real run last a second

Run: `TestReview2ShortSteadyHalvesOfARealRun`. `move/64` has at most 2,000 calls, so at 2,000 a second its half takes 1 second. A system that does 1,700 a second (85%) then has nothing unsent and gets a result. The comment on `slack` says that less than 95% always has some, and that halves under 5 seconds are only for trying things out. The waiting is still in the latency, so the numbers aren't wrong.

Way out: correct the comment, and also compare the calls that were done per second with the rate.

### 7. Exactly 95% isn't enough

Run: `TestReview2ExactlyEnough`. With 380 of 400 right cards, `found` gives 0.9499999999999996, and the row has no result ("only 95.0% ... and 95% is the least"), 200 times out of 200. `quality` adds up the same way, so `goodEnough` can skip a setting that's good enough and take a slower one, which is a small handicap for fabriq.

Way out: count right cards as whole numbers, or allow 1e-9.

### 8. p99.9 has no timer error beside it

Run: `TestReview2TheTimerBesideP999`. The timer is measured with 1,500 calls, and a p99.9 needs 10,000. The README says `report` prints the error "beside each steady time", and rule 8 of `docs/benchmarks.md` wants p99.9.

Way out: print the timer's maximum as "at most", or measure it for 20 seconds.

### 9. The same row in two files

Run: `TestReview2ARowThatIsThereTwice`. A row gave a wrong answer in one file and has numbers in the other. Both are printed, nothing is missing, and there's no warning. For the tests of correctness one failure counts everywhere, but not for a measured row.

Way out: name rows that are there twice, and treat a wrong answer in any file as a failure of that row.

### 10. `-max-others 77` switches off noise, and `report` doesn't say so

Run: `TestReview2AnotherLimitForNoise`. Others used 60 cores in the warm-up, the row has numbers, and neither figure is in the report.

Way out: print the limit in the head when it isn't 3, or refuse a higher one without `-try` above some value.

### 11. Two changed checkouts of the same commit count as one system

Run: `TestReview2TwoChangedCheckouts`. The correctness tests of one version with uncommitted changes make the speeds of another count. `report` does warn that the checkout had changes.

Way out: put a hash of `git diff` in the head and in `system`.

### 12. `-pool` isn't compared

Run: `TestReview2AnotherPoolIsRefused`, and in containers: a run with `-pool 8` took the ones that a run with the default pool had left. `-memory 4096` was refused, as it should be. The README names all three and says "The tool refuses containers that were started with others."

Only read: fabriq's commit isn't compared either, so data that another version loaded is used again with `-keep`.

Way out: save both next to `specs` in `bench_loaded`, or correct the sentence.

### 13. "No round repeats what the warm-up asked" is false for most rows

Run: `TestReview2RoundsRepeatWhatTheWarmUpAsked`. In `get/plain` at the full size, with 60,000 calls a half, 38,905 of the 60,000 reads in the third half are of a card that the row had read before. Rows with 40 questions repeat them all the time. No fabriq cache is on in those rows, so the speeds are fair, and "Limits of this tool" says that the 40 questions repeat. But the two parts of the README contradict each other, and the comment on `timed` has the same sentence.

Way out: say that only the cold rows never repeat, and that the others go through the same questions with nothing remembered but what Postgres keeps in memory.

### 14. `sensors/*` makes its readings while the clock runs

Only read: `others.go:86` and `:93` call `readings(n)` inside the timed part, so building 1,000 readings and their keys is in the latency. It's the same for fabriq and for TimescaleDB, and small next to a write of 1,000 rows.

Way out: make the batch before `c.Start()`.

### 15. `write/*` doesn't check what was written where

Only read: the check counts rows with the right mark and version 1, and the workspaces. A comment on the wrong card, or with the wrong author or time, would still get a number.

Way out: compare a few rows, or a sum over `at`, with what was sent.

## What I checked and found right

- **`access/get-role`.** Warden v1.8.5 and the adapter in the checkout are what `go version -m` shows in the binary I built. `AuthorizeRead` calls `Explain`, which goes to the models without looking at the cache. Only `Check` uses it, for writes. In containers the row had a result, which it only gets when Warden's memory was asked 0 times.
- **Hot and cold** in containers, at 1 and 64 clients: 100% and 0% for Postgres, and the same for Redis with the local cache. With two rounds of 3 seconds, the cold rows stop at 3,200 calls a half, which is every card once.
- **`seen`** run twice more on containers that had already seen it: Postgres counted 7 and 6 more updates, and none of them was HOT, so the indexes had work each time.
- **Splitting a form** as in the README gives 70 rows for `pg` and 73 for `full`, each once.
- **`clean`** removed my containers and left one that had the prefix but not the label.
- **Cost of the checks**, relative and on a busy machine: 0.2 to 0.5 us for one card, against 1.5 to 2 us for a read from the local cache, and 0.1 to 0.2 ms for a board of 200 cards. The README says this much, and says to measure Lotaki with the same checks.
- **The timer** has about the same middle error at 1 and 64 clients and at 20 to 20,000 calls a second. p99 differed by a factor of two, but this machine was too busy to say why.

## What I didn't do

- `cover.sh`. The total of 2,665 statements is right, and the unit tests alone reach 1,695. I didn't check that the containers reach the rest.
- The full and middle sizes, the `totals` form, and in containers these rows: `sensors`, `hours`, `near`, `text`, `graph`, `recall`, `board`, `typing`, `behind`, `correct/*`, `idle`, `tenant`, `start` and `restart`.
- Recall answers at the full size. I only read that code.
- Any speed. The load average was between 47 and 180.

One of my mistakes (22, a call that hangs is waited for) made the tests hang. I stopped them after about four minutes and counted it as noticed.

My containers and network are gone. The tool's folder and the fabriq checkout are as they were.

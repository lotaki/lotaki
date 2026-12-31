# Benchmarks against fabriq

Status: draft 5, 30 December 2026. Planning only. Nothing has been measured yet.

Lotaki has to beat fabriq, and that has to be shown fairly. fabriq has very few saved results today: a load test across many tenant databases, some small in-memory timings and an analytics figure. There's nothing for single-database writes, search, recall, graph or how far its other engines lag. So the first job is measuring fabriq properly, in piece 0.9. The goals are fixed then, before Lotaki has run once.

## Rules

These are for the comparison with fabriq. Benchmarks also decide what goes into the engine from day to day, and those rules are under "Proof before speed" in [building.md](building.md).

1. Same machine, same data, same questions. A server on Linux, and a second round with four times more data than memory.
2. Same safety. Both flush to disk before answering. No comparing Lotaki's `soon` with Postgres's full flush.
3. Same total resources. If fabriq uses four services, they share the memory and cores Lotaki gets.
4. fabriq runs in its two real forms: Postgres only, and with Postgres, Redis, FalkorDB and Elasticsearch. For large totals a third form adds ClickHouse. It's tuned following its own docs, and you check the settings.
5. TimescaleDB and ClickHouse are also tested directly in the rows that name them, under the same rules.
6. Both are tested the way people use them: embedded in a program, and over the network.
7. Load arrives at a steady rate whether or not answers come back, so slow moments show up.
8. Five runs each. We report the middle one and the spread, at the 50th, 99th and 99.9th percentiles.
9. Correct first. A system that fails a correctness test has no speed result. Each is tested against what it promises, so fabriq may wait for its search engine to catch up before we look, and that wait is counted in its time.
10. Settings are the defaults, or listed next to the result. That includes query limits and, for totals, whether the person can see every row.
11. Many users means both cases: all in one tenant, and spread over 100.
12. Every result is published, including the ones Lotaki loses.

**Where it stands on 30 December 2026.** The programs that measure fabriq are written and tried out, in `bench/fabriq/`. Their first review found 23 problems, 4 of them serious enough to change a goal. [Round 2](reviews/bench-review.round2.md) found 15 more, 5 of them medium and the rest low. All 15 are fixed and have a test, and the same reviewer checks that in round 3. Until that round is clean, piece 0.9 doesn't run for real results and no goal is fixed. There are no numbers yet, because this machine was never quiet enough. The full run takes 7 to 9 hours with nothing else going on. The goals below are fixed after it, and before Lotaki's first comparison in piece 1.26. Nothing before that piece waits for it.

The harness is its own project. It uses a released version of fabriq, the newest one when the goals are fixed and again at the end if there's a newer one. fabriq's code isn't changed.

## Correctness

| Test | What it checks |
|---|---|
| Kill during writes | Nothing acknowledged is missing and nothing is applied twice |
| Two people, one row | No lost update |
| Live results after 1,000 changes and random disconnects | Same as a fresh query |
| Tenant and access rules | No leaks through any kind of read |
| Search straight after a write | The write is there, at once for Lotaki and after its documented wait for fabriq |

fabriq has a test for live results that's a good starting point. Its test for crashes pretends to fail inside memory, so a real one that kills the process has to be written.

## Speed

The last column is a goal. It can change until piece 0.9 is done and never after that. **Must** marks the ones Lotaki can't miss.

| Test | Goal for Lotaki | |
|---|---|---|
| Write one row, one user | No slower. Both wait for the same disk | |
| Write one row, 256 users | 3 times the throughput spread over tenants, and no slower in one tenant | Must |
| Update a row with 5 indexes, search and a vector, until all can be read | 10 times sooner | Must |
| Write until a live client sees it | 5 times sooner | Must |
| Read one row by ID, embedded | 10 times the throughput | |
| Read one row by ID, over the network | 2 times the throughput | |
| Filtered list of 50 with a related row | 3 times faster | Must |
| Text search with a filter | As fast, and never missing a recent write | Must |
| Vector search with a narrow filter, at 95% accuracy | 2 times faster, and always the full count | Must |
| Relationships, 2 and 3 steps | 3 times faster | Must |
| Search, vectors and relationships together (recall) | 5 times faster at the same quality or better | Must |
| The same list with a role, a share and a condition, against fabriq with Warden | 3 times faster | Must |
| The same, against Lotaki with full access | At most 20% slower | |
| Reading one row by ID with roles only, against full access | At most 10% slower | |
| A person with 100,000 shares | The same list, at most twice as slow | |
| Folders 10 deep, a million files | First 50 in under 10 ms | |
| May I move this folder, or add someone to this team, of any size | Under 1 ms | |
| Reading with everything logged, against logging off | At most 10% fewer reads a second | |
| One read that waits for its log entry | At most 5 ms more | |
| Writing with `edits` on, against off | At most 20% fewer writes a second | |
| Logging turned off, against a build without it | No difference that can be measured | |
| 10,000 live clients on one table | Half the memory | |
| 10,000 mostly idle tenants | A tenth of the memory | |
| Add a tenant | Under 10 ms. fabriq's test took 47 seconds for 200, 16 at a time, which is close to 4 seconds each. That's with a database per tenant, its slowest way | |
| Start from nothing | Under 1 second, with one process | |
| Restart after a crash | Under 5 seconds | |
| Memory with nothing happening | A tenth of fabriq's full setup | |

**Which read by ID.** fabriq can put a cache in front of its database, in its own memory or in Redis. That gives five rows: without a cache, and for each of the two one with keys it has just read and one with keys it hasn't. The two goals above are against fabriq without a cache, which is how it comes. The cached ones are published next to them, also where they beat Lotaki.

**How recall is judged.** A question is a card's title and a vector near the card's own, never equal to it. The right answer is the 10 cards closest to that vector, plus the cards that wait for the card, 14 or 15 in all. Every result gives the share that was found and the size of the answer. A speed only counts against another one at the same share or better.

And for the five kinds of data that are also in 1.0:

| Test | Goal for Lotaki | |
|---|---|---|
| Save sensor readings in batches of 1,000, compared with TimescaleDB | As fast, with history and live updates included | |
| Average per hour over a month of readings. fabriq's grouping isn't built, so this is compared with plain SQL on TimescaleDB | As fast | |
| Things within 1 km, with a filter | 2 times faster | |
| 50 people typing in one document, until everyone sees each edit | 3 times sooner | |
| Total by group over 100 million rows, for someone who can see them all | 5 times faster than Postgres, and no worse than half the speed of ClickHouse | |

The total by group is run again for someone who can see half the rows. It has no goal, and the result is published.

For agents that run inside Lotaki, piece 11.17 measures these. fabriq has nothing like it, so the comparison is the same agent running outside, and with Cortex:

| Test | Goal for Lotaki | |
|---|---|---|
| Time a step adds, besides the model, the tools and the flushes | Under 5 ms at the 99th percentile | |
| A person's writes while 100 agents are busy | Less than 10% slower at the 99th percentile | Must |
| 100,000 waiting runs, 10,000 with a branch | No memory beyond the cache, and no slower to open | |
| The process killed at every point in a run | No change by an inside tool lost or made twice | Must |

Files are limited by the disk and network, so they get correctness tests and no speed goal.

## Where fabriq may win

It's better to say this now. Postgres can use many cores for writes to one tenant, and Lotaki has one lane per tenant until 2.0. ClickHouse behind fabriq will be hard to beat at totals over billions of rows. Elasticsearch has more options for tuning relevance. TimescaleDB compresses time series very well. And Postgres has decades of testing that no new database has.

Where we lose, the docs say so, and it becomes either planned work or an accepted limit.

## Ease of use

Ten everyday tasks are written in both, as described in [dx.md](dx.md). We compare lines, concepts, steps to a running setup, and how often a new developer or an agent gets it right first time.

## When

A small version runs from phase 1 against the parts that exist, so there's no surprise at the end. The full comparison happens in phase 12, and 1.0 doesn't ship without it. The bar for 1.0:

1. Every correctness test passes.
2. All ten goals marked **Must** are met.
3. At least 19 of the 26 goals are met. That's the same share as before the four goals for agents were added.
4. Nothing is more than 20% slower than fabriq. A good explanation doesn't change that.
5. Nothing is slower than half the speed of TimescaleDB or ClickHouse in the rows that name them.

If you decide to ship without meeting one, the release notes say which.

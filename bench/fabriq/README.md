# Measuring fabriq

This is a tool for measuring fabriq on this machine, so that Lotaki's speed goals can be fixed before Lotaki is measured. It's piece 0.9 of the plan, and [benchmarks.md](../../docs/benchmarks.md) lists what it has to measure. It isn't a product, and nothing else may depend on it.

It starts fabriq's containers, loads the test data, measures one row after another, checks every answer and writes the results as JSON lines.

It hasn't produced any results yet. Everything so far was a try-out on a busy machine.

## What you need

- Docker, running, with at least 20 GB of memory and 40 GB of free disk space.
- Go, and a released version of fabriq for a run that counts. See [Which fabriq](#which-fabriq). For try-outs, the checkout in `~/Work/TwinOS/fabriq` is enough. `go.mod` points there, and the tool never changes it. If yours is somewhere else, change the `replace` lines. If you move it after building, `-fabriq` says where it went.
- These images. The tool never downloads one, and stops if it's missing:

| Image | Used in |
|---|---|
| `timescale/timescaledb-ha:pg16-all` | every form |
| `redis:7-alpine` | `full`, and as the container that the measuring runs in |
| `falkordb/falkordb:v4.2.2` | `full` |
| `elasticsearch:9.4.1` | `full` |
| `clickhouse/clickhouse-server:24.3` | `totals` |

### Which fabriq

The program knows which fabriq is in it, because Go writes that into every program it builds. If the four `replace` lines in `go.mod` are there, that's a checkout, and a run that counts is refused. `report` says which of the two it was.

**No release so far can be measured.** The newest one is v1.10.6. It has no `core/policy`, and three more things that this tool uses came later. So fabriq needs a new release first. Then:

1. In `go.mod`, set `fabriq`, `fabriq/core`, `fabriq/adapters/wardenauthz` and `fabriq/remote/grpc` to that version, and delete the `replace` block.
2. Run `GOWORK=off go build -mod=mod .` once. It downloads those four modules and adds eight lines to `go.sum`. Without `-mod=mod`, Go only says that they're missing.

The tool itself never downloads a module, just like it never downloads an image. Building it with `go run` can. Your Go setting `GOPRIVATE` sends some modules straight to GitHub, and `GOPROXY=off` doesn't stop that. To be sure, set `GONOPROXY=none` and `GOVCS='*:off'` too.

On a Mac, the tool builds itself once more, for the Linux container that fabriq runs in. That takes a module or two that the Mac doesn't need. If a run stops with "module lookup disabled by GOPROXY=off", get them once with `GOWORK=off GOOS=linux go build -o /dev/null .`.

### On Linux

The plan wants a server with Linux. There the tool reads the cores, the memory, the load and the busy time from `/proc`, and containers reach it at the address that the machine has on their network. This part has been tested with recorded files and in a container, never on a real server. It isn't made for Docker without root, where that address belongs to somebody else.

## Try it out

Run everything from this folder.

```bash
export GOWORK=off
go run . rows                                                    # what there is to measure
go run . run -try -size small -rounds 1 -length 1s -warm-up 1s -memory 6144 -form pg -only '^get/' -keep
go run . clean                                                   # remove its containers
```

A run with `-try` ignores how busy the machine is, and takes any size and any length. It's marked in the file, and `report` won't print its numbers. Without `-try`, a run is refused when it can't give a result: that takes the full size, five rounds, halves and a warm-up of 10 seconds or more, fabriq in a container, a released version of it, and a limit of 3 cores or less for other programs.

## The full run

Close what you can first, and stop other containers. Then, one after the other:

```bash
export GOWORK=off
go run . run -form pg -wait 15m
go run . run -form full -wait 15m
go run . run -form totals -wait 15m -length 60s -warm-up 30s
go run . report results/*.jsonl
go run . clean
```

| Command | Rows | Loading | Altogether, about |
|---|---|---|---|
| `-form pg` | 70 | 12 to 25 minutes | 3 to 4 hours |
| `-form full` | 73 | 12 to 25 minutes | 3 to 4 hours |
| `-form totals` | 4 | 3 to 6 minutes | 50 minutes |

These are estimates from runs with a tenth of the data. Most rows take a little over two minutes: 10 seconds to warm up and five rounds of 20 seconds. The totals get longer rounds because one of them takes seconds in Postgres, and a few answers say nothing about the slowest one in a hundred.

`report` only prints a percentile when ten calls or more were slower than it, so p50 needs 20 calls, p90 needs 100, p99 needs 1,000 and p99.9 needs 10,000 in every half. When a row falls short, `report` names each missing percentile, its call count, the count required, and a `-length` that would reach it.

With halves of 10 seconds, p99.9 needs a steady rate of 1,000 calls a second (about 1,430 calls a second in the warm-up). Any row slower than that lacks p99.9 at `-length 10s`. For `totals/postgres` with 60-second halves and 70% share, p99 needs calls under 42 ms, p90 under 0.42 s and p50 under 2.1 s. Run any row whose missing percentile you need with a longer `-length`:

```bash
go run . run -form full -wait 15m -length 45s -only '^typing$'
```

The rows that write have a most calls in a half, because search and the graph have to catch up after each: 50,000 for `write`, 20,000 for `move` and 10,000 for `live/delay`, `seen` and `typing`. A steady half still has to last 5 seconds, or a system could fall behind without anybody noticing. So if 70% of what fabriq can do would use up the calls sooner, the rate is lower, and `report` prints both. With `-rates`, such a rate is refused.

To split a form, use `-keep` and `-only`. The next run then finds its data already there:

```bash
go run . run -form pg -keep -only '^(get|list|text|vector|graph|recall|board)/'
go run . run -form pg -keep -only '^(access|sensors|hours|near)'
go run . run -form pg -keep -only '^(write|move|seen|behind|live)'
go run . run -form pg -only '^(correct|idle|tenant|start|restart)'
```

For `full` the second line is another one, because `typing` runs only there:

```bash
go run . run -form full -keep -only '^(get|list|text|vector|graph|recall|board)/'
go run . run -form full -keep -only '^(access|sensors|hours|near|typing)'
go run . run -form full -keep -only '^(write|move|seen|behind|live)'
go run . run -form full -only '^(correct|idle|tenant|start|restart)'
```

Keep that order. The later rows add data and disturb the containers. Give all the files to `report` together, because the speeds in one count only when the correctness tests in another have passed. Use the same `-memory`, `-cores` and `-pool` each time. The tool refuses containers that were started with others, or by another version of fabriq. That includes changes in the checkout that you haven't committed.

For a rehearsal, add `-try -size middle`, which has a tenth of the data.

### Settings

`go run . run -h` lists them all. These matter most:

| Setting | Default | What it does |
|---|---|---|
| `-rounds` | 5 | Fewer is only allowed with `-try` |
| `-length`, `-warm-up` | 10s | A round is twice as long as `-length`: one half at full speed, one at a steady rate |
| `-share` | 0.7 | The steady half sends this share of what fabriq managed in the warm-up |
| `-rates` | | Fixed rates instead, like `get/plain/1=5000`. Use these to give Lotaki the same load later. `report` keeps such a row apart from one at another rate. A rate goes from one call in a half (0.1 a second with halves of 10 seconds, and never below 0.001) to 1,000,000 a second. Any other one is refused, and so is a name that isn't in the run |
| `-max-load`, `-wait` | 4, 0 | It doesn't start above this load average, and waits this long for it to come down |
| `-max-others` | 3 | A round is noisy when other programs use more cores than this, on average or in any one second. More than 3 needs `-try`. Less is fine, and `report` prints it |
| `-memory`, `-cores` | 16384, 0-7 | What all containers and fabriq share |
| `-where` | inside | `host` runs fabriq on the Mac. Docker's port forwarding is slow, so use that only to see the difference |

## How it's made fair

- **The forms.** `pg` is Postgres alone. `full` adds Redis, FalkorDB and Elasticsearch. `totals` is Postgres and ClickHouse, for the totals only.
- **The same resources.** The containers and the program with fabriq in it share one set of cores and one sum of memory. In `pg`, Postgres gets 85% and fabriq the rest. In `full`, Postgres gets 37%, Elasticsearch 22%, FalkorDB 20%, Redis 7% and fabriq 14%. In `totals`, Postgres gets 42%, ClickHouse 43% and the program 15%.
- **Next to its engines.** fabriq runs in a container on the same network as the others. The head of each file has the time of a round trip to every container, because Lotaki embedded won't have one.
- **Safe.** Postgres flushes before it answers. Redis writes its log every second, because losing it means losing events.
- **Who shares with whom in `totals`.** Postgres and ClickHouse split the memory, though only one of them works at a time. That keeps the sum the same as in the other forms. But a user who only wants totals could give all of it to one of them, and either might be faster then. `-memory` changes the sum, not the shares. Neither has a second index: ClickHouse keeps its rows in the order of the groups, and Postgres reads them all.
- **In memory or not.** The 100 million rows take about 6 GB in Postgres, worked out from the small size, and its share at 16384 MB is 6.7 GB. So they may just fit or just not. If they don't, Postgres reads from the disk in every call, and it's an easier goal for Lotaki. `report` prints "MB read from disk a call" next to the times of the `totals` rows, so you can see which it was. If Postgres reads more than a few MB a call, run `totals` again with `-memory 32768`, if Docker has that much, and compare. The line is missing if Docker doesn't count what a container reads.
- **The same connections.** Saving readings straight into TimescaleDB has as many connections as fabriq has.
- **Tuned.** Postgres gets the usual settings for its memory and for a fast disk. fabriq gets 64 connections, its worker runs in the same program, and it looks every 2 ms whether a change has arrived, where its default is 25 ms. FalkorDB lets 1,000 queries wait. Its image has 25 and refuses the rest, so some rows with 64 clients would fail. Lists have the right indexes. Every setting is in the head of the file.
- **Both ways where it matters.** If fabriq's own way is much slower than another way a good user would find, both are measured. Rows with `as-shipped` or `toolkit` use fabriq as it comes. `tuned`, `by-hand` and `sql` are the better way.
- **A steady rate.** In the steady half, every call has a planned start and its time counts from then, whatever made it late. The lowest rate is one call per half (never below 0.001 a second); when that floor raises the rate above the warm-up share, `report` prints what it was raised from. A system that answers less than 95% of the calls a second that it was sent has no result. With fewer than 20 calls in a half, the baseline answer time is the fastest of the first up to 3 completed calls; if the last call starts late by more than `max(gap/10, 20 ms)` the full rate is checked, while otherwise 2 calls allow 80% of the offered rate, 3 calls drop the last completion and allow 80%, and 4 to 19 calls drop the last completion and allow 95% (so a slow final answer alone does not fail 3 or more calls, while queued starts or an earlier slow call that finishes after the last can). `report` still notes when fewer than 20 calls ran. The answers are counted up to the moment they came, so calls that pile up in the clients don't look as if they were done. An answer that only takes long doesn't count against the rate, because the next ones come just as often. Use the steady numbers for latency and the closed ones for throughput. The timer is late by itself too, so the tool measures that with calls that do nothing, and `report` prints it beside each steady time. Beside p99.9 it prints the timer's highest error as "at most", because it takes too few samples for a p99.9 of its own. For reads that take microseconds, the timer can be most of the steady time. Compare those by their closed times.
- **What repeats.** Calls are numbered through the whole row, so a half goes on where the one before it ended. Only the `cold` rows never read a card again before the cache has forgotten it. Every other reading row comes back to the same cards or questions, many times in a long run. Apart from the `hot` rows, fabriq keeps no answers for those. But Postgres and the other engines keep the pages in memory, so their numbers are for data that is already there.
- **Hot and cold.** What goes through a cache has two rows. `hot` reads the same 200 cards over and over. The share of reads that the cache answered is in the results, and a hot row under 95% or a cold one over 5% has no result.
- **Right first.** The right answers come from the formulas below, never from fabriq, and every timed answer is compared with them after the clock has stopped. [What's checked](#whats-checked) says how, row by row. What a call needs is made before the clock starts. One wrong or failed answer, or a rate it can't keep up with, and the row has no numbers at all. A call that takes more than a minute has failed.
- **Good enough.** Every answer of a vector search has to be right in itself: real cards of the right site, each once, the closest first, with the right likeness. A search may still miss some of the closest cards, and that is counted. `vector/tuned` has no result if an answer has fewer than 10 cards, or if under 95% of the right cards came back over all questions. `vector/as-shipped` and `recall` have no such limit, so the share they found is printed with their speed, and so is the share in the worst answer.
- **Really written.** The tool reads the rows from Postgres itself, never through fabriq. For `move`, `seen` and `live/delay` it reads each card before the clock starts, and again after each half: every column has the new value, and what should have changed isn't what it was before. The time of `seen` ends when search and the vector have the change. benchmarks.md doesn't name the graph for that row, so the tool waits for the graph after the clock has stopped, and it still has to be right. For `write` it compares every new comment after each half: the workspace, card, author, text and time. For `sensors` it compares every reading at the end of the row. It doesn't compare how `typing` is stored in Postgres, only the page that fabriq gives back.

## Reading the results

Each run writes one file in `results/`. Every line is a JSON object with one of these:

| Line | What it holds |
|---|---|
| `head` | Machine, versions of everything, commit of fabriq, all settings, the rows that were planned, round trips, the time of a flush, the timer's own error, disk and memory after loading |
| `round` | One round: percentiles, throughput, memory of fabriq and each container, load before and after, the cores that others used in each half, and in `totals` what was read from the disk |
| `row` | The middle, lowest and highest of all rounds, the number of calls, what the checks found, and how many changes never arrived. If there's no result, `failure` says what kind it was and `wrong` says why |
| `end` | The run got to its end. A file without this line is from a run that was stopped |

`report` prints the rows as a table, below the main facts of the head: the version of fabriq, the memory and the disk after loading, and the rates from `-rates`. A row without numbers says why. Each failure gets its kind when it happens, and only the kind decides what comes of it:

| Kind | What happened | What you do |
|---|---|---|
| `wrong answer` | An answer was compared with the right one, and it differed | Nothing helps. It counts against this version of fabriq in every file, also from a try-out, and no later run makes up for it |
| `too slow` | It didn't keep up with the rate, or a call took more than a minute | Run the row again, or give it a lower rate |
| `lost` | Somebody waited for a change, in `live/delay`, `live/clients` or `typing`, and it did not arrive within twice the limit (20 seconds each wait for live views, 40 seconds total; 30 seconds each wait for `typing`, 1 minute total) while the engine stayed healthy. A change arriving in the second window is `too slow`, and a failed engine check is `broke down` | Run the row again, and read below |
| `broke down` | Something failed before there was an answer to compare: a lost connection, a container out of memory | Run the row again |
| `refused` | The row can't run like this, for example at its rate in `-rates` | Change what it says, and run it again |
| `stopped` | The run ended in the middle of it | Run the row again |

fabriq itself can lose a change: after each second without one, its live tail starts again at the newest change, and one that comes in between is skipped. So a later good run doesn't make that go away. `report` says "a change never arrived", in which row, how often and in which run, also when the row has numbers from another run.

If closing something fails after a row has already failed, the first failure keeps its kind, and both are in the text. Closing itself has a timeout of 1 minute, and `live/delay` cancels its context before closing its live handle so a broken engine does not hang the run. `-max-others` and `-max-load` reject non-finite values (`inf`, `-inf`, `NaN`) even with `-try`.

A noisy row has no numbers either. It was noisy if other programs used too many cores, in a round or in the warm-up. The warm-up sets the rate for the steady halves, so it matters too. Run that row again.

If a correctness test gave a wrong answer, no row of that form has numbers. A run that isn't fit for results has none at all.

Give it as many files as you like. Runs of the same version of fabriq in the same form with the same settings are one result, whatever the order of the files. If a row is there more than once, the latest good one counts. It replaces one that was noisy, too slow, lost a change, was stopped or is missing, and `report` names the run that each row came from. Runs with other settings stay apart, and so do rows with another fixed rate.

The version is the commit and, if the checkout had changes, a hash of them. So a wrong answer from one set of changes doesn't count against another. `report` says so when the checkout had changes or wasn't a release.

`report` always prints everything it has. If something is missing or wrong, it names that at the end and its exit code isn't 0: wrong answers, planned rows that aren't in any file, runs that were stopped and never repeated to the end, rows that were noisy, too slow or refused, lines that were left out, or correctness tests that haven't passed yet.

A line that can't be read is left out, and `report` names it with its number and file. So is one that lacks something a result needs, like a half, a number or one of the rounds that the run planned. Everything else is still reported. A run that was killed while it wrote leaves half a line, and `report` names that every time. Once you've repeated the run, delete that half from its file.

The load average can't tell you whether a round was disturbed, because the tool's own work is in it. So every second the tool works out what others used: all busy cores of the Mac, less what its own containers used. It keeps the average and the highest second. What Docker needs for itself counts as others. `others` in the head is the same thing while the tool does nothing. If that's close to 3, something else is running. Close it first, because a run with a higher limit can't give results.

## What's covered

| Row in benchmarks.md | Cases here |
|---|---|
| Write one row, one user | `write/1` |
| Write one row, 256 users | `write/one-tenant`, `write/spread` (over 100 tenants), with 64 and 256 users |
| Update a row with 5 indexes, search and a vector, until all can be read | `seen` |
| Write until a live client sees it | `live/delay` |
| Read one row by ID, embedded and over the network | `get/plain`, `get/redis-cache` and `get/local-cache` hot and cold, `get/network` |
| Filtered list of 50 with a related row | `list` |
| Text search with a filter | `text` |
| Vector search with a narrow filter | `vector/as-shipped`, `vector/tuned` |
| Relationships, 2 and 3 steps | `graph/2`, `graph/3`, and `graph/sql` in `pg` |
| Recall | `recall/toolkit`, `recall/by-hand`, see below |
| The list with a role, a share and a condition, with Warden | `access/list-warden` |
| The same with full access | `access/list-everything` |
| One row by ID with roles only | `access/get-role`, next to `get/plain`. It has no hot and cold rows: Warden can remember its answers, but fabriq only asks for those before it writes |
| A person with 100,000 shares | `access/many-shares-warden`, `access/many-shares-sql` |
| Folders 10 deep, a million files | `access/folders`, in SQL because fabriq has no such rule |
| 10,000 live clients on one table | `live/clients`, all in one program |
| 10,000 mostly idle tenants | `idle/tenants`, only 500 in `full` |
| Memory with nothing happening | `idle/memory` |
| Add a tenant | `tenant/shared`, `tenant/schema`, `tenant/database` |
| Start from nothing, restart after a crash | `start`, `restart` |
| Sensor readings, average per hour | `sensors/fabriq`, `sensors/timescaledb`, `hours` |
| Things within 1 km | `near` |
| 50 people typing | `typing`, only in `full` |
| Total by group, for all rows and for half | `totals/postgres`, `totals/clickhouse` |
| The five correctness tests | `correct/...` |

Three are extra. `board` and `move` come from storage-core-plan.md, and `behind` shows how fast search and the graph catch up after a burst of writes.

### How good recall is

A question is the title of a card and a vector close to that card's own, never equal to it. The right answer has the 10 cards of the workspace closest to the question's vector, and the cards that wait for the card, which only the graph knows. That's 14 or 15 cards. The row prints `share of the right things recalled`, an average over the questions, and how many cards an answer had, because a longer answer finds more. The card itself has to be in every answer, or there's no result.

The goal for recall is a speed at the same quality or better, so compare a speed only with another one whose share is no higher.

### Two that give no result

That is the finding:

- `access/many-shares-warden`: Warden reads at most 1,000 shares, so the list is wrong.
- `recall/toolkit` in `pg`: fabriq's recall can't use the graph without FalkorDB.

## What's checked

For each timed answer, after its clock has stopped. "All" means every column that the row has, against the formulas or against what was sent.

| Row | How many | Order | Whose | Values |
|---|---|---|---|---|
| `get`, `access/get-role` | The one card | One card has none | Workspace and ID | All |
| `list`, `access/list`, `access/many-shares` | Yes | Yes | Workspace | All, and in `list` the person on each card |
| `board` | Yes | Yes | Workspace and board | All |
| `text` | Yes, each once | No (1) | Workspace and kind | All, and the word is in it |
| `vector` | At most 10, each once, and exactly 10 in `tuned` | Yes | Workspace and site | The likeness. The search gives nothing else |
| `graph` | Yes, exactly the right cards | No (2) | Workspace | All |
| `recall` | No (3) | No (3) | Workspace | All, and the card itself is among them |
| `access/folders` | Yes | Yes | By ID (4) | ID and name |
| `write` | One new row | One row has none | Workspace (5) | Version at once, the rest after the half (5) |
| `move` | One row | One row has none | The card's own ID (5) | Version at once, the lane, place and indexed columns after the half (5) |
| `seen` | Exactly the one card in search and by vector | One card has none (2) | ID | The new title in search, and the vector. After the half, the new edge in the graph and the indexed columns (5) |
| `live/delay` | The change that was made | Versions go up by one | ID and version | All |
| `sensors` | At the end of the row (5) | Each reading has its time | Workspace and sensor (5) | Time and value (5) |
| `hours` | Every hour | Yes | One sensor, so its averages say it | Hour and average |
| `near` | Yes | Yes | By ID (4) | The distance |
| `typing` | All 50 people got it, each counted once | Checked at the end (6) | The page, and who typed | The letter, and at the end the whole page |
| `totals` | Every group once | No, the question doesn't ask for one | One workspace has all rows | Group, number of rows and sum |

1. Which 20 cards come first is up to each engine's ranking, and the engines don't agree on one.
2. The question asks for no order, and neither fabriq nor Cypher promises one. In `seen` other cards may wait for the same one, so there the graph only has to have the card.
3. A recall may bring more than what was asked for and leave some out, and fabriq promises no order. So the share it found is printed, with the size of an answer. More than 1,000 cards or one twice is wrong.
4. The answer has no workspace in it. The ID says which file or card it is, and only those of the right workspace are among the right answers.
5. The answer of a write only has the ID and version. The rest is read from Postgres, for every row that was written, outside the time of any call. Readings give no answer at all.
6. Every person types the alphabet over and over, each letter behind their own last one. The people's texts can come in any order on the page. But each has to be in one piece, in order, with every letter that was typed and none twice.

These rows have no single timed answers:

| Row | What's checked in a round |
|---|---|
| `behind` | The same as `move`, for every write of the burst |
| `live/clients` | Every view starts with the right 50 cards of its board, in order, all columns. Everybody on the board gets the change, all columns |
| `idle/tenants`, `tenant/shared`, `start`, `restart` | The first card of a new tenant reads back as it was written, all columns. After `restart`, every write that was acknowledged is there |
| `tenant/schema`, `tenant/database` | The tenant is ready and has tables of its own |
| `idle/memory` | Nothing. It asks fabriq for nothing |
| `correct/...` | What the test is about. They aren't timed |

## What fabriq can't do

| Row | Why it isn't here |
|---|---|
| Reading with everything logged, one read that waits for its log entry, logging against a build without it | fabriq doesn't log reads |
| Writing with `edits` on, against off | It has no such setting |
| May I move this folder, or add someone to this team | It has no such question |
| The rows for agents | It doesn't run agents. Piece 11.17 measures them |
| Typing together in `pg` | Its live fan-out for documents needs Redis |
| Average per hour with its own function | `RangeQuery.Bucket` isn't built, so `hours` uses SQL |
| Totals through fabriq | It writes to ClickHouse but can't ask it anything, so `totals` asks the databases directly |

Files get correctness tests in the plan and no speed goal, so they aren't here either.

## What isn't fair on this machine

- `get/network` doesn't leave its container. The client and fabriq's server are two programs that talk over the container's own loopback. That has the cost of gRPC in it and not the cost of a network.
- The plan wants a server with Linux. Here, containers run in a virtual machine on a Mac. Flushing to disk goes through that, so compare writes only with Lotaki running in the same place.
- The round with four times more data than memory isn't here. The virtual machine shares its memory with the Mac, which keeps files in memory too, so you'd measure that.
- Killing a container isn't pulling the plug. What Linux still had to put on the disk gets there.
- 10,000 idle tenants don't fit in `full`. Each has an index in Elasticsearch and more than a megabyte in FalkorDB. It adds 500 and gives bytes a tenant.
- The 10,000 live clients are channels in one program, without 10,000 network connections.

## Limits of this tool

- `move` goes through all cards outside the largest workspace and then starts again, and so does `seen`. Both read a card's old place from Postgres before each half, not from what they wrote themselves.
- There are 40 questions of each kind. That gives 36 different lists for `list`, and only 8 for `access/list-warden` and `access/list-everything`, because those ask by kind alone. They repeat thousands of times, so all they need is in memory, for fabriq and for Lotaki.
- `idle/memory` depends on `-memory`. Postgres uses a quarter of its share for `shared_buffers` and keeps what it has read there. At the small size that was 145 of its 170 MB. Compare it only with Lotaki after the same rows, with the same `-memory`.
- `start` waits for the tables that fabriq and the task board need. Warden's tables aren't in it, because fabriq works without Warden.
- `write/spread` takes the 100 workspaces in turn. At the small size there are only 10.
- fabriq runs with one worker. More wouldn't help here, because one relay leads and each projection goes through its events in order.
- Rows that only add comments drop the backlog of the relay between rounds. Search and the graph have no use for comments, and catching up takes far longer than writing. `behind` measures that on its own.
- In `full`, fabriq's graph writer can panic when FalkorDB goes away in `restart`. The tool then starts that part again, the way a service manager would start fabriq again.
- Checking an answer isn't part of the latency, but the next call waits for it, and checking uses the cores that fabriq runs on. So the throughput of the closed half is lower than it could be. That's little for most rows and a lot for reads that take microseconds, like `get/local-cache/hot`. Measure Lotaki with the same checks.
- A steady call that starts late because of a check counts the wait too, so at a high rate the check is in the latency of the fastest reads.

## The data

Everything comes from the seed 20261229, so it's the same every time. To write it to files, for the Rust program or to look at:

```bash
go run . data -size full -out ~/lotaki-data          # about 1.2 GB
go run . data -size full -out ~/lotaki-data -facts   # with the 100 million rows for totals, 2 GB more
```

| Size | Workspaces | Cards | In the largest workspace | Facts |
|---|---|---|---|---|
| `small` | 10 | 5,000 | 3,200 | 200,000 |
| `middle` | 100 | 100,000 | 40,000 | 10 million |
| `full` | 1,000 | 1 million | 200,000 | 100 million |

The formats:

- **Tables** are CSV as in RFC 4180, in UTF-8, with a line of names first. An empty field means there's no value.
- **Vectors** are in `vectors.f32`: 768 numbers for each card of workspace 0, in the order of the cards, as 32-bit little-endian floats with nothing between them. `question_vectors.f32` has one for each question, and `recall_vectors.f32` one for each question of recall.
- **Questions and right answers** are in `questions.json`.
- **`manifest.json`** has the sizes, and the rows, bytes and SHA-256 of every file.

Read the files in Rust, and don't work the values out again. Logarithms and cosines can differ in the last digit between languages, and then the vectors do too.

If you do want the formulas, they're in `internal/data/data.go`. Random number `k` of row `i` in stream `s` is `mix(mix(mix(seed + s*g) + i*g) + k*g)`, where `g` is `0x9e3779b97f4a7c15` and `mix` is the last step of SplitMix64. Everything wraps at 64 bits. A fraction is the top 53 bits divided by 2^53.

The cards that the `get` rows read aren't in the files, because there's no end to them. Call `n` of a row, counted from 0 through the warm-up and all rounds, reads this card of workspace 0, which has `C` cards:

| Rows | Card |
|---|---|
| `get/plain`, `get/network`, `access/get-role` | `mix(n) mod C` |
| `.../cold` | `n * 7919 mod C`, and at most `C` calls in a half |
| `.../hot` | `(mix(n) mod 200) * 7919 mod C` |

The other reading rows go through their questions in order and start again after the last one. `board` takes `mix(mix(mix(seed + 8*g) + n*g) + g) mod B` of the `B` boards.

## Containers

Every container and the network start with `lotaki-bench-fabriq-`, every container has the label `lotaki.bench=fabriq`, and `clean` never touches one without both. A run removes its own at the end unless you use `-keep`. If one was interrupted, use `go run . clean`.

Only one run measures at a time, wherever fabriq runs in it. While it does, `clean` refuses to work. `go run . clean -running` removes the containers anyway, and ends that run.

## Tests

```bash
go test -short ./...   # needs Docker running, but starts no containers
go test ./...          # also starts a Postgres of its own, for about 5 minutes
./cover.sh all         # tests and small runs together, about 25 minutes on a quiet machine
```

Most of this tool only does something with fabriq's containers running, so coverage counts the tests and small runs together. It reaches every statement: 3,300 of 3,300. The tests alone reach 3,091. `cover.sh` fails when a statement is left out, when a test or `go vet` fails, also for Linux, and when a row that should have a result has none. Go doesn't count branches.

The checks of the answers are functions of their own, and the tests give each of them wrong answers. Most rows also run as a whole against a stand-in for all the engines. It makes one mistake at a time, and the row mustn't have a number then, or it's slow in one place, and the tests look whether that's in the time. What the tool asks Postgres itself is tested the same way against a real one, which changes, loses or shares rows behind fabriq's back. The SHA-256 of every data file at the small size is pinned, so you'll notice when a formula changes.

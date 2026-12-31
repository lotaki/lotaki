# DQL, DTL and SQL in Lotaki

Status: draft 10, 30 December 2026. Planning only.

DQL asks questions and changes data. DTL works out values. Both get complete implementations in Rust. There's no Go inside Lotaki, no second process and no calling across to the Go libraries. SQL is added later for tools and people who already know it.

## What exists today

DQL and DTL are Go libraries of yours, both under Apache 2.0. DQL takes a JSON document and can only read. YAML works where the program using it converts it first. It has 40 pipeline steps, such as `filter`, `lookup`, `pivot` and `window`. It sends what it can to a SQL database and does the rest in memory, holding up to 100,000 rows by default.

DQL also has a text form already, through `pipe.ParseText`. It covers about half the steps and keeps DTL expressions in backticks:

```
source events
| where level == "ERROR"
| groupBy host
| aggregate count(*) as errors
| sort errors desc
| limit 10
```

An earlier draft of this document missed that and proposed a different text form. Lotaki uses yours.

DTL is a small expression language with functions, pattern matching and a large standard library. It interprets programs directly. In its own benchmarks a condition takes 172 ns, against 63 ns for a compiled engine.

The Go versions stay, and your existing products keep using them. The only change planned for them is one bug fix, described further down.

## The Rust versions

They're full versions of both languages, usable in any Rust project with or without Lotaki. A query or expression that works in Go works in the standalone Rust crates and gives the same answer, apart from the differences listed below and in the specifications.

| In Go today | In Rust | Piece |
|---|---|---|
| The whole DTL language in `SPEC.md`, and what runs today without being in it: `raise`, `in` and spread (`[...a, b]`) | `xraph-dtl` | 0.7, 2.4, 2.5, 2.6 |
| 224 built-in functions and the 40 other names they answer to, including `regex::`, `json::`, `path::`, `encoding::` and `hash::` | `xraph-dtl` | 2.7 |
| Your own functions, loaded up front or on demand, global values, and limiting what an expression may do | `xraph-dtl` | 2.6 |
| Asking which columns an expression uses, and collecting `DEBUG` and `PRINT` output | `xraph-dtl` | 2.6 |
| `query("orders")`, which reads data from inside an expression through the host | `xraph-dtl`. What Lotaki allows is below | 2.6, 2.23 |
| DQL documents, both classic and pipe, with typed parameters, defaults and chart settings (`viz`) | `xraph-dql` | 2.8 |
| JSON Schema and a generated reference page for the steps | `xraph-dql` | 2.8 |
| DQL text, about half the steps | `xraph-dql`, every step | 2.9 |
| All 40 steps, run in memory | `xraph-dql-run`, streaming, with no 100,000 row cap | 2.11, 2.12 |
| Adding your own steps and sheet totals, and listing the steps a host can't run | `xraph-dql-run` | 2.12, 2.13 |
| Timings for each step, and re-running a live query without repeating its side effects | `xraph-dql-run` | 2.11, 2.14 |
| Sheets: named formulas worked out in the right order | `xraph-dql-run` | 2.13 |
| `callFunction`, `callApp` and `algo`, supplied by the host | The same, supplied by your program or a plugin | 2.14 |
| Using any database shaped like `database/sql` | A small trait for any data source | 2.10 |
| Keeping a query inside a tenant, and refusing one with no scope | The same rule in the trait. Inside Lotaki the core enforces it | 2.10 |
| Turning ID columns into display names | `with` in Lotaki, the same helper elsewhere | 2.12 |
| Sending work to Postgres, the only database it writes SQL for | `xraph-dql-sql`, for Postgres and SQLite | 2.16 |
| `dql-lsp`, `dtl-lsp` and syntax highlighting | The same, and also built for the browser so the studio's editor uses them | 2.15 |

The review compared an earlier version of this table with the Go code and found a dozen things missing. They're in it now. If a builder finds another, it goes in the table and not in a comment.

Lotaki uses these crates and doesn't have a private copy. Its planner finds rows through its own indexes, then hands them to the same steps that run anywhere else. That way there's one Rust implementation of each step to get right.

What can differ: Go and Rust use different libraries for regular expressions, dates and number formatting. Piece 2.17 compares them on thousands of random queries, and any difference is either fixed or written into the specification.

## One plan underneath

```
 Builders (Rust, TypeScript,
           Python, Go) ───────┐
 DQL text ────────────────────┤
 DQL document (JSON, YAML) ───┼─► one checked plan ─► one engine
 SQL (later) ─────────────────┘
        DTL expressions inside all of them
```

Types, tenants, access rules, limits and live updates are applied to the plan, so no language can skip them.

## What Lotaki adds to DQL

You agreed to all three of these on 29 December 2026. The exact wording of each step is in [spec/dql.md](spec/dql.md), with 1,045 test cases. Most queries that work today keep their meaning. Text that the parser silently ignores today becomes an error, or gets the meaning it looks like it has: `aggregate count(*) as c by site` gives one total in Go and one row for each site here. [The list](spec/dql.md#texts-of-today-that-mean-something-else-here) is in the specification.

**It means the same, apart from where Go gives a wrong or changing answer.** That's a change to what you agreed on 29 December, and it came up while writing the specification. We promised both that every query means the same and that steps run in order, and Go breaks the second. `limit 2 | limit 3` gives 3 rows there, and a count after `limit 2` counts the whole table, because its planner joins steps. The same query can even give two answers, depending on whether it ran in memory or as SQL. Lotaki follows the order you wrote. [Section 6](spec/dql.md#6-where-rust-differs) lists all 48 differences and says which of them can change an answer. Before you move a product over, a program reads your saved queries with both parsers, runs them both ways, and shows the ones that differ.

The specification adds one step that wasn't on the list: `join`, for joins that can give several rows for one. A classic query with such a join couldn't become text without it. The new steps aren't added to the Go version.

**1. The text form covers everything.** Today it can't express `lookup`, `window`, `timeBucket`, `asofJoin`, branching pipelines or named parameters. With those added, any document can be written as text and back. Text turned into a document and back comes out in one standard layout, so spacing and comments aren't kept.

**2. New reading steps,** for what the engine can do. Steps run in order, so the place matters:

| Step | Does | Where it can go |
|---|---|---|
| `asOf` | Reads the whole query at an earlier moment | Right after `source` |
| `match` | Searches text | After `source` and `where`, before anything that groups, limits or reshapes |
| `near` | Finds similar vectors, or places close by | Same as `match` |
| `walk` | Follows relationships | Same as `match`, or as a source of its own |
| `with` | Brings related rows along | Anywhere the row still has its link column |

`match` and `near` each add a column called `score`, or a name you give with `as`. Using both without names, or having a `score` column of your own, is an error that asks you to name them. Every new step also has a document form, because text and documents have to convert both ways.

```
source work_order
| where status == "open"
| match notes for "leaking pump"
| with asset
| sort score desc
| limit 10
```

**3. Writing.** `insert`, `update`, `upsert` and `delete`, with the same filters as reading:

```
update asset
| where site == "s-1"
| set status = "retired"
```

An update or delete with no filter is refused unless you add `all`. Only `where`, `match`, `near` and `walk` can come before `set`, since the step has to know which rows it's changing. In a write, `walk` can name `from` with starting IDs in another table (such as `walk folder in from folder("f-1")`) or walk from the rows filtered before it, and `near` takes a vector or a `point` and refuses text that would call a model inside a transaction that can retry. `upsert` names the unique value it matches on. A saved query says whether it may write, and by default it can't, so handing one out stays safe.

**Bare words.** In your text form, `where a > b` compares column `a` with the text "b". That stays, and you get a warning when the word is also a column. In `set` it would be far too easy to store the word "price" by mistake, so there a bare word is an error: text goes in quotes and expressions go in backticks. Numbers, `true`, `false`, `null` and `$parameters` are fine as they are.

**Lists that are empty.** `not_in $keep` with an empty list fits every row, so `delete asset | where id not_in $keep` would empty the table. It's refused in `update` and `delete`. There, `near` without a largest distance and `walk` with nothing before it don't count as a filter either.

**Missing values.** A parameter you didn't supply is always an error. In a condition of an `update` or `delete`, a parameter may only stand as the whole right side of one test on a column (or in `+ - * /` there for numbers, moments and durations), so functions around it, `$p[site]`, `??`, `is_null($p)` and `$p is null` are all refused when the query is checked. Outside `where`, a parameter in an `update` or `delete` may also stand as `for $q` in `match`, `to $v` and `within $limit` in `near`, and the starting IDs in `walk`. An empty parameter in any of these places is always refused: `null`, a missing key, an empty or white-space text, an empty list, a list holding `null`, an empty text, a list or an object, or a `within` bound in `near` that would let every vector through (such as `-1.0` for cosine). With an empty `$site`, `delete asset | where site != $site` could otherwise delete every asset that has a site. To match empty rows in a write, write `site is_null` on the column in the query itself, without a parameter. In `set`, an empty parameter empties the column.

Large results don't need to fit in memory. Steps stream, sorts and groups move to disk when they get big, and there's no 100,000 row cap.

## What Lotaki does with DTL

DTL runs in filters, computed columns, checks, access rules, triggers and saved functions. It's compiled to a compact form when it's saved and not walked as a tree on every row. Simple expressions such as `status == "open"` become index lookups and never reach DTL at all.

DTL's type annotations are only advice today. In Lotaki, a DTL expression in a schema or query is checked against the real column types, so `price > "ten"` is an error before it runs.

DTL has limits on time, memory and depth. `query(...)` works in queries and saved functions, where it uses the caller's access and counts as a read. It's refused in checks, access rules, indexes and stored columns. Rules look things up through links, which the core understands. Apart from that, DTL can't do anything outside its own values. The Go version limits depth, has a time limit that's off by default and no overall memory limit. A saved function can be marked as able to call an outside service, and then it only runs in background jobs.

Every function is marked as stable, using the clock, or random. Only stable ones are allowed in indexes, stored columns, bounds and checks. An index on `now()` or `random()` would come out different each time it's rebuilt. Even a stable function can change between versions of Lotaki, for example with new time zone data, so an index remembers which version it was built with and is rebuilt when that changes. A transaction has one fixed time, so `now()` gives the same answer all the way through.

**Rules that have to be written down first.** DTL's specification doesn't cover these, and access rules depend on them. You agreed to them on 29 December 2026, together with the rules above on missing values, on clock and random functions, and on where `query(...)` is allowed. The specification that Lotaki is built from is [spec/dtl.md](spec/dtl.md), with 6,743 test cases:

- *Empty values.* The two languages differ today, checked by running both. In DTL empty equals empty, and `site != "A"` is true for a row without a site. In a DQL condition a comparison with an empty value is never true, so the same words leave that row out. DTL keeps its rule, and access rules rely on it. DQL has two today. Its in-memory steps and the SQL it writes disagree in a few places: `not (site == "A")` includes the rows without a site in memory and leaves them out in SQL, and `not_in` with an empty list does the opposite. Lotaki follows the SQL side, since that's what runs on stored data today: a comparison with an empty value is neither true nor false, `not` leaves it that way, and only true rows match. `not_in` with an empty list matches every row. The shared test files mark the cases where Go's in-memory steps differ, and the query builders follow DQL's rule. They don't offer a plain "not equal" on a column that can be empty. There are two calls with different names, so you say which one you mean. The editor and the shell point it out when you use `!=` or `not_in` in DQL on a column that can be empty. When SQL arrives, it keeps SQL's meaning as well.
- *Ordering and sums with empty values.* In Go's DTL, `price > 10` stops with an error when the price is empty, and `price + 1` counts it as 0. One empty row could therefore break a query, and in a sum you'd never notice. Lotaki knows which columns can be empty, so there it asks you to say what empty means, as in `(price ?? 0) > 10`, before the expression is saved. Expressions run by the standalone crate, without a schema, behave as in Go.
- *Missing facts.* In an access rule, a fact about the person that isn't there makes the answer unknown, and unknown opens nothing.
- *Order of operators.* As in Go today, from loosest to tightest: the pipe, `??`, `or`, `and`, `not`, comparisons and `in`, plus and minus with `++`, then times, divide and remainder, then a leading minus, then `.`, `?.`, indexes and calls. `not` and `!` are the same at the start of a condition, and both cover the whole comparison: `!a == b` means "a isn't b". After another operator, `!` applies only to the value next to it, as in `a == !b`. Comparisons can't be chained.
- *Equality between types.* As in Go today: 1 equals 1.0, whole numbers are compared exactly however large they are (Go does that for `==` and not for `<`, in `match` and in `sort`, where Lotaki is exact too), and different types are never equal, so `"5" == 5` is false. Ordering two different types is an error. With a schema both are caught before anything runs.
- *Dividing whole numbers.* As in Go today, `7 / 2` is 3, it cuts towards zero (`-7 / 2` is -3 and `-7 % 2` is -1), and dividing by zero is an error. Exact decimals keep their fraction. One difference: when a whole number gets too large, Go wraps around to the smallest one, and Lotaki returns an error.
- *Totals over no rows.* In `xraph-dtl` by default, totals over an empty list behave as in Go 1.6.0 (`0.0` for `avg`, `median` and eleven more, `null` for `min` and `max`), so standalone Go expressions keep their answer. One setting turns on Lotaki's rule, which Lotaki always uses and which matches Go's DQL in memory (as SQL, Go's DQL gives an empty sum): `sum`, `sum_by`, `sum_where`, `sum_squares` and every count give `0`; `min`, `max`, `avg`, `avg_by`, `median`, `percentile`, `quantile`, `stdev`, `variance`, `cv`, `moving_avg`, `ewma`, `covariance`, `correlation` and `z_score` give `null`, because an average of `0` for a site without measurements looks like a measurement; and `outlier_bounds` and `linreg` keep their object with `null` in its fields.
- *Exact decimals.* DTL only has whole numbers and floats, so this is an addition.

**What else differs from Go** is a table in [spec/dtl.md](spec/dtl.md#4-where-rust-differs): 17 differences that follow from these decisions, and 13 more that came up while writing it, such as a list that can't be indexed with `null` or `true`, and dates that don't depend on where the server stands. We've taken the recommendation for all of them and for the 27 open points at its end, unless you object. None of them changes the Go library.

**Leftover text is an error.** The Go parser reads one expression and ignores whatever follows it. `user.site == site AND active` is accepted and means only the first half, because DTL's word is lower case. In an access rule that quietly lets more people in. `role not in ["guest"]` is worse, since it means just `role`, which counts as true for a guest. Lotaki's parser refuses both. The Go library needs the same fix, which is separate work from this plan.

## Staying the same language

Two implementations drift apart unless something stops them. Test cases are exported from the Go projects as plain files (input, expected output), and both implementations run them. The Go projects have about 1,080 tests between them and no such files yet. Piece 0.7 made 6,448 cases for DTL by running Go 1.6.0, and those with the leftover text bug are marked. The Go project's own tests are exported after that bug is fixed there, so the wrong behaviour isn't copied. Cases for the new steps carry a mark that tells the Go version to skip them. A new feature goes into the specification first. For DTL that's [spec/dtl.md](spec/dtl.md), which covers what Go's `SPEC.md` leaves open. For DQL, which had none, it's [spec/dql.md](spec/dql.md).

## SQL

SQL and the Postgres protocol come after 1.0, for reporting tools and people who know it. It'll cover the usual reads and writes, and it won't be fully Postgres compatible. That's different from `xraph-dql-sql`, which writes SQL for other databases and doesn't read it. Piece 2.34 uses it to compare Lotaki's answers with SQLite. It writes the null and empty-total rules out explicitly, since SQLite follows SQL's.

## Crates

The languages are useful without Lotaki, so they live in their own repository and don't depend on it: `xraph-dtl`, `xraph-dql`, `xraph-dql-run`, `xraph-dql-sql` and `xraph-lang-server`. `dql` and `dtl` are already taken on crates.io by other projects. `xraph-dql` and `xraph-dtl` were free on 29 December 2026. The other three names haven't been checked.
